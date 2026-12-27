//! Harness that spawns isolated headless Innate instances for integration tests.

#![forbid(unsafe_code)]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a test harness: failures panic the calling test"
)]

mod input;
mod instance;

pub use input::Button;
pub use instance::{Builder, RgbaImage, StartError, Stats, TestInstance};
