//! IPC server, dispatch and event fan-out.

pub mod dispatch;
pub mod events;
pub mod server;
#[cfg(feature = "testing")]
pub mod test_cmds;
