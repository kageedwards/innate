//! Backends: udev (real session), winit (nested) and headless (tests; research R3).

#[cfg(feature = "testing")]
pub mod headless;
#[cfg(feature = "testing")]
pub mod test_input;

use smithay::output::Output;
use smithay::utils::Transform;

pub enum Backend {
    #[cfg(feature = "testing")]
    Headless(headless::HeadlessBackend),
}

impl Backend {
    /// All outputs as IPC objects, in backend order.
    pub fn outputs(&self) -> Vec<innate_ipc::Output> {
        match *self {
            #[cfg(feature = "testing")]
            Self::Headless(ref backend) => backend
                .outputs()
                .iter()
                .enumerate()
                .map(|(n, o)| output_info(&o.output, n == 0))
                .collect(),
        }
    }
}

pub fn output_info(output: &Output, focused: bool) -> innate_ipc::Output {
    let properties = output.physical_properties();
    let mode = output.current_mode();
    let (width, height) = mode.map_or((0, 0), |m| (m.size.w, m.size.h));
    let scale = output.current_scale().fractional_scale();
    let location = output.current_location();
    let transform = output.current_transform();
    let size = transform.transform_size(
        smithay::utils::Size::<i32, smithay::utils::Physical>::from((width, height)),
    );
    let logical = |v: i32| (f64::from(v) / scale).round() as i32;
    innate_ipc::Output {
        name: output.name(),
        make: Some(properties.make).filter(|s| !s.is_empty()),
        model: Some(properties.model).filter(|s| !s.is_empty()),
        serial: None,
        enabled: true,
        focused,
        mode: innate_ipc::Mode {
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
            refresh_mhz: mode.map_or(0, |m| u32::try_from(m.refresh).unwrap_or(0)),
        },
        position: [location.x, location.y],
        scale,
        transform: ipc_transform(transform),
        logical_size: [logical(size.w), logical(size.h)],
    }
}

fn ipc_transform(transform: Transform) -> innate_ipc::Transform {
    match transform {
        Transform::Normal => innate_ipc::Transform::Normal,
        Transform::_90 => innate_ipc::Transform::Rotate90,
        Transform::_180 => innate_ipc::Transform::Rotate180,
        Transform::_270 => innate_ipc::Transform::Rotate270,
        Transform::Flipped => innate_ipc::Transform::Flipped,
        Transform::Flipped90 => innate_ipc::Transform::Flipped90,
        Transform::Flipped180 => innate_ipc::Transform::Flipped180,
        Transform::Flipped270 => innate_ipc::Transform::Flipped270,
    }
}
