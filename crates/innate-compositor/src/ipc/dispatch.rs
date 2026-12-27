//! The IPC command table (contracts/ipc.md "Commands").

use innate_ipc::{Command, ErrorBody, ErrorCode, PROTOCOL_VERSION};
use serde_json::{Value, json};

use crate::ipc::events::ClientId;
use crate::state::State;

pub fn dispatch(state: &mut State, client: ClientId, command: Command) -> Result<Value, ErrorBody> {
    match command {
        Command::Version => Ok(json!({
            "innate": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL_VERSION,
        })),
        Command::GetOutputs => Ok(json!(state.backend.outputs())),
        // Windows arrive with user story 1.
        Command::GetWindows { .. } => Ok(json!([])),
        Command::Subscribe { events } => {
            let mut subscribed = Vec::with_capacity(events.len());
            for kind in events {
                if !subscribed.contains(&kind) {
                    subscribed.push(kind);
                }
            }
            state
                .ipc
                .subscribers
                .subscribe(client, subscribed.iter().copied());
            Ok(json!({ "subscribed": subscribed }))
        }
        #[cfg(feature = "testing")]
        Command::TestInput { events } => {
            crate::backend::test_input::handle(state, &events).map(|()| Value::Null)
        }
        #[cfg(feature = "testing")]
        Command::TestCapture { output } => crate::ipc::test_cmds::capture(state, &output),
        #[cfg(feature = "testing")]
        Command::TestStats => Ok(crate::ipc::test_cmds::stats(state)),
        other => Err(unknown(&other)),
    }
}

fn unknown(command: &Command) -> ErrorBody {
    let name = serde_json::to_value(command)
        .ok()
        .and_then(|v| v.get("cmd").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default();
    ErrorBody {
        code: ErrorCode::UnknownCmd,
        message: format!("unknown command '{name}'"),
        details: None,
    }
}
