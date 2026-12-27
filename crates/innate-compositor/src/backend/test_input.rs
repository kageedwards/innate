//! Test-only input injection (`test.input`): a Smithay `InputBackend` fed from IPC, so injected
//! events take the same path as libinput and winit events.

use innate_ipc::{
    AxisSource, ButtonName, ButtonSpec, ErrorBody, ErrorCode, InputEvent, KeySpec, PressState,
};
use smithay::backend::input::{
    self, AbsolutePositionEvent, Axis, AxisRelativeDirection, ButtonState, Device,
    DeviceCapability, Event, InputBackend, KeyState, KeyboardKeyEvent, Keycode, PointerAxisEvent,
    PointerButtonEvent, PointerMotionAbsoluteEvent, TouchDownEvent, TouchEvent, TouchFrameEvent,
    TouchMotionEvent, TouchSlot, TouchUpEvent, UnusedEvent,
};
use smithay::input::keyboard::xkb;
use smithay::utils::{Logical, Point};

use crate::state::State;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
/// xkb keycodes are evdev codes plus 8.
const EVDEV_OFFSET: u32 = 8;

#[derive(Debug)]
pub struct TestInputBackend;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TestDevice;

impl Device for TestDevice {
    fn id(&self) -> String {
        "innate-test-input".into()
    }

    fn name(&self) -> String {
        "Innate test input".into()
    }

    fn has_capability(&self, capability: DeviceCapability) -> bool {
        matches!(
            capability,
            DeviceCapability::Keyboard | DeviceCapability::Pointer | DeviceCapability::Touch
        )
    }

    fn usb_id(&self) -> Option<(u32, u32)> {
        None
    }

    fn syspath(&self) -> Option<std::path::PathBuf> {
        None
    }
}

impl InputBackend for TestInputBackend {
    type Device = TestDevice;
    type KeyboardKeyEvent = TestKey;
    type PointerAxisEvent = TestAxis;
    type PointerButtonEvent = TestButton;
    type PointerMotionEvent = UnusedEvent;
    type PointerMotionAbsoluteEvent = TestPosition;
    type GestureSwipeBeginEvent = UnusedEvent;
    type GestureSwipeUpdateEvent = UnusedEvent;
    type GestureSwipeEndEvent = UnusedEvent;
    type GesturePinchBeginEvent = UnusedEvent;
    type GesturePinchUpdateEvent = UnusedEvent;
    type GesturePinchEndEvent = UnusedEvent;
    type GestureHoldBeginEvent = UnusedEvent;
    type GestureHoldEndEvent = UnusedEvent;
    type TouchDownEvent = TestTouch;
    type TouchUpEvent = TestTouch;
    type TouchMotionEvent = TestTouch;
    type TouchCancelEvent = UnusedEvent;
    type TouchFrameEvent = TestTouchFrame;
    type TabletToolAxisEvent = UnusedEvent;
    type TabletToolProximityEvent = UnusedEvent;
    type TabletToolTipEvent = UnusedEvent;
    type TabletToolButtonEvent = UnusedEvent;
    type SwitchToggleEvent = UnusedEvent;
    type SpecialEvent = UnusedEvent;
}

macro_rules! test_event {
    ($ty:ty) => {
        impl Event<TestInputBackend> for $ty {
            fn time(&self) -> u64 {
                self.time
            }

            fn device(&self) -> TestDevice {
                TestDevice
            }
        }
    };
}

#[derive(Debug, Clone)]
pub struct TestKey {
    time: u64,
    code: Keycode,
    state: KeyState,
}
test_event!(TestKey);

impl KeyboardKeyEvent<TestInputBackend> for TestKey {
    fn key_code(&self) -> Keycode {
        self.code
    }

    fn state(&self) -> KeyState {
        self.state
    }

    fn count(&self) -> u32 {
        u32::from(self.state == KeyState::Pressed)
    }
}

/// An absolute position in global logical coordinates.
#[derive(Debug, Clone)]
pub struct TestPosition {
    time: u64,
    position: Point<f64, Logical>,
}
test_event!(TestPosition);

impl AbsolutePositionEvent<TestInputBackend> for TestPosition {
    fn x(&self) -> f64 {
        self.position.x
    }

    fn y(&self) -> f64 {
        self.position.y
    }

    fn x_transformed(&self, _width: i32) -> f64 {
        self.position.x
    }

    fn y_transformed(&self, _height: i32) -> f64 {
        self.position.y
    }
}

