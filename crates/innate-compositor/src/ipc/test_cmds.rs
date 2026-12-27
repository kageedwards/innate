//! Test-only IPC commands: `test.capture` and `test.stats`.

use std::collections::BTreeMap;

use base64::Engine;
use innate_ipc::{ErrorBody, ErrorCode};
use serde_json::{Value, json};

use crate::backend::Backend;
use crate::state::State;

/// The last rendered frame of `output` as a base64 PNG.
pub fn capture(state: &mut State, output: &str) -> Result<Value, ErrorBody> {
    let Backend::Headless(backend) = &mut state.backend;
    let snapshot = backend
        .snapshot(output)
        .ok_or_else(|| ErrorBody {
            code: ErrorCode::NotFound,
            message: format!("no output '{output}'"),
            details: None,
        })?
        .map_err(internal)?;
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, snapshot.width, snapshot.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| internal(e.to_string()))?;
        writer
            .write_image_data(&snapshot.rgba)
            .map_err(|e| internal(e.to_string()))?;
    }
    Ok(json!({
        "width": snapshot.width,
        "height": snapshot.height,
        "png_base64": base64::engine::general_purpose::STANDARD.encode(png_bytes),
    }))
}

/// Frames rendered per output and the process CPU time.
pub fn stats(state: &State) -> Value {
    let Backend::Headless(backend) = &state.backend;
    let frames: BTreeMap<String, u64> = backend
        .outputs()
        .iter()
        .map(|o| (o.output.name(), o.frames))
        .collect();
    let cpu = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    let cpu_time_ns = u64::try_from(cpu.tv_sec).unwrap_or(0) * 1_000_000_000
        + u64::try_from(cpu.tv_nsec).unwrap_or(0);
    json!({ "frames": frames, "cpu_time_ns": cpu_time_ns })
}

fn internal(message: String) -> ErrorBody {
    ErrorBody {
        code: ErrorCode::BadArgs,
        message,
        details: None,
    }
}
