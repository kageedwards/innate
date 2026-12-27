//! Codec tests for the IPC protocol (contracts/ipc.md, protocol version 1).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers panic on failure"
)]

use innate_ipc::{
    AxisSource, ButtonName, ButtonSpec, Command, Diagnostic, Direction, ErrorBody, ErrorCode,
    Event, EventKind, InputEvent, KeySpec, Mode, Output, PressState, Reply, Request, RequestError,
    RequestId, ServerMessage, Transform, Window, decode_request, decode_server_message,
    encode_event, encode_reply, encode_request,
};
use proptest::prelude::*;
use serde_json::{Value, json};

fn sample_output() -> Output {
    Output {
        name: "HEADLESS-1".into(),
        make: Some("Innate".into()),
        model: Some("Headless".into()),
        serial: None,
        enabled: true,
        focused: true,
        mode: Mode {
            width: 800,
            height: 600,
            refresh_mhz: 60000,
        },
        position: [0, 0],
        scale: 1.0,
        transform: Transform::Normal,
        logical_size: [800, 600],
    }
}

fn sample_window() -> Window {
    Window {
        id: 7,
        app_id: "foot".into(),
        title: "~".into(),
        output: Some("HEADLESS-1".into()),
        visible: true,
        focused: true,
        fullscreen: false,
        parent: None,
    }
}

fn sample_diagnostic() -> Diagnostic {
    Diagnostic {
        file: "/home/u/.config/innate/config.kdl".into(),
        line: 12,
        column: 5,
        message: "unknown action 'window-closee'".into(),
    }
}

fn all_input_events() -> Vec<InputEvent> {
    vec![
        InputEvent::Key {
            key: KeySpec::Name("Return".into()),
            state: PressState::Pressed,
        },
        InputEvent::Key {
            key: KeySpec::Code(36),
            state: PressState::Released,
        },
        InputEvent::PointerMotionAbsolute {
            output: "HEADLESS-1".into(),
            x: 10.0,
            y: 20.0,
        },
        InputEvent::PointerButton {
            button: ButtonSpec::Named(ButtonName::Left),
            state: PressState::Pressed,
        },
        InputEvent::PointerButton {
            button: ButtonSpec::Code(0x110),
            state: PressState::Released,
        },
        InputEvent::PointerAxis {
            vertical: 1.0,
            horizontal: 0.0,
            source: AxisSource::Wheel,
        },
        InputEvent::PointerAxis {
            vertical: -2.5,
            horizontal: 3.0,
            source: AxisSource::Finger,
        },
        InputEvent::TouchDown {
            slot: 0,
            output: "HEADLESS-1".into(),
            x: 1.0,
            y: 2.0,
        },
        InputEvent::TouchMotion {
            slot: 0,
            output: "HEADLESS-1".into(),
            x: 3.0,
            y: 4.0,
        },
        InputEvent::TouchUp { slot: 0 },
    ]
}

fn all_commands() -> Vec<Command> {
    vec![
        Command::Version,
        Command::GetOutputs,
        Command::GetWindows { output: None },
        Command::GetWindows {
            output: Some("HEADLESS-1".into()),
        },
        Command::Reload,
        Command::Subscribe {
            events: vec![EventKind::OutputAdded, EventKind::LockChanged],
        },
        Command::Spawn {
            argv: vec!["foot".into(), "--server".into()],
        },
        Command::WindowCycle {
            direction: Direction::Next,
            output: None,
        },
        Command::WindowCycle {
            direction: Direction::Previous,
            output: Some("HEADLESS-1".into()),
        },
        Command::WindowClose { window: None },
        Command::WindowClose { window: Some(7) },
        Command::WindowFullscreenToggle { window: Some(7) },
        Command::OutputFocusNext,
        Command::WindowMoveToOutput {
            window: Some(7),
            output: Some("HEADLESS-2".into()),
        },
        Command::Quit,
        Command::TestInput {
            events: all_input_events(),
        },
        Command::TestCapture {
            output: "HEADLESS-1".into(),
        },
        Command::TestOutputAdd {
            name: "HEADLESS-2".into(),
            width: 1024,
            height: 768,
            scale: Some(1.5),
            refresh_mhz: Some(75000),
        },
        Command::TestOutputRemove {
            output: "HEADLESS-2".into(),
        },
        Command::TestStats,
    ]
}