impl PointerMotionAbsoluteEvent<TestInputBackend> for TestPosition {}

#[derive(Debug, Clone)]
pub struct TestButton {
    time: u64,
    code: u32,
    state: ButtonState,
}
test_event!(TestButton);

impl PointerButtonEvent<TestInputBackend> for TestButton {
    fn button_code(&self) -> u32 {
        self.code
    }

    fn state(&self) -> ButtonState {
        self.state
    }
}

#[derive(Debug, Clone)]
pub struct TestAxis {
    time: u64,
    vertical: f64,
    horizontal: f64,
    source: input::AxisSource,
}
test_event!(TestAxis);

impl PointerAxisEvent<TestInputBackend> for TestAxis {
    fn amount(&self, axis: Axis) -> Option<f64> {
        let steps = match axis {
            Axis::Vertical => self.vertical,
            Axis::Horizontal => self.horizontal,
        };
        // A wheel step scrolls 15 logical pixels, as with libinput.
        Some(match self.source {
            input::AxisSource::Wheel => steps * 15.0,
            _ => steps,
        })
    }

    fn amount_v120(&self, axis: Axis) -> Option<f64> {
        let steps = match axis {
            Axis::Vertical => self.vertical,
            Axis::Horizontal => self.horizontal,
        };
        (self.source == input::AxisSource::Wheel).then_some(steps * 120.0)
    }

    fn source(&self) -> input::AxisSource {
        self.source
    }

    fn relative_direction(&self, _axis: Axis) -> AxisRelativeDirection {
        AxisRelativeDirection::Identical
    }
}

#[derive(Debug, Clone)]
pub struct TestTouch {
    time: u64,
    slot: u32,
    position: Point<f64, Logical>,
}
test_event!(TestTouch);

impl TouchEvent<TestInputBackend> for TestTouch {
    fn slot(&self) -> TouchSlot {
        Some(self.slot).into()
    }
}

impl AbsolutePositionEvent<TestInputBackend> for TestTouch {
    fn x(&self) -> f64 {
        self.position.x
    }

    fn y(&self) -> f64 {
        self.position.y
    }

    fn x_transformed(&self, _width: i32) -> f64 {
        self.position.x
    }

    fn y_transformed(&self, _height: i32) -> f64 {
        self.position.y
    }
}

impl TouchDownEvent<TestInputBackend> for TestTouch {}
impl TouchMotionEvent<TestInputBackend> for TestTouch {}
impl TouchUpEvent<TestInputBackend> for TestTouch {}

#[derive(Debug, Clone)]
pub struct TestTouchFrame {
    time: u64,
}
test_event!(TestTouchFrame);

impl TouchFrameEvent<TestInputBackend> for TestTouchFrame {}

fn bad_args(message: String) -> ErrorBody {
    ErrorBody {
        code: ErrorCode::BadArgs,
        message,
        details: None,
    }
}

/// Resolves keysym names to keycodes of the configured keymap.
struct KeyResolver {
    keymap: xkb::Keymap,
}

impl KeyResolver {
    fn new(state: &State) -> Result<Self, ErrorBody> {
        let keyboard = &state.config.keyboard;
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let options = (!keyboard.options.is_empty()).then(|| keyboard.options.clone());
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "",
            &keyboard.model,
            &keyboard.layout,
            &keyboard.variant,
            options,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or_else(|| bad_args("cannot compile the keymap".into()))?;
        Ok(Self { keymap })
    }

    fn resolve(&self, name: &str) -> Option<Keycode> {
        // `keysym_from_name` panics on interior NUL bytes.
        if name.is_empty() || name.contains('\0') {
            return None;
        }
        let exact = xkb::keysym_from_name(name, xkb::KEYSYM_NO_FLAGS);
        let wanted = if exact.raw() == 0 {
            xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE)
        } else {
            exact
        };
        if wanted.raw() == 0 {
            return None;
        }
        let mut found = None;
        self.keymap.key_for_each(|keymap, code| {
            if found.is_some() {
                return;
            }
            for level in 0..keymap.num_levels_for_key(code, 0) {
                if keymap
                    .key_get_syms_by_level(code, 0, level)
                    .contains(&wanted)
                {
                    found = Some(code);
                    return;
                }
            }
        });
        found
    }
}

