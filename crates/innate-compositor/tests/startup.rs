//! Headless startup, runtime files and the basic IPC commands (contracts/ipc.md, cli.md).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers panic on failure"
)]

use std::fs;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::Path;

use innate_ipc::{Command, EventKind};
use innate_testkit::TestInstance;
use serde_json::json;

fn mode(path: &Path) -> u32 {
    fs::metadata(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .permissions()
        .mode()
        & 0o777
}

fn is_socket(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_socket())
        .unwrap_or(false)
}

#[test]
fn version_reports_crate_and_protocol_version() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let version = inst.ipc(Command::Version).expect("version");
    assert_eq!(
        version,
        json!({"innate": env!("CARGO_PKG_VERSION"), "protocol": 1})
    );
}

#[test]
fn runtime_sockets_exist_with_private_modes() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);

    let wayland = inst.wayland_socket();
    assert_eq!(wayland, inst.runtime_dir().join(inst.wayland_display()));
    assert!(is_socket(&wayland), "{} is a socket", wayland.display());

    let ipc = inst.ipc_socket();
    let ipc_dir = inst.runtime_dir().join("innate");
    assert_eq!(
        ipc,
        ipc_dir.join(format!("ipc-{}.sock", inst.wayland_display()))
    );
    assert!(is_socket(&ipc), "{} is a socket", ipc.display());
    assert_eq!(mode(&ipc_dir), 0o700, "IPC directory mode");
    assert_eq!(mode(&ipc), 0o600, "IPC socket mode");
}

#[test]
fn shutdown_exits_zero_and_removes_sockets() {
    let mut inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let wayland = inst.wayland_socket();
    let ipc = inst.ipc_socket();
    assert!(is_socket(&wayland) && is_socket(&ipc));

    let status = inst.shutdown();
    assert_eq!(status.code(), Some(0), "clean exit: {status:?}");
    assert!(!wayland.exists(), "Wayland socket removed");
    assert!(!ipc.exists(), "IPC socket removed");
}

#[test]
fn second_instance_on_same_display_fails_with_exit_code_1() {
    let first = TestInstance::start(&[("HEADLESS-1", 800, 600)]);

    let err = TestInstance::builder()
        .output("HEADLESS-1", 800, 600)
        .runtime_dir(first.runtime_dir())
        .wayland_display(first.wayland_display())
        .try_start()
        .expect_err("the display is already in use");
    assert_eq!(err.exit_code(), Some(1), "stderr: {}", err.stderr());

    // The first instance is unaffected and keeps its sockets.
    assert!(is_socket(&first.wayland_socket()));
    assert!(is_socket(&first.ipc_socket()));
    first
        .ipc(Command::Version)
        .expect("first instance still answers");
}

#[test]
fn stale_ipc_socket_is_replaced() {
    let runtime = tempfile::Builder::new()
        .prefix("innate-stale-")
        .tempdir()
        .expect("tempdir");
    fs::set_permissions(runtime.path(), fs::Permissions::from_mode(0o700)).expect("chmod");
    let display = "innate-stale-test";
    let ipc_dir = runtime.path().join("innate");
    fs::create_dir(&ipc_dir).expect("mkdir");
    fs::set_permissions(&ipc_dir, fs::Permissions::from_mode(0o700)).expect("chmod");
    let stale = ipc_dir.join(format!("ipc-{display}.sock"));
    drop(UnixListener::bind(&stale).expect("bind"));
    assert!(
        is_socket(&stale),
        "a leftover socket file nobody listens on"
    );

    let inst = TestInstance::builder()
        .output("HEADLESS-1", 800, 600)
        .runtime_dir(runtime.path())
        .wayland_display(display)
        .try_start()
        .unwrap_or_else(|e| panic!("startup must succeed: {}", e.stderr()));
    assert_eq!(inst.ipc_socket(), stale);
    inst.ipc(Command::Version)
        .expect("the replaced socket answers");
}

#[test]
fn get_outputs_returns_the_headless_output() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let outputs = inst.ipc(Command::GetOutputs).expect("get_outputs");
    assert_eq!(
        outputs,
        json!([{
            "name": "HEADLESS-1",
            "make": "Innate",
            "model": "Headless",
            "serial": null,
            "enabled": true,
            "focused": true,
            "mode": {"width": 800, "height": 600, "refresh_mhz": 60000},
            "position": [0, 0],
            "scale": 1.0,
            "transform": "normal",
            "logical_size": [800, 600]
        }])
    );
}

#[test]
fn get_windows_is_empty_without_clients() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    assert_eq!(
        inst.ipc(Command::GetWindows { output: None })
            .expect("get_windows"),
        json!([])
    );
}

#[test]
fn subscribe_acknowledges_the_subscribed_kinds() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let mut client = inst.connect();
    let reply = client
        .request(Command::Subscribe {
            events: vec![EventKind::OutputAdded],
        })
        .expect("subscribe");
    assert_eq!(reply, json!({"subscribed": ["output_added"]}));
}

#[test]
fn subscribe_to_an_unknown_event_kind_is_bad_args() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let reply =
        inst.ipc_raw(&json!({"id": 1, "cmd": "subscribe", "args": {"events": ["no_such_event"]}}));
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["error"]["code"], "bad_args");
}

#[test]
fn requests_still_work_after_subscribing() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let mut client = inst.connect();
    client
        .request(Command::Subscribe {
            events: vec![EventKind::OutputAdded],
        })
        .expect("subscribe");
    let version = client.request(Command::Version).expect("version");
    assert_eq!(version["protocol"], 1);
}

#[test]
fn unknown_command_is_unknown_cmd() {
    let inst = TestInstance::start(&[("HEADLESS-1", 800, 600)]);
    let reply = inst.ipc_raw(&json!({"id": "x", "cmd": "nope"}));
    assert_eq!(reply["id"], "x");
    assert_eq!(reply["error"]["code"], "unknown_cmd");
}
