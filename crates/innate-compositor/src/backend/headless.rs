//! Headless backend for tests and CI: virtual outputs rendered by Pixman into owned images
//! (research R3).

use std::time::Duration;

use calloop::timer::{TimeoutAction, Timer};
use innate_config::Rgba;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, Color32F, ExportMem, Offscreen};
use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::pixman::Image;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::utils::{Point, Rectangle, Size, Transform};
use tracing::{debug, warn};

use crate::backend::Backend;
use crate::cli::HeadlessOutputSpec;
use crate::state::{LoopData, State};

pub const DEFAULT_REFRESH_MHZ: u32 = 60_000;

pub struct HeadlessBackend {
    renderer: PixmanRenderer,
    outputs: Vec<HeadlessOutput>,
}

pub struct HeadlessOutput {
    pub output: Output,
    image: Image<'static, 'static>,
    damage_tracker: OutputDamageTracker,
    /// Frames rendered with damage.
    pub frames: u64,
    rendered_once: bool,
    redraw_pending: bool,
    refresh_mhz: u32,
    _global: GlobalId,
}

/// An RGBA8 copy of an output's last rendered frame.
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl HeadlessBackend {
    pub fn new(display: &DisplayHandle, specs: &[HeadlessOutputSpec]) -> Result<Self, String> {
        let mut renderer =
            PixmanRenderer::new().map_err(|e| format!("cannot create the Pixman renderer: {e}"))?;
        let mut outputs: Vec<HeadlessOutput> = Vec::with_capacity(specs.len());
        let mut x = 0;
        for spec in specs {
            if outputs.iter().any(|o| o.output.name() == spec.name) {
                return Err(format!("duplicate headless output '{}'", spec.name));
            }
            let (width, height) = (spec.width as i32, spec.height as i32);
            let output = Output::new(
                spec.name.clone(),
                PhysicalProperties {
                    size: (0, 0).into(),
                    subpixel: Subpixel::Unknown,
                    make: "Innate".into(),
                    model: "Headless".into(),
                },
            );
            let mode = Mode {
                size: (width, height).into(),
                refresh: DEFAULT_REFRESH_MHZ as i32,
            };
            output.change_current_state(
                Some(mode),
                Some(Transform::Normal),
                Some(Scale::Fractional(spec.scale)),
                Some(Point::from((x, 0))),
            );
            output.set_preferred(mode);
            x += (f64::from(spec.width) / spec.scale).round() as i32;
            let global = output.create_global::<State>(display);
            let image = renderer
                .create_buffer(Fourcc::Argb8888, Size::from((width, height)))
                .map_err(|e| format!("cannot allocate the image for {}: {e}", spec.name))?;
            outputs.push(HeadlessOutput {
                damage_tracker: OutputDamageTracker::from_output(&output),
                output,
                image,
                frames: 0,
                rendered_once: false,
                redraw_pending: false,
                refresh_mhz: DEFAULT_REFRESH_MHZ,
                _global: global,
            });
        }
        Ok(Self { renderer, outputs })
    }

    pub fn outputs(&self) -> &[HeadlessOutput] {
        &self.outputs
    }

    /// Copies the last rendered frame of `name`, or `None` if there is no such output.
    pub fn snapshot(&mut self, name: &str) -> Option<Result<Snapshot, String>> {
        let output = self.outputs.iter_mut().find(|o| o.output.name() == name)?;
        let (width, height) = (output.image.width(), output.image.height());
        let region = Rectangle::from_size(Size::from((width as i32, height as i32)));
        let renderer = &mut self.renderer;
        let result = (|| {
            let target = renderer
                .bind(&mut output.image)
                .map_err(|e| e.to_string())?;
            let mapping = renderer
                .copy_framebuffer(&target, region, Fourcc::Abgr8888)
                .map_err(|e| e.to_string())?;
            let bytes = renderer.map_texture(&mapping).map_err(|e| e.to_string())?;
            let len = width * height * 4;
            let rgba = bytes
                .get(..len)
                .ok_or_else(|| "short framebuffer copy".to_owned())?
                .to_vec();
            Ok(Snapshot {
                width: width as u32,
                height: height as u32,
                rgba,
            })
        })();
        Some(result)
    }
}

/// Requests a frame on `name`. The vblank timer is armed only while a redraw is pending.
pub fn schedule_redraw(state: &mut State, name: &str) {
    let Backend::Headless(backend) = &mut state.backend;
    let Some(output) = backend.outputs.iter_mut().find(|o| o.output.name() == name) else {
        return;
    };
    if output.redraw_pending {
        return;
    }
    output.redraw_pending = true;
    let interval = Duration::from_micros(1_000_000_000 / u64::from(output.refresh_mhz.max(1)));
    let name = name.to_owned();
    let inserted = state.loop_handle.insert_source(
        Timer::from_duration(interval),
        move |_, _, data: &mut LoopData| {
            render(&mut data.state, &name);
            TimeoutAction::Drop
        },
    );
    if let Err(e) = inserted {
        warn!(error = %e, "cannot arm the vblank timer");
    }
}

fn render(state: &mut State, name: &str) {
    let clear = color(state.config.background_color);
    let Backend::Headless(backend) = &mut state.backend;
    let Some(output) = backend.outputs.iter_mut().find(|o| o.output.name() == name) else {
        return;
    };
    output.redraw_pending = false;
    // The image keeps its contents between frames, so only the first frame has unknown age.
    let age = usize::from(output.rendered_once);
    let elements: &[SolidColorRenderElement] = &[];
    let damaged = match backend.renderer.bind(&mut output.image) {
        Ok(mut target) => match output.damage_tracker.render_output(
            &mut backend.renderer,
            &mut target,
            age,
            elements,
            clear,
        ) {
            Ok(result) => result.damage.is_some(),
            Err(e) => {
                warn!(output = name, error = ?e, "rendering failed");
                false
            }
        },
        Err(e) => {
            warn!(output = name, error = %e, "cannot bind the output image");
            false
        }
    };
    output.rendered_once = true;
    if damaged {
        output.frames += 1;
        debug!(output = name, frames = output.frames, "frame rendered");
    }
}

fn color(rgba: Rgba) -> Color32F {
    let c = |v: u8| f32::from(v) / 255.0;
    Color32F::new(c(rgba.r), c(rgba.g), c(rgba.b), c(rgba.a))
}