/// Handles `test.input`: validates every event, then processes them in order. Returns only
/// after all of them went through `process_input_event`.
pub fn handle(state: &mut State, events: &[InputEvent]) -> Result<(), ErrorBody> {
    let mut resolver = None;
    let mut converted: Vec<input::InputEvent<TestInputBackend>> =
        Vec::with_capacity(events.len() * 2);
    let time = u64::try_from(state.start_time.elapsed().as_micros()).unwrap_or(u64::MAX);
    for event in events {
        match event {
            InputEvent::Key { key, state: press } => {
                let code = match key {
                    KeySpec::Code(code) => code
                        .checked_add(EVDEV_OFFSET)
                        .ok_or_else(|| bad_args(format!("bad keycode {code}")))?
                        .into(),
                    KeySpec::Name(name) => {
                        if resolver.is_none() {
                            resolver = Some(KeyResolver::new(state)?);
                        }
                        resolver
                            .as_ref()
                            .and_then(|r| r.resolve(name))
                            .ok_or_else(|| bad_args(format!("unknown key '{name}'")))?
                    }
                };
                let state = match press {
                    PressState::Pressed => KeyState::Pressed,
                    PressState::Released => KeyState::Released,
                };
                converted.push(input::InputEvent::Keyboard {
                    event: TestKey { time, code, state },
                });
            }
            InputEvent::PointerMotionAbsolute { output, x, y } => {
                let position = global_position(state, output, *x, *y)?;
                converted.push(input::InputEvent::PointerMotionAbsolute {
                    event: TestPosition { time, position },
                });
            }
            InputEvent::PointerButton {
                button,
                state: press,
            } => {
                let code = match button {
                    ButtonSpec::Named(ButtonName::Left) => BTN_LEFT,
                    ButtonSpec::Named(ButtonName::Right) => BTN_RIGHT,
                    ButtonSpec::Named(ButtonName::Middle) => BTN_MIDDLE,
                    ButtonSpec::Code(code) => *code,
                };
                let state = match press {
                    PressState::Pressed => ButtonState::Pressed,
                    PressState::Released => ButtonState::Released,
                };
                converted.push(input::InputEvent::PointerButton {
                    event: TestButton { time, code, state },
                });
            }
            InputEvent::PointerAxis {
                vertical,
                horizontal,
                source,
            } => {
                if !vertical.is_finite() || !horizontal.is_finite() {
                    return Err(bad_args("scroll amounts must be finite".into()));
                }
                let source = match source {
                    AxisSource::Wheel => input::AxisSource::Wheel,
                    AxisSource::Finger => input::AxisSource::Finger,
                };
                converted.push(input::InputEvent::PointerAxis {
                    event: TestAxis {
                        time,
                        vertical: *vertical,
                        horizontal: *horizontal,
                        source,
                    },
                });
            }
            InputEvent::TouchDown { slot, output, x, y } => {
                let position = global_position(state, output, *x, *y)?;
                let event = TestTouch {
                    time,
                    slot: *slot,
                    position,
                };
                converted.push(input::InputEvent::TouchDown { event });
                converted.push(input::InputEvent::TouchFrame {
                    event: TestTouchFrame { time },
                });
            }
            InputEvent::TouchMotion { slot, output, x, y } => {
                let position = global_position(state, output, *x, *y)?;
                let event = TestTouch {
                    time,
                    slot: *slot,
                    position,
                };
                converted.push(input::InputEvent::TouchMotion { event });
                converted.push(input::InputEvent::TouchFrame {
                    event: TestTouchFrame { time },
                });
            }
            InputEvent::TouchUp { slot } => {
                let event = TestTouch {
                    time,
                    slot: *slot,
                    position: Point::default(),
                };
                converted.push(input::InputEvent::TouchUp { event });
                converted.push(input::InputEvent::TouchFrame {
                    event: TestTouchFrame { time },
                });
            }
        }
    }
    for event in converted {
        crate::input::process_input_event(state, event);
    }
    Ok(())
}

/// Converts output-local logical coordinates to global ones.
fn global_position(
    state: &State,
    output: &str,
    x: f64,
    y: f64,
) -> Result<Point<f64, Logical>, ErrorBody> {
    if !x.is_finite() || !y.is_finite() {
        return Err(bad_args("coordinates must be finite".into()));
    }
    let crate::backend::Backend::Headless(backend) = &state.backend;
    let output = backend
        .outputs()
        .iter()
        .find(|o| o.output.name() == output)
        .ok_or_else(|| ErrorBody {
            code: ErrorCode::NotFound,
            message: format!("no output '{output}'"),
            details: None,
        })?;
    Ok(output.output.current_location().to_f64() + Point::from((x, y)))
}