fn all_events() -> Vec<Event> {
    vec![
        Event::OutputAdded {
            output: sample_output(),
        },
        Event::OutputRemoved {
            name: "HEADLESS-1".into(),
        },
        Event::OutputChanged {
            output: sample_output(),
        },
        Event::WindowOpened {
            window: sample_window(),
        },
        Event::WindowClosed { id: 7 },
        Event::WindowChanged {
            window: sample_window(),
        },
        Event::FocusChanged {
            window: Some(7),
            output: Some("HEADLESS-1".into()),
        },
        Event::FocusChanged {
            window: None,
            output: None,
        },
        Event::ConfigReloaded {
            ok: true,
            changed: Some(vec!["binds".into()]),
            details: None,
        },
        Event::ConfigReloaded {
            ok: false,
            changed: None,
            details: Some(vec![sample_diagnostic()]),
        },
        Event::LockChanged { locked: true },
    ]
}

/// Checks the framing of one encoded message and returns it parsed.
fn parse_line(bytes: &[u8]) -> Value {
    assert_eq!(bytes.last(), Some(&b'\n'), "message must end in a newline");
    let body = &bytes[..bytes.len() - 1];
    assert!(!body.contains(&b'\n'), "message must be exactly one line");
    serde_json::from_slice(body).expect("message is JSON")
}

fn decode_json(value: &Value) -> Result<Request, RequestError> {
    decode_request(value.to_string().as_bytes())
}

// --- Requests ---------------------------------------------------------------------------

#[test]
fn every_command_round_trips() {
    for (n, command) in all_commands().into_iter().enumerate() {
        let request = Request {
            id: RequestId::from(n as i64),
            command,
        };
        let bytes = encode_request(&request);
        parse_line(&bytes);
        let decoded = decode_request(&bytes).expect("own encoding decodes");
        assert_eq!(decoded, request);
    }
}

#[test]
fn commands_use_contract_wire_names_with_args_object() {
    let cases = [
        (json!({"id": 1, "cmd": "version"}), Command::Version),
        (json!({"id": 1, "cmd": "get_outputs"}), Command::GetOutputs),
        (
            json!({"id": 1, "cmd": "get_windows", "args": {"output": "DP-1"}}),
            Command::GetWindows {
                output: Some("DP-1".into()),
            },
        ),
        (json!({"id": 1, "cmd": "reload"}), Command::Reload),
        (
            json!({"id": 1, "cmd": "subscribe", "args": {"events": ["output_added", "focus_changed"]}}),
            Command::Subscribe {
                events: vec![EventKind::OutputAdded, EventKind::FocusChanged],
            },
        ),
        (
            json!({"id": 1, "cmd": "spawn", "args": {"argv": ["foot"]}}),
            Command::Spawn {
                argv: vec!["foot".into()],
            },
        ),
        (
            json!({"id": 1, "cmd": "window.cycle", "args": {"direction": "previous"}}),
            Command::WindowCycle {
                direction: Direction::Previous,
                output: None,
            },
        ),
        (
            json!({"id": 1, "cmd": "window.close", "args": {"window": 3}}),
            Command::WindowClose { window: Some(3) },
        ),
        (
            json!({"id": 1, "cmd": "window.fullscreen_toggle"}),
            Command::WindowFullscreenToggle { window: None },
        ),
        (
            json!({"id": 1, "cmd": "output.focus_next"}),
            Command::OutputFocusNext,
        ),
        (
            json!({"id": 1, "cmd": "window.move_to_output"}),
            Command::WindowMoveToOutput {
                window: None,
                output: None,
            },
        ),
        (json!({"id": 1, "cmd": "quit"}), Command::Quit),
        (
            json!({"id": 1, "cmd": "test.input", "args": {"events": [
                {"type": "key", "key": "Return", "state": "pressed"},
                {"type": "key", "key": 36, "state": "released"},
                {"type": "pointer_motion_absolute", "output": "HEADLESS-1", "x": 10.0, "y": 20.0},
                {"type": "pointer_button", "button": "left", "state": "pressed"},
                {"type": "pointer_button", "button": 272, "state": "released"},
                {"type": "pointer_axis", "vertical": 1.0, "horizontal": 0.0, "source": "wheel"},
                {"type": "touch_down", "slot": 2, "output": "HEADLESS-1", "x": 1.0, "y": 2.0},
                {"type": "touch_motion", "slot": 2, "output": "HEADLESS-1", "x": 3.0, "y": 4.0},
                {"type": "touch_up", "slot": 2}
            ]}}),
            Command::TestInput {
                events: vec![
                    InputEvent::Key {
                        key: KeySpec::Name("Return".into()),
                        state: PressState::Pressed,
                    },
                    InputEvent::Key {
                        key: KeySpec::Code(36),
                        state: PressState::Released,
                    },
                    InputEvent::PointerMotionAbsolute {
                        output: "HEADLESS-1".into(),
                        x: 10.0,
                        y: 20.0,
                    },
                    InputEvent::PointerButton {
                        button: ButtonSpec::Named(ButtonName::Left),
                        state: PressState::Pressed,
                    },
                    InputEvent::PointerButton {
                        button: ButtonSpec::Code(272),
                        state: PressState::Released,
                    },
                    InputEvent::PointerAxis {
                        vertical: 1.0,
                        horizontal: 0.0,
                        source: AxisSource::Wheel,
                    },
                    InputEvent::TouchDown {
                        slot: 2,
                        output: "HEADLESS-1".into(),
                        x: 1.0,
                        y: 2.0,
                    },
                    InputEvent::TouchMotion {
                        slot: 2,
                        output: "HEADLESS-1".into(),
                        x: 3.0,
                        y: 4.0,
                    },
                    InputEvent::TouchUp { slot: 2 },
                ],
            },
        ),
        (
            json!({"id": 1, "cmd": "test.capture", "args": {"output": "HEADLESS-1"}}),
            Command::TestCapture {
                output: "HEADLESS-1".into(),
            },
        ),
        (
            json!({"id": 1, "cmd": "test.output_add", "args": {"name": "H-2", "width": 640, "height": 480}}),
            Command::TestOutputAdd {
                name: "H-2".into(),
                width: 640,
                height: 480,
                scale: None,
                refresh_mhz: None,
            },
        ),
        (
            json!({"id": 1, "cmd": "test.output_remove", "args": {"output": "H-2"}}),
            Command::TestOutputRemove {
                output: "H-2".into(),
            },
        ),
        (json!({"id": 1, "cmd": "test.stats"}), Command::TestStats),
    ];
    for (wire, command) in cases {
        let decoded = decode_json(&wire).unwrap_or_else(|e| panic!("{wire}: {e:?}"));
        assert_eq!(decoded.command, command, "{wire}");
    }
}

