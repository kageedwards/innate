//! Runtime files: the IPC socket under `$XDG_RUNTIME_DIR/innate/` (research R9b).

use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use tracing::{info, warn};

#[derive(Debug)]
pub enum RuntimeError {
    NoRuntimeDir,
    DisplayInUse(PathBuf),
    Io(PathBuf, io::Error),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuntimeDir => f.write_str("XDG_RUNTIME_DIR is not set"),
            Self::DisplayInUse(path) => write!(
                f,
                "display already in use: another instance listens on {}",
                path.display()
            ),
            Self::Io(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl std::error::Error for RuntimeError {}

pub fn runtime_dir() -> Result<PathBuf, RuntimeError> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .ok_or(RuntimeError::NoRuntimeDir)
}

/// The bound IPC socket. Dropping it removes the socket file.
#[derive(Debug)]
pub struct IpcSocket {
    pub path: PathBuf,
}

impl IpcSocket {
    /// Binds `$runtime_dir/innate/ipc-$display.sock` (directory 0700, socket 0600), replacing
    /// a stale socket and refusing a live one.
    pub fn bind(runtime_dir: &Path, display: &str) -> Result<(Self, UnixListener), RuntimeError> {
        let dir = runtime_dir.join("innate");
        let io_err = |path: &Path| {
            let path = path.to_owned();
            move |e| RuntimeError::Io(path, e)
        };
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(RuntimeError::Io(dir, e)),
        }
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(io_err(&dir))?;

        let path = dir.join(format!("ipc-{display}.sock"));
        if fs::symlink_metadata(&path).is_ok() {
            match UnixStream::connect(&path) {
                Ok(_) => return Err(RuntimeError::DisplayInUse(path)),
                Err(e) => {
                    info!(path = %path.display(), error = %e, "replacing stale IPC socket");
                    fs::remove_file(&path).map_err(io_err(&path))?;
                }
            }
        }
        let listener = UnixListener::bind(&path).map_err(io_err(&path))?;
        let socket = Self { path };
        fs::set_permissions(&socket.path, fs::Permissions::from_mode(0o600))
            .map_err(io_err(&socket.path))?;
        listener
            .set_nonblocking(true)
            .map_err(io_err(&socket.path))?;
        Ok((socket, listener))
    }
}

impl Drop for IpcSocket {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.path) {
            warn!(path = %self.path.display(), error = %e, "cannot remove IPC socket");
        }
    }
}
