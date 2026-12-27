//! JSON-lines encoding and bounded framing (contracts/ipc.md "Transport").

use std::fmt;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::types::{
    Command, ErrorCode, Event, Reply, Request, RequestError, RequestId, ServerMessage,
};

/// The longest request line accepted, without its newline.
pub const MAX_REQUEST_LINE: usize = 64 * 1024;
/// The most unread output a peer may have before it is disconnected.
pub const MAX_OUT_QUEUE: usize = 1024 * 1024;

/// Decodes one request line (without or with its trailing newline).
pub fn decode_request(line: &[u8]) -> Result<Request, RequestError> {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let bad_request = |id: Option<RequestId>, message: &str| RequestError {
        id,
        code: ErrorCode::BadRequest,
        message: message.to_owned(),
    };

    let Ok(Value::Object(mut object)) = serde_json::from_slice::<Value>(line) else {
        return Err(bad_request(None, "a request must be one JSON object"));
    };
    let id = match object.remove("id") {
        Some(Value::Number(n)) => RequestId::Number(n),
        Some(Value::String(s)) => RequestId::String(s),
        _ => return Err(bad_request(None, "`id` must be a number or a string")),
    };
    let Some(Value::String(cmd)) = object.remove("cmd") else {
        return Err(bad_request(Some(id), "`cmd` must be a string"));
    };
    if !Command::NAMES.contains(&cmd.as_str()) {
        return Err(RequestError {
            id: Some(id),
            message: format!("unknown command '{cmd}'"),
            code: ErrorCode::UnknownCmd,
        });
    }
    let args = match object.remove("args") {
        None | Some(Value::Null) => None,
        Some(args @ Value::Object(_)) => Some(args),
        Some(_) => {
            return Err(RequestError {
                id: Some(id),
                code: ErrorCode::BadArgs,
                message: "`args` must be an object".to_owned(),
            });
        }
    };

    // Commands without arguments ignore `args`; commands whose arguments are all optional
    // accept a missing `args`.
    let with_args = |args: Value| {
        let mut wire = Map::new();
        wire.insert("cmd".into(), Value::String(cmd.clone()));
        wire.insert("args".into(), args);
        Command::deserialize(Value::Object(wire))
    };
    let without_args = || {
        let mut wire = Map::new();
        wire.insert("cmd".into(), Value::String(cmd.clone()));
        Command::deserialize(Value::Object(wire))
    };
    let result = match args {
        Some(args) => with_args(args).or_else(|e| without_args().map_err(|_| e)),
        None => without_args().or_else(|_| with_args(Value::Object(Map::new()))),
    };
    match result {
        Ok(command) => Ok(Request { id, command }),
        Err(e) => Err(RequestError {
            id: Some(id),
            code: ErrorCode::BadArgs,
            message: format!("bad arguments for '{cmd}': {e}"),
        }),
    }
}

/// Encodes a request as one line, with `args` only for commands that have arguments.
pub fn encode_request(request: &Request) -> Vec<u8> {
    let mut object = match serde_json::to_value(&request.command) {
        Ok(Value::Object(object)) => object,
        _ => Map::new(),
    };
    if object
        .get("args")
        .is_some_and(|a| a.as_object().is_some_and(Map::is_empty))
    {
        object.remove("args");
    }
    object.insert("id".into(), id_value(Some(&request.id)));
    line(&Value::Object(object))
}

/// Encodes a reply as one line: `{"id", "result"}` or `{"id", "error"}`.
pub fn encode_reply(reply: &Reply) -> Vec<u8> {
    let mut object = Map::new();
    object.insert("id".into(), id_value(reply.id.as_ref()));
    match &reply.outcome {
        Ok(result) => object.insert("result".into(), result.clone()),
        Err(body) => object.insert(
            "error".into(),
            serde_json::to_value(body).unwrap_or(Value::Null),
        ),
    };
    line(&Value::Object(object))
}

/// Encodes an event as one line: `{"event": "<kind>", ...fields}`.
pub fn encode_event(event: &Event) -> Vec<u8> {
    line(&serde_json::to_value(event).unwrap_or(Value::Null))
}

