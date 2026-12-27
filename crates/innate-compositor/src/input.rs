//! Input handling shared by all backends (research R9).

use smithay::backend::input::{InputBackend, InputEvent};
use tracing::trace;

use crate::state::State;

/// The single entry point for input from every backend.
pub fn process_input_event<B: InputBackend>(_state: &mut State, event: InputEvent<B>) {
    // Routing to clients and bindings arrives with user story 1.
    trace!(kind = event_kind(&event), "input event");
}

fn event_kind<B: InputBackend>(event: &InputEvent<B>) -> &'static str {
    match event {
        InputEvent::Keyboard { .. } => "keyboard",
        InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } => "motion",
        InputEvent::PointerButton { .. } => "button",
        InputEvent::PointerAxis { .. } => "axis",
        InputEvent::TouchDown { .. }
        | InputEvent::TouchMotion { .. }
        | InputEvent::TouchUp { .. }
        | InputEvent::TouchCancel { .. }
        | InputEvent::TouchFrame { .. } => "touch",
        _ => "other",
    }
}
