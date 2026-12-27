//! Command-line options (contracts/cli.md `innate`).

use std::path::PathBuf;

use clap::{Parser, ValueEnum};

#[derive(Debug, Parser)]
#[command(name = "innate", version, about = "The Innate Wayland compositor")]
pub struct Cli {
    /// Backend to run on. Default: winit if WAYLAND_DISPLAY or DISPLAY is set, otherwise udev.
    #[arg(long, value_enum)]
    pub backend: Option<BackendKind>,

    /// Configuration file (overrides the XDG lookup).
    #[arg(long, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Opt in to session integration (service manager, message bus, sd_notify).
    #[arg(long)]
    pub session: bool,

    /// Log level; RUST_LOG takes precedence.
    #[arg(long, value_enum, default_value_t = LogLevel::Info)]
    pub log: LogLevel,

    /// Virtual output for the headless backend, as NAME:WxH[@scale]. Repeatable.
    #[arg(long = "headless-output", value_name = "NAME:WxH[@scale]", value_parser = parse_headless_output)]
    pub headless_outputs: Vec<HeadlessOutputSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BackendKind {
    Udev,
    Winit,
    #[cfg(feature = "testing")]
    Headless,
}

impl BackendKind {
    pub fn from_env() -> Self {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some() {
            Self::Winit
        } else {
            Self::Udev
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadlessOutputSpec {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

fn parse_headless_output(spec: &str) -> Result<HeadlessOutputSpec, String> {
    let err = || format!("expected NAME:WxH[@scale], got '{spec}'");
    let (name, rest) = spec.rsplit_once(':').ok_or_else(err)?;
    let (size, scale) = match rest.split_once('@') {
        Some((size, scale)) => (size, scale.parse::<f64>().map_err(|_| err())?),
        None => (rest, 1.0),
    };
    let (width, height) = size.split_once('x').ok_or_else(err)?;
    let width = width.parse::<u32>().map_err(|_| err())?;
    let height = height.parse::<u32>().map_err(|_| err())?;
    let valid = !name.is_empty()
        && (1..=16384).contains(&width)
        && (1..=16384).contains(&height)
        && scale.is_finite()
        && scale > 0.0;
    if !valid {
        return Err(err());
    }
    Ok(HeadlessOutputSpec {
        name: name.to_owned(),
        width,
        height,
        scale,
    })
}
