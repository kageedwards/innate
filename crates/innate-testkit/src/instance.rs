//! `TestInstance`: one headless compositor process with its own runtime and config
//! directories (data-model.md "Test instance", research R10).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use innate_ipc::{ClientError, Command, IpcClient, ServerMessage, encode_reply};
use serde_json::Value;
use tempfile::TempDir;

const START_TIMEOUT: Duration = Duration::from_secs(10);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);
/// Session tools replaced by recording fakes (research R10, SC-011).
const SHIMMED_TOOLS: &[&str] = &["systemctl", "dbus-update-activation-environment"];

static NEXT_DISPLAY: AtomicU32 = AtomicU32::new(0);

/// The compositor binary: `$INNATE_BIN`, else `$CARGO_BIN_EXE_innate` (set by `cargo test`),
/// else the nearest `innate` executable above the test executable.
fn innate_binary() -> PathBuf {
    for var in ["INNATE_BIN", "CARGO_BIN_EXE_innate"] {
        if let Some(path) = std::env::var_os(var).filter(|p| !p.is_empty()) {
            return PathBuf::from(path);
        }
    }
    let exe = std::env::current_exe().expect("current test executable");
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join("innate"))
        .find(|candidate| candidate.is_file())
        .expect("the innate binary; set INNATE_BIN")
}

/// The compositor exited before it became ready.
#[derive(Debug)]
pub struct StartError {
    status: Option<ExitStatus>,
    stderr: String,
}

impl StartError {
    pub fn exit_code(&self) -> Option<i32> {
        self.status.and_then(|s| s.code())
    }

    pub fn stderr(&self) -> &str {
        &self.stderr
    }
}

#[derive(Debug, Default)]
pub struct Builder {
    outputs: Vec<(String, u32, u32)>,
    runtime_dir: Option<PathBuf>,
    wayland_display: Option<String>,
}

impl Builder {
    pub fn output(mut self, name: &str, width: u32, height: u32) -> Self {
        self.outputs.push((name.to_owned(), width, height));
        self
    }

    /// Uses an existing runtime directory instead of a fresh one; it is not removed on drop.
    pub fn runtime_dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.runtime_dir = Some(dir.as_ref().to_owned());
        self
    }

    pub fn wayland_display(mut self, name: &str) -> Self {
        self.wayland_display = Some(name.to_owned());
        self
    }

    pub fn start(self) -> TestInstance {
        self.try_start()
            .unwrap_or_else(|e| panic!("innate failed to start: {:?}\n{}", e.status, e.stderr))
    }

    pub fn try_start(self) -> Result<TestInstance, StartError> {
        let (runtime_dir, owned_runtime) = match self.runtime_dir {
            Some(dir) => (dir, None),
            None => {
                let dir = tempdir("innate-runtime-");
                fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))
                    .expect("chmod runtime dir");
                (dir.path().to_owned(), Some(dir))
            }
        };
        let config_home = tempdir("innate-config-");
        let shim_dir = tempdir("innate-shims-");
        write_shims(shim_dir.path());
        let wayland_display = self.wayland_display.unwrap_or_else(|| {
            format!(
                "innate-test-{}-{}",
                std::process::id(),
                NEXT_DISPLAY.fetch_add(1, Ordering::Relaxed)
            )
        });

        let stderr_path = shim_dir.path().join("stderr.log");
        let stderr = fs::File::create(&stderr_path).expect("stderr log");
        let mut process = Process::new(innate_binary());
        process
            .arg("--backend")
            .arg("headless")
            .arg("--config")
            .arg(config_home.path().join("innate").join("config.kdl"));
        for (name, width, height) in &self.outputs {
            process
                .arg("--headless-output")
                .arg(format!("{name}:{width}x{height}"));
        }
        let path = match std::env::var_os("PATH") {
            Some(path) => {
                let mut dirs = vec![shim_dir.path().to_owned()];
                dirs.extend(std::env::split_paths(&path));
                std::env::join_paths(dirs).expect("PATH")
            }
            None => shim_dir.path().as_os_str().to_owned(),
        };
        for (key, _) in std::env::vars_os() {
            let sanitised = key == "DBUS_SESSION_BUS_ADDRESS"
                || key == "NOTIFY_SOCKET"
                || key == "DISPLAY"
                || key == "INNATE_SOCK"
                || key.to_string_lossy().starts_with("SYSTEMD_");
            if sanitised {
                process.env_remove(&key);
            }
        }
        process
            .env("XDG_RUNTIME_DIR", &runtime_dir)
            .env("XDG_CONFIG_HOME", config_home.path())
            .env("WAYLAND_DISPLAY", &wayland_display)
            .env("PATH", path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr);
        let mut child = process.spawn().expect("spawn innate");

        let ipc_socket = runtime_dir
            .join("innate")
            .join(format!("ipc-{wayland_display}.sock"));
        let deadline = Instant::now() + START_TIMEOUT;
        let client = loop {
            if let Some(status) = child.try_wait().expect("wait for innate") {
                return Err(StartError {
                    status: Some(status),
                    stderr: fs::read_to_string(&stderr_path).unwrap_or_default(),
                });
            }
            // Another instance may own the socket path, so only our child counts as ready.
            if let Ok(stream) = UnixStream::connect(&ipc_socket) {
                let ours = rustix::net::sockopt::socket_peercred(&stream)
                    .is_ok_and(|cred| cred.pid.as_raw_nonzero().get() as u32 == child.id());
                if ours {
                    let mut client = IpcClient::from_stream(stream).expect("IPC client");
                    if client.request(Command::Version).is_ok() {
                        break client;
                    }
                }
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(StartError {
                    status: None,
                    stderr: fs::read_to_string(&stderr_path).unwrap_or_default(),
                });
            }
            std::thread::sleep(Duration::from_millis(10));
        };

        Ok(TestInstance {
            child,
            exit_status: None,
            runtime_dir,
            _owned_runtime: owned_runtime,
            _config_home: config_home,
            shim_dir,
            wayland_display,
            ipc_socket,
            client: RefCell::new(client),
        })
    }
}

