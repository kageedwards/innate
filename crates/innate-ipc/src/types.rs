//! Message types of the IPC protocol (contracts/ipc.md, protocol version 1).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version reported by `version`.
pub const PROTOCOL_VERSION: u32 = 1;

/// A request id chosen by the client: any JSON number or string, echoed unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Number(serde_json::Number),
    String(String),
}

impl From<i32> for RequestId {
    fn from(n: i32) -> Self {
        Self::Number(n.into())
    }
}

impl From<i64> for RequestId {
    fn from(n: i64) -> Self {
        Self::Number(n.into())
    }
}

impl From<u64> for RequestId {
    fn from(n: u64) -> Self {
        Self::Number(n.into())
    }
}

impl From<&str> for RequestId {
    fn from(s: &str) -> Self {
        Self::String(s.to_owned())
    }
}

impl From<String> for RequestId {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

/// One request: an id and a command with its arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: RequestId,
    pub command: Command,
}

/// Every command of the protocol. On the wire the variant is `cmd` and its fields are `args`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", content = "args")]
pub enum Command {
    #[serde(rename = "version")]
    Version,
    #[serde(rename = "get_outputs")]
    GetOutputs,
    #[serde(rename = "get_windows")]
    GetWindows {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    #[serde(rename = "reload")]
    Reload,
    #[serde(rename = "subscribe")]
    Subscribe { events: Vec<EventKind> },
    #[serde(rename = "spawn")]
    Spawn { argv: Vec<String> },
    #[serde(rename = "window.cycle")]
    WindowCycle {
        direction: Direction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    #[serde(rename = "window.close")]
    WindowClose {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<u64>,
    },
    #[serde(rename = "window.fullscreen_toggle")]
    WindowFullscreenToggle {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<u64>,
    },
    #[serde(rename = "output.focus_next")]
    OutputFocusNext,
    #[serde(rename = "window.move_to_output")]
    WindowMoveToOutput {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    #[serde(rename = "quit")]
    Quit,
    #[serde(rename = "test.input")]
    TestInput { events: Vec<InputEvent> },
    #[serde(rename = "test.capture")]
    TestCapture { output: String },
    #[serde(rename = "test.output_add")]
    TestOutputAdd {
        name: String,
        width: u32,
        height: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refresh_mhz: Option<u32>,
    },
    #[serde(rename = "test.output_remove")]
    TestOutputRemove { output: String },
    #[serde(rename = "test.stats")]
    TestStats,
}

impl Command {
    /// Wire names of all commands, used to tell `unknown_cmd` from `bad_args`.
    pub const NAMES: &'static [&'static str] = &[
        "version",
        "get_outputs",
        "get_windows",
        "reload",
        "subscribe",
        "spawn",
        "window.cycle",
        "window.close",
        "window.fullscreen_toggle",
        "output.focus_next",
        "window.move_to_output",
        "quit",
        "test.input",
        "test.capture",
        "test.output_add",
        "test.output_remove",
        "test.stats",
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Next,
    Previous,
}

/// A synthetic input event for `test.input`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputEvent {
    Key {
        key: KeySpec,
        state: PressState,
    },
    PointerMotionAbsolute {
        output: String,
        x: f64,
        y: f64,
    },
    PointerButton {
        button: ButtonSpec,
        state: PressState,
    },
    PointerAxis {
        vertical: f64,
        horizontal: f64,
        source: AxisSource,
    },
    TouchDown {
        slot: u32,
        output: String,
        x: f64,
        y: f64,
    },
    TouchMotion {
        slot: u32,
        output: String,
        x: f64,
        y: f64,
    },
    TouchUp {
        slot: u32,
    },
}

/// A key given by keysym name (`"Return"`) or by evdev keycode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeySpec {
    Name(String),
    Code(u32),
}

/// A pointer button given by name or by evdev button code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ButtonSpec {
    Named(ButtonName),
    Code(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ButtonName {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PressState {
    Pressed,
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AxisSource {
    Wheel,
    Finger,
}

/// A reply to one request: either a result or an error.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    /// `None` is sent as `"id": null` (the request had no usable id).
    pub id: Option<RequestId>,
    pub outcome: Result<Value, ErrorBody>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Vec<Diagnostic>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    UnknownCmd,
    BadArgs,
    NotFound,
    Locked,
    ConfigInvalid,
    SpawnFailed,
    RequestTooLarge,
}

/// A request that could not be decoded, with the id to answer it with.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestError {
    pub id: Option<RequestId>,
    pub code: ErrorCode,
    pub message: String,
}

impl RequestError {
    pub fn into_reply(self) -> Reply {
        Reply {
            id: self.id,
            outcome: Err(ErrorBody {
                code: self.code,
                message: self.message,
                details: None,
            }),
        }
    }
}

/// An event sent to subscribers as `{"event": "<kind>", ...fields}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    OutputAdded {
        output: Output,
    },
    OutputRemoved {
        name: String,
    },
    OutputChanged {
        output: Output,
    },
    WindowOpened {
        window: Window,
    },
    WindowClosed {
        id: u64,
    },
    WindowChanged {
        window: Window,
    },
    FocusChanged {
        window: Option<u64>,
        output: Option<String>,
    },
    ConfigReloaded {
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        changed: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<Vec<Diagnostic>>,
    },
    LockChanged {
        locked: bool,
    },
}

impl Event {
    pub fn kind(&self) -> EventKind {
        match self {
            Self::OutputAdded { .. } => EventKind::OutputAdded,
            Self::OutputRemoved { .. } => EventKind::OutputRemoved,
            Self::OutputChanged { .. } => EventKind::OutputChanged,
            Self::WindowOpened { .. } => EventKind::WindowOpened,
            Self::WindowClosed { .. } => EventKind::WindowClosed,
            Self::WindowChanged { .. } => EventKind::WindowChanged,
            Self::FocusChanged { .. } => EventKind::FocusChanged,
            Self::ConfigReloaded { .. } => EventKind::ConfigReloaded,
            Self::LockChanged { .. } => EventKind::LockChanged,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    OutputAdded,
    OutputRemoved,
    OutputChanged,
    WindowOpened,
    WindowClosed,
    WindowChanged,
    FocusChanged,
    ConfigReloaded,
    LockChanged,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub name: String,
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub enabled: bool,
    pub focused: bool,
    pub mode: Mode,
    pub position: [i32; 2],
    pub scale: f64,
    pub transform: Transform,
    pub logical_size: [i32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transform {
    #[serde(rename = "normal")]
    Normal,
    #[serde(rename = "90")]
    Rotate90,
    #[serde(rename = "180")]
    Rotate180,
    #[serde(rename = "270")]
    Rotate270,
    #[serde(rename = "flipped")]
    Flipped,
    #[serde(rename = "flipped-90")]
    Flipped90,
    #[serde(rename = "flipped-180")]
    Flipped180,
    #[serde(rename = "flipped-270")]
    Flipped270,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub output: Option<String>,
    pub visible: bool,
    pub focused: bool,
    pub fullscreen: bool,
    pub parent: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// A line received from the server.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerMessage {
    Reply(Reply),
    Event(Event),
}
