//! Input helpers for `TestInstance`, built on `test.input`.

use innate_ipc::{AxisSource, ButtonName, ButtonSpec, Command, InputEvent, KeySpec, PressState};

use crate::instance::TestInstance;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl From<Button> for ButtonSpec {
    fn from(button: Button) -> Self {
        Self::Named(match button {
            Button::Left => ButtonName::Left,
            Button::Right => ButtonName::Right,
            Button::Middle => ButtonName::Middle,
        })
    }
}

/// The keysym pressed for a modifier name in a combo.
fn modifier_keysym(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "super" | "mod" | "logo" => Some("Super_L"),
        "shift" => Some("Shift_L"),
        "ctrl" | "control" => Some("Control_L"),
        "alt" => Some("Alt_L"),
        _ => None,
    }
}

fn key(name: &str, state: PressState) -> InputEvent {
    InputEvent::Key {
        key: KeySpec::Name(name.to_owned()),
        state,
    }
}

impl TestInstance {
    /// Sends events and waits until the compositor has processed them.
    pub fn input(&self, events: Vec<InputEvent>) {
        self.ipc(Command::TestInput { events })
            .unwrap_or_else(|e| panic!("test.input: {e}"));
    }

    /// Presses and releases a combo such as `"Super+Shift+Tab"`. `Mod` means Super.
    pub fn key(&self, combo: &str) {
        let parts: Vec<&str> = combo.split('+').collect();
        let (last, modifiers) = parts.split_last().expect("non-empty combo");
        let modifiers: Vec<&str> = modifiers
            .iter()
            .map(|m| modifier_keysym(m).unwrap_or_else(|| panic!("unknown modifier '{m}'")))
            .collect();
        let mut events = Vec::new();
        events.extend(modifiers.iter().map(|m| key(m, PressState::Pressed)));
        events.push(key(last, PressState::Pressed));
        events.push(key(last, PressState::Released));
        events.extend(modifiers.iter().rev().map(|m| key(m, PressState::Released)));
        self.input(events);
    }

    /// Types `text` one key at a time, holding Shift for uppercase letters.
    pub fn type_text(&self, text: &str) {
        let mut events = Vec::new();
        for c in text.chars() {
            let (name, shift) = match c {
                ' ' => ("space".to_owned(), false),
                '\n' => ("Return".to_owned(), false),
                '\t' => ("Tab".to_owned(), false),
                c if c.is_ascii_uppercase() => (c.to_ascii_lowercase().to_string(), true),
                c => (c.to_string(), false),
            };
            if shift {
                events.push(key("Shift_L", PressState::Pressed));
            }
            events.push(key(&name, PressState::Pressed));
            events.push(key(&name, PressState::Released));
            if shift {
                events.push(key("Shift_L", PressState::Released));
            }
        }
        self.input(events);
    }

    /// Moves the pointer to output-local logical coordinates.
    pub fn pointer_move(&self, output: &str, x: f64, y: f64) {
        self.input(vec![InputEvent::PointerMotionAbsolute {
            output: output.to_owned(),
            x,
            y,
        }]);
    }

    pub fn click(&self, button: Button) {
        self.input(vec![
            InputEvent::PointerButton {
                button: button.into(),
                state: PressState::Pressed,
            },
            InputEvent::PointerButton {
                button: button.into(),
                state: PressState::Released,
            },
        ]);
    }

    /// Scrolls by wheel steps; positive `dy` scrolls down.
    pub fn scroll(&self, dx: f64, dy: f64) {
        self.input(vec![InputEvent::PointerAxis {
            vertical: dy,
            horizontal: dx,
            source: AxisSource::Wheel,
        }]);
    }

    pub fn touch_down(&self, slot: u32, output: &str, x: f64, y: f64) {
        self.input(vec![InputEvent::TouchDown {
            slot,
            output: output.to_owned(),
            x,
            y,
        }]);
    }

    pub fn touch_motion(&self, slot: u32, output: &str, x: f64, y: f64) {
        self.input(vec![InputEvent::TouchMotion {
            slot,
            output: output.to_owned(),
            x,
            y,
        }]);
    }

    pub fn touch_up(&self, slot: u32) {
        self.input(vec![InputEvent::TouchUp { slot }]);
    }
}