#[test]
fn id_is_echoed_for_numbers_and_strings() {
    for id in [
        json!(1),
        json!(-5),
        json!(1.5),
        json!(u64::MAX),
        json!("abc"),
        json!(""),
    ] {
        let request = decode_json(&json!({"id": id, "cmd": "version"})).expect("decodes");
        let reply = Reply {
            id: Some(request.id.clone()),
            outcome: Ok(Value::Null),
        };
        let encoded = parse_line(&encode_reply(&reply));
        assert_eq!(encoded["id"], id, "id must be echoed unchanged");
    }
}

#[test]
fn missing_id_is_bad_request_with_null_id() {
    let err = decode_json(&json!({"cmd": "version"})).expect_err("must be rejected");
    assert_eq!(err.id, None);
    assert_eq!(err.code, ErrorCode::BadRequest);

    let reply = parse_line(&encode_reply(&err.into_reply()));
    assert!(
        reply.as_object().expect("object").contains_key("id"),
        "`id` must be present as null"
    );
    assert_eq!(reply["id"], Value::Null);
    assert_eq!(reply["error"]["code"], "bad_request");
    assert!(reply["error"]["message"].is_string());
}

#[test]
fn malformed_requests_are_bad_request_with_null_id() {
    let lines: [&[u8]; 7] = [
        b"",
        b"not json",
        b"[1, 2]",
        b"\"version\"",
        b"{\"id\": true, \"cmd\": \"version\"}",
        b"{\"id\": {}, \"cmd\": \"version\"}",
        b"{\"id\": 1, \"cmd\": \"version\"",
    ];
    for line in lines {
        let err = decode_request(line).expect_err("must be rejected");
        let shown = String::from_utf8_lossy(line);
        assert_eq!(err.code, ErrorCode::BadRequest, "{shown}");
        assert_eq!(err.id, None, "{shown}");
    }
}

