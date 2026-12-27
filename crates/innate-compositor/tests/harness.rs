//! The test-only IPC harness (`test.input`, `test.capture`, `test.stats`) with no clients.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers panic on failure"
)]

use std::time::{Duration, Instant};

use innate_ipc::{ClientError, Command, ErrorCode, ServerMessage};
use innate_testkit::{Button, TestInstance};
use serde_json::json;

const BACKGROUND: [u8; 4] = [0x30, 0x30, 0x30, 0xff];

fn start() -> TestInstance {
    TestInstance::start(&[("HEADLESS-1", 800, 600)])
}

/// Waits until `output` has rendered at least one frame.
fn wait_for_first_frame(inst: &TestInstance, output: &str) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let frames = inst.stats().frames.get(output).copied().unwrap_or(0);
        if frames >= 1 {
            return frames;
        }
        assert!(Instant::now() < deadline, "{output} never rendered a frame");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn capture_without_clients_is_the_background_colour() {
    let inst = start();
    wait_for_first_frame(&inst, "HEADLESS-1");
    let image = inst.capture("HEADLESS-1");
    assert_eq!((image.width, image.height), (800, 600));
    assert_eq!(image.data.len(), 800 * 600 * 4);
    for y in 0..image.height {
        for x in 0..image.width {
            let pixel = image.pixel(x, y);
            assert_eq!(pixel, BACKGROUND, "pixel ({x}, {y})");
        }
    }
}

#[test]
fn capture_of_an_unknown_output_is_not_found() {
    let inst = start();
    match inst.ipc(Command::TestCapture {
        output: "NOPE-1".into(),
    }) {
        Err(ClientError::Remote(body)) => assert_eq!(body.code, ErrorCode::NotFound),
        other => panic!("expected not_found, got {other:?}"),
    }
}

#[test]
fn injected_input_is_acknowledged_after_processing() {
    let inst = start();
    inst.key("Super+x");
    inst.pointer_move("HEADLESS-1", 10.0, 10.0);
    inst.click(Button::Left);
    inst.scroll(0.0, 1.0);
    // The compositor is still responsive after processing all of it.
    inst.ipc(Command::Version).expect("version");
}

#[test]
fn malformed_input_event_is_bad_args_and_connection_stays_usable() {
    let inst = start();
    let mut client = inst.connect();
    client
        .send_raw(
            json!({"id": 1, "cmd": "test.input", "args": {"events": [{"type": "key"}]}})
                .to_string()
                .as_bytes(),
        )
        .expect("send");
    match client.read_message().expect("a reply") {
        ServerMessage::Reply(reply) => {
            let body = reply.outcome.expect_err("must be rejected");
            assert_eq!(body.code, ErrorCode::BadArgs);
        }
        other => panic!("expected a reply, got {other:?}"),
    }
    client
        .request(Command::Version)
        .expect("the connection is still usable");
}

#[test]
fn stats_report_frames_and_cpu_time() {
    let inst = start();
    wait_for_first_frame(&inst, "HEADLESS-1");
    let stats = inst.stats();
    assert!(stats.frames.contains_key("HEADLESS-1"));
    assert_eq!(stats.frames.len(), 1, "one entry per output");
    assert!(stats.cpu_time_ns > 0, "process CPU time is reported");
}

#[test]
fn no_damage_means_no_new_frames_and_identical_captures() {
    let inst = start();
    wait_for_first_frame(&inst, "HEADLESS-1");
    let before = inst.stats().frames["HEADLESS-1"];
    let first = inst.capture("HEADLESS-1");
    let second = inst.capture("HEADLESS-1");
    let after = inst.stats().frames["HEADLESS-1"];
    assert!(first == second, "captures without damage are identical");
    assert_eq!(before, after, "no frames are rendered without damage");
}
