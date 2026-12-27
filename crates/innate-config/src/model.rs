//! The validated configuration model (data-model.md "Config").

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub keyboard: KeyboardConfig,
    pub pointer: PointerConfig,
    pub touchpad: TouchpadConfig,
    pub outputs: Vec<OutputConfig>,
    pub mod_key: ModKey,
    pub binds: BTreeMap<KeyCombo, Binding>,
    pub spawn_at_startup: Vec<Vec<String>>,
    pub auto_reload: bool,
    pub background_color: Rgba,
    pub lock_color: Rgba,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardConfig {
    pub layout: String,
    pub variant: String,
    pub model: String,
    pub options: String,
    /// Keys per second, 1..=1000.
    pub repeat_rate: u32,
    /// Milliseconds, 100..=5000.
    pub repeat_delay: u32,
    pub numlock: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointerConfig {
    /// -1.0..=1.0.
    pub accel_speed: f64,
    pub accel_profile: AccelProfile,
    pub natural_scroll: bool,
    pub left_handed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TouchpadConfig {
    pub accel_speed: f64,
    pub accel_profile: AccelProfile,
    pub natural_scroll: bool,
    pub left_handed: bool,
    pub tap: bool,
    /// Disable while typing.
    pub dwt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelProfile {
    Adaptive,
    Flat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutputConfig {
    pub matcher: OutputMatch,
    pub enabled: bool,
    pub mode: Option<OutputMode>,
    pub position: Option<(i32, i32)>,
    pub scale: Option<f64>,
    pub transform: Option<Transform>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputMatch {
    Name(String),
    MakeModelSerial {
        make: Option<String>,
        model: Option<String>,
        serial: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutputMode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

/// The modifier that `Mod` stands for in bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKey {
    Super,
    Alt,
    Ctrl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Modifier {
    Mod,
    Super,
    Alt,
    Ctrl,
    Shift,
}

/// A set of modifiers plus a key (an xkb keysym name).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyCombo {
    pub modifiers: BTreeSet<Modifier>,
    pub key: String,
}

impl KeyCombo {
    pub fn new(modifiers: &[Modifier], key: &str) -> Self {
        Self {
            modifiers: modifiers.iter().copied().collect(),
            key: key.to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub action: Action,
    /// Repeat while held, at the keyboard repeat rate.
    pub repeat: bool,
}

/// A bindable action; each maps 1:1 to an IPC command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Spawn(Vec<String>),
    WindowCycle(Direction),
    WindowClose,
    WindowFullscreenToggle,
    OutputFocusNext,
    WindowMoveToOutput,
    Reload,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// One configuration error, located in its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
    pub message: String,
}