#[test]
fn missing_or_non_string_cmd_is_bad_request_with_echoed_id() {
    for wire in [json!({"id": 4}), json!({"id": 4, "cmd": 9})] {
        let err = decode_json(&wire).expect_err("must be rejected");
        assert_eq!(err.code, ErrorCode::BadRequest, "{wire}");
        assert_eq!(err.id, Some(RequestId::from(4)), "{wire}");
    }
}

#[test]
fn unknown_command_is_unknown_cmd_with_echoed_id() {
    let err = decode_json(&json!({"id": 2, "cmd": "nope"})).expect_err("must be rejected");
    assert_eq!(err.code, ErrorCode::UnknownCmd);
    assert_eq!(err.id, Some(RequestId::from(2)));
    let reply = parse_line(&encode_reply(&err.into_reply()));
    assert_eq!(reply["id"], 2);
    assert_eq!(reply["error"]["code"], "unknown_cmd");
    assert!(
        reply["error"]["message"]
            .as_str()
            .expect("message")
            .contains("nope")
    );
}

#[test]
fn bad_arguments_are_bad_args_with_echoed_id() {
    let cases = [
        json!({"id": "a", "cmd": "spawn", "args": {"argv": "foot"}}),
        json!({"id": "a", "cmd": "spawn"}),
        json!({"id": "a", "cmd": "window.cycle", "args": {"direction": "sideways"}}),
        json!({"id": "a", "cmd": "window.close", "args": {"window": "seven"}}),
        json!({"id": "a", "cmd": "subscribe", "args": {"events": ["no_such_event"]}}),
        json!({"id": "a", "cmd": "test.input", "args": {"events": [{"type": "key"}]}}),
        json!({"id": "a", "cmd": "test.capture"}),
        json!({"id": "a", "cmd": "test.capture", "args": "HEADLESS-1"}),
        json!({"id": "a", "cmd": "spawn", "args": ["foot"]}),
        // Arguments outside `args` are not arguments.
        json!({"id": "a", "cmd": "spawn", "argv": ["foot"]}),
    ];
    for wire in cases {
        let err = decode_json(&wire).expect_err("must be rejected");
        assert_eq!(err.code, ErrorCode::BadArgs, "{wire}");
        assert_eq!(err.id, Some(RequestId::from("a")), "{wire}");
    }
}

#[test]
fn unknown_fields_are_ignored() {
    let request = decode_json(&json!({
        "id": 1,
        "cmd": "get_windows",
        "args": {"output": "HEADLESS-1", "future_arg": 5},
        "future_field": {"nested": [1, 2, 3]},
    }))
    .expect("unknown fields are ignored");
    assert_eq!(
        request.command,
        Command::GetWindows {
            output: Some("HEADLESS-1".into())
        }
    );

    let request = decode_json(&json!({
        "id": 1,
        "cmd": "test.input",
        "args": {"events": [{"type": "touch_up", "slot": 1, "output": "HEADLESS-1", "x": 0.0, "y": 0.0}]},
    }))
    .expect("unknown event fields are ignored");
    assert_eq!(
        request.command,
        Command::TestInput {
            events: vec![InputEvent::TouchUp { slot: 1 }]
        }
    );
}

#[test]
fn args_may_be_omitted_or_empty_when_all_are_optional() {
    for wire in [
        json!({"id": 1, "cmd": "get_windows"}),
        json!({"id": 1, "cmd": "get_windows", "args": {}}),
        json!({"id": 1, "cmd": "get_windows", "args": null}),
    ] {
        let request = decode_json(&wire).unwrap_or_else(|e| panic!("{wire}: {e:?}"));
        assert_eq!(
            request.command,
            Command::GetWindows { output: None },
            "{wire}"
        );
    }
    // Commands without arguments ignore an `args` object.
    let request =
        decode_json(&json!({"id": 1, "cmd": "version", "args": {"x": 1}})).expect("decodes");
    assert_eq!(request.command, Command::Version);
}

#[test]
fn encoded_arguments_are_under_args() {
    let value = parse_line(&encode_request(&Request {
        id: RequestId::from(3),
        command: Command::Spawn {
            argv: vec!["foot".into()],
        },
    }));
    assert_eq!(
        value,
        json!({"id": 3, "cmd": "spawn", "args": {"argv": ["foot"]}})
    );
    let value = parse_line(&encode_request(&Request {
        id: RequestId::from(4),
        command: Command::Version,
    }));
    assert_eq!(value["cmd"], "version");
    assert!(
        value.get("args").is_none(),
        "no `args` for commands without arguments"
    );
}