fn tempdir(prefix: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .expect("temporary directory")
}

fn write_shims(dir: &Path) {
    for tool in SHIMMED_TOOLS {
        let path = dir.join(tool);
        let log = dir.join("calls.log");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"{tool} $*\" >> '{}'\n",
            log.display()
        );
        fs::write(&path, script).expect("write shim");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod shim");
    }
}

/// An RGBA8 image, row-major, 4 bytes per pixel.
#[derive(Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbaImage {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }
}

impl std::fmt::Debug for RgbaImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RgbaImage({}x{})", self.width, self.height)
    }
}

/// `test.stats`: frames rendered per output and the process CPU time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    pub frames: BTreeMap<String, u64>,
    pub cpu_time_ns: u64,
}

pub struct TestInstance {
    child: Child,
    exit_status: Option<ExitStatus>,
    runtime_dir: PathBuf,
    _owned_runtime: Option<TempDir>,
    _config_home: TempDir,
    shim_dir: TempDir,
    wayland_display: String,
    ipc_socket: PathBuf,
    client: RefCell<IpcClient>,
}

impl TestInstance {
    /// Starts an instance with the given headless outputs, panicking if it fails.
    pub fn start(outputs: &[(&str, u32, u32)]) -> Self {
        outputs
            .iter()
            .fold(Self::builder(), |b, (name, w, h)| b.output(name, *w, *h))
            .start()
    }

    pub fn builder() -> Builder {
        Builder::default()
    }

    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    pub fn wayland_display(&self) -> &str {
        &self.wayland_display
    }

    pub fn wayland_socket(&self) -> PathBuf {
        self.runtime_dir.join(&self.wayland_display)
    }

    pub fn ipc_socket(&self) -> PathBuf {
        self.ipc_socket.clone()
    }

    /// The directory of the recording session-tool shims.
    pub fn shim_dir(&self) -> &Path {
        self.shim_dir.path()
    }

    /// Sends `command` on the instance's own connection.
    pub fn ipc(&self, command: Command) -> Result<Value, ClientError> {
        self.client.borrow_mut().request(command)
    }

    /// Sends one raw request object and returns the raw reply object.
    pub fn ipc_raw(&self, request: &Value) -> Value {
        let mut client = self.client.borrow_mut();
        client
            .send_raw(request.to_string().as_bytes())
            .expect("send raw request");
        loop {
            match client.read_message().expect("reply") {
                ServerMessage::Reply(reply) => {
                    return serde_json::from_slice(&encode_reply(&reply)).expect("reply JSON");
                }
                ServerMessage::Event(_) => {}
            }
        }
    }

    /// Opens a new IPC connection.
    pub fn connect(&self) -> IpcClient {
        IpcClient::connect(&self.ipc_socket).expect("connect to the IPC socket")
    }

    pub fn capture(&self, output: &str) -> RgbaImage {
        let result = self
            .ipc(Command::TestCapture {
                output: output.to_owned(),
            })
            .unwrap_or_else(|e| panic!("test.capture {output}: {e}"));
        let encoded = result["png_base64"].as_str().expect("png_base64");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("base64");
        let decoder = png::Decoder::new(Cursor::new(bytes));
        let mut reader = decoder.read_info().expect("PNG header");
        let mut data = vec![0; reader.output_buffer_size().expect("PNG size")];
        let info = reader.next_frame(&mut data).expect("PNG data");
        assert_eq!(info.color_type, png::ColorType::Rgba, "RGBA capture");
        assert_eq!(info.bit_depth, png::BitDepth::Eight, "8-bit capture");
        data.truncate(info.buffer_size());
        RgbaImage {
            width: info.width,
            height: info.height,
            data,
        }
    }

    pub fn stats(&self) -> Stats {
        let result = self
            .ipc(Command::TestStats)
            .unwrap_or_else(|e| panic!("test.stats: {e}"));
        let frames = result["frames"]
            .as_object()
            .expect("frames")
            .iter()
            .map(|(name, n)| (name.clone(), n.as_u64().expect("frame count")))
            .collect();
        Stats {
            frames,
            cpu_time_ns: result["cpu_time_ns"].as_u64().expect("cpu_time_ns"),
        }
    }

    /// Asks the compositor to exit (SIGTERM) and waits for it.
    pub fn shutdown(&mut self) -> ExitStatus {
        if let Some(status) = self.exit_status {
            return status;
        }
        let pid = rustix::process::Pid::from_raw(self.child.id() as i32).expect("child pid");
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).expect("SIGTERM");
        let deadline = Instant::now() + EXIT_TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().expect("wait for innate") {
                self.exit_status = Some(status);
                return status;
            }
            if Instant::now() > deadline {
                let _ = self.child.kill();
                panic!("innate did not exit within {EXIT_TIMEOUT:?} of SIGTERM");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl std::fmt::Debug for TestInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestInstance")
            .field("pid", &self.child.id())
            .field("wayland_display", &self.wayland_display)
            .field("runtime_dir", &self.runtime_dir)
            .finish_non_exhaustive()
    }
}

impl Drop for TestInstance {
    fn drop(&mut self) {
        if self.exit_status.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
