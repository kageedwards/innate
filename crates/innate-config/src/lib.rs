//! Innate KDL configuration: parsing, validation, defaults and diffing (Smithay-free).

#![forbid(unsafe_code)]

mod defaults;
mod model;

use std::io;
use std::path::Path;

pub use model::*;

/// Loads the configuration at `path`. A missing or empty file gives the built-in defaults.
pub fn load(path: &Path) -> Result<Config, Vec<Diagnostic>> {
    let diagnostic = |message: String| {
        vec![Diagnostic {
            file: path.to_owned(),
            line: 1,
            column: 1,
            message,
        }]
    };
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(diagnostic(format!("cannot read the file: {e}"))),
    };
    if source.trim().is_empty() {
        return Ok(Config::default());
    }
    // KDL parsing arrives with user story 5.
    Err(diagnostic(
        "configuration files are not supported yet; remove the file to use the defaults".into(),
    ))
}