// --- Replies and events -----------------------------------------------------------------

#[test]
fn replies_round_trip() {
    let replies = [
        Reply {
            id: Some(RequestId::from(1)),
            outcome: Ok(json!({"innate": "0.1.0", "protocol": 1})),
        },
        Reply {
            id: Some(RequestId::from("x")),
            outcome: Ok(Value::Null),
        },
        Reply {
            id: Some(RequestId::from(2)),
            outcome: Err(ErrorBody {
                code: ErrorCode::ConfigInvalid,
                message: "invalid configuration".into(),
                details: Some(vec![sample_diagnostic()]),
            }),
        },
        Reply {
            id: None,
            outcome: Err(ErrorBody {
                code: ErrorCode::RequestTooLarge,
                message: "request too large".into(),
                details: None,
            }),
        },
    ];
    for reply in replies {
        let bytes = encode_reply(&reply);
        let value = parse_line(&bytes);
        assert!(value.get("event").is_none());
        match &reply.outcome {
            Ok(result) => {
                assert_eq!(&value["result"], result);
                assert!(value.get("error").is_none());
            }
            Err(_) => assert!(value.get("result").is_none()),
        }
        let decoded = decode_server_message(&bytes).expect("decodes");
        assert_eq!(decoded, ServerMessage::Reply(reply));
    }
}

#[test]
fn config_invalid_reply_carries_details() {
    let reply = Reply {
        id: Some(RequestId::from(1)),
        outcome: Err(ErrorBody {
            code: ErrorCode::ConfigInvalid,
            message: "invalid configuration".into(),
            details: Some(vec![sample_diagnostic()]),
        }),
    };
    let value = parse_line(&encode_reply(&reply));
    assert_eq!(
        value["error"]["details"],
        json!([{
            "file": "/home/u/.config/innate/config.kdl",
            "line": 12,
            "column": 5,
            "message": "unknown action 'window-closee'"
        }])
    );
}

#[test]
fn error_codes_use_contract_names() {
    let codes = [
        (ErrorCode::BadRequest, "bad_request"),
        (ErrorCode::UnknownCmd, "unknown_cmd"),
        (ErrorCode::BadArgs, "bad_args"),
        (ErrorCode::NotFound, "not_found"),
        (ErrorCode::Locked, "locked"),
        (ErrorCode::ConfigInvalid, "config_invalid"),
        (ErrorCode::SpawnFailed, "spawn_failed"),
        (ErrorCode::RequestTooLarge, "request_too_large"),
    ];
    for (code, name) in codes {
        let reply = Reply {
            id: Some(RequestId::from(1)),
            outcome: Err(ErrorBody {
                code,
                message: String::new(),
                details: None,
            }),
        };
        assert_eq!(parse_line(&encode_reply(&reply))["error"]["code"], name);
    }
}

#[test]
fn every_event_round_trips_without_id() {
    for event in all_events() {
        let bytes = encode_event(&event);
        let value = parse_line(&bytes);
        // `window_closed` has a window `id` field (contracts/ipc.md); no event has a request id.
        if !matches!(event, Event::WindowClosed { .. }) {
            assert!(value.get("id").is_none(), "events carry no id: {value}");
        }
        assert!(value["event"].is_string());
        let decoded = decode_server_message(&bytes).expect("decodes");
        assert_eq!(decoded, ServerMessage::Event(event));
    }
}