/// Decodes one line sent by the server: a reply or an event.
pub fn decode_server_message(line: &[u8]) -> Result<ServerMessage, DecodeError> {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let value: Value =
        serde_json::from_slice(line).map_err(|e| DecodeError(format!("not JSON: {e}")))?;
    let Value::Object(mut object) = value else {
        return Err(DecodeError("a message must be a JSON object".into()));
    };
    if object.contains_key("event") {
        return Event::deserialize(Value::Object(object))
            .map(ServerMessage::Event)
            .map_err(|e| DecodeError(format!("bad event: {e}")));
    }
    let id = match object.remove("id") {
        Some(Value::Null) => None,
        Some(value) => {
            Some(RequestId::deserialize(value).map_err(|e| DecodeError(format!("bad id: {e}")))?)
        }
        None => return Err(DecodeError("a reply needs an `id`".into())),
    };
    let outcome = if let Some(result) = object.remove("result") {
        Ok(result)
    } else if let Some(error) = object.remove("error") {
        Err(crate::types::ErrorBody::deserialize(error)
            .map_err(|e| DecodeError(format!("bad error: {e}")))?)
    } else {
        return Err(DecodeError("a reply needs `result` or `error`".into()));
    };
    Ok(ServerMessage::Reply(Reply { id, outcome }))
}

fn id_value(id: Option<&RequestId>) -> Value {
    match id {
        Some(RequestId::Number(n)) => Value::Number(n.clone()),
        Some(RequestId::String(s)) => Value::String(s.clone()),
        None => Value::Null,
    }
}

fn line(value: &Value) -> Vec<u8> {
    // serde_json never emits raw newlines: they are escaped inside strings.
    let mut bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    bytes.push(b'\n');
    bytes
}

/// A server message that could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError(pub String);

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DecodeError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramingError {
    /// A request line is longer than [`MAX_REQUEST_LINE`].
    RequestTooLarge,
    /// Queuing would leave more than [`MAX_OUT_QUEUE`] bytes unread.
    OutQueueOverflow,
}

impl fmt::Display for FramingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RequestTooLarge => write!(f, "request line over {MAX_REQUEST_LINE} bytes"),
            Self::OutQueueOverflow => write!(f, "more than {MAX_OUT_QUEUE} bytes unread"),
        }
    }
}

impl std::error::Error for FramingError {}

/// Per-connection framing state: the input line buffer and the output queue.
#[derive(Debug, Default)]
pub struct LineCodec {
    in_buf: Vec<u8>,
    /// Bytes of `in_buf` already known to contain no newline.
    scanned: usize,
    out_buf: Vec<u8>,
    out_pos: usize,
}

impl LineCodec {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends received bytes.
    pub fn feed(&mut self, data: &[u8]) {
        self.in_buf.extend_from_slice(data);
    }

    /// Returns the next complete line without its newline, `None` if no line is complete, or
    /// `RequestTooLarge` once the current line exceeds [`MAX_REQUEST_LINE`].
    pub fn next_line(&mut self) -> Result<Option<Vec<u8>>, FramingError> {
        match self.in_buf[self.scanned..].iter().position(|b| *b == b'\n') {
            Some(offset) => {
                let end = self.scanned + offset;
                self.scanned = 0;
                if end > MAX_REQUEST_LINE {
                    return Err(FramingError::RequestTooLarge);
                }
                let mut line: Vec<u8> = self.in_buf.drain(..=end).collect();
                line.pop();
                Ok(Some(line))
            }
            None => {
                self.scanned = self.in_buf.len();
                if self.in_buf.len() > MAX_REQUEST_LINE {
                    Err(FramingError::RequestTooLarge)
                } else {
                    Ok(None)
                }
            }
        }
    }

    /// Queues bytes for sending, refusing them if the unread total would exceed
    /// [`MAX_OUT_QUEUE`].
    pub fn queue(&mut self, data: &[u8]) -> Result<(), FramingError> {
        if self.queued_len() + data.len() > MAX_OUT_QUEUE {
            return Err(FramingError::OutQueueOverflow);
        }
        if self.out_pos > 0 && self.out_pos >= self.out_buf.len() / 2 {
            self.out_buf.drain(..self.out_pos);
            self.out_pos = 0;
        }
        self.out_buf.extend_from_slice(data);
        Ok(())
    }

    /// Bytes queued but not yet sent.
    pub fn pending_output(&self) -> &[u8] {
        &self.out_buf[self.out_pos..]
    }

    /// Marks the first `n` pending bytes as sent.
    pub fn consume_output(&mut self, n: usize) {
        self.out_pos = (self.out_pos + n).min(self.out_buf.len());
        if self.out_pos == self.out_buf.len() {
            self.out_buf.clear();
            self.out_pos = 0;
        }
    }

    pub fn queued_len(&self) -> usize {
        self.out_buf.len() - self.out_pos
    }
}