#[test]
fn events_use_contract_wire_format() {
    let value = parse_line(&encode_event(&Event::OutputAdded {
        output: sample_output(),
    }));
    assert_eq!(
        value,
        json!({
            "event": "output_added",
            "output": {
                "name": "HEADLESS-1", "make": "Innate", "model": "Headless", "serial": null,
                "enabled": true, "focused": true,
                "mode": {"width": 800, "height": 600, "refresh_mhz": 60000},
                "position": [0, 0], "scale": 1.0, "transform": "normal",
                "logical_size": [800, 600]
            }
        })
    );

    let value = parse_line(&encode_event(&Event::WindowOpened {
        window: sample_window(),
    }));
    assert_eq!(
        value,
        json!({
            "event": "window_opened",
            "window": {
                "id": 7, "app_id": "foot", "title": "~", "output": "HEADLESS-1",
                "visible": true, "focused": true, "fullscreen": false, "parent": null
            }
        })
    );

    let value = parse_line(&encode_event(&Event::FocusChanged {
        window: None,
        output: Some("HEADLESS-1".into()),
    }));
    assert_eq!(
        value,
        json!({"event": "focus_changed", "window": null, "output": "HEADLESS-1"})
    );

    let value = parse_line(&encode_event(&Event::WindowClosed { id: 7 }));
    assert_eq!(value, json!({"event": "window_closed", "id": 7}));

    let value = parse_line(&encode_event(&Event::OutputRemoved {
        name: "DP-1".into(),
    }));
    assert_eq!(value, json!({"event": "output_removed", "name": "DP-1"}));

    let value = parse_line(&encode_event(&Event::LockChanged { locked: false }));
    assert_eq!(value, json!({"event": "lock_changed", "locked": false}));

    // Optional `config_reloaded` fields are omitted when absent.
    let value = parse_line(&encode_event(&Event::ConfigReloaded {
        ok: true,
        changed: Some(vec!["keyboard".into()]),
        details: None,
    }));
    assert_eq!(
        value,
        json!({"event": "config_reloaded", "ok": true, "changed": ["keyboard"]})
    );
}

#[test]
fn event_kinds_match_events_and_wire_names() {
    let expected = [
        (EventKind::OutputAdded, "output_added"),
        (EventKind::OutputRemoved, "output_removed"),
        (EventKind::OutputChanged, "output_changed"),
        (EventKind::WindowOpened, "window_opened"),
        (EventKind::WindowClosed, "window_closed"),
        (EventKind::WindowChanged, "window_changed"),
        (EventKind::FocusChanged, "focus_changed"),
        (EventKind::ConfigReloaded, "config_reloaded"),
        (EventKind::LockChanged, "lock_changed"),
    ];
    for (kind, name) in expected {
        assert_eq!(serde_json::to_value(kind).expect("serializes"), json!(name));
    }
    for event in all_events() {
        let value = parse_line(&encode_event(&event));
        assert_eq!(
            serde_json::to_value(event.kind()).expect("serializes"),
            value["event"]
        );
    }
}

#[test]
fn transforms_use_contract_names() {
    let names = [
        (Transform::Normal, "normal"),
        (Transform::Rotate90, "90"),
        (Transform::Rotate180, "180"),
        (Transform::Rotate270, "270"),
        (Transform::Flipped, "flipped"),
        (Transform::Flipped90, "flipped-90"),
        (Transform::Flipped180, "flipped-180"),
        (Transform::Flipped270, "flipped-270"),
    ];
    for (transform, name) in names {
        assert_eq!(
            serde_json::to_value(transform).expect("serializes"),
            json!(name)
        );
    }
}

#[test]
fn garbage_server_messages_are_errors() {
    let lines: [&[u8]; 5] = [
        b"garbage",
        b"{}",
        b"[]",
        b"{\"event\": \"no_such_event\"}",
        b"{\"id\": 1}",
    ];
    for line in lines {
        assert!(
            decode_server_message(line).is_err(),
            "{}",
            String::from_utf8_lossy(line)
        );
    }
}

// --- Robustness -------------------------------------------------------------------------

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let _ = decode_request(&bytes);
        let _ = decode_server_message(&bytes);
    }

    #[test]
    fn arbitrary_request_objects_never_panic(
        id in prop_oneof![
            Just(Value::Null),
            any::<i64>().prop_map(|n| json!(n)),
            ".*".prop_map(|s| json!(s)),
        ],
        cmd in prop_oneof![
            Just("version".to_owned()),
            Just("spawn".to_owned()),
            Just("subscribe".to_owned()),
            Just("test.input".to_owned()),
            ".*",
        ],
        key in "[a-z_]{1,12}",
        val in prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(|b| json!(b)),
            any::<f64>().prop_map(|f| json!(f)),
            ".*".prop_map(|s| json!(s)),
            Just(json!([{"type": "key"}])),
            Just(json!([null, 1, "x"])),
        ],
    ) {
        let mut object = serde_json::Map::new();
        object.insert("id".into(), id);
        object.insert("cmd".into(), json!(cmd));
        let mut args = serde_json::Map::new();
        args.insert(key, val);
        object.insert("args".into(), Value::Object(args));
        let _ = decode_json(&Value::Object(object));
    }
}
