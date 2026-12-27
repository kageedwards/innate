//! A blocking IPC client for `innatectl` and the test kit.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::codec::{DecodeError, decode_server_message, encode_request};
use crate::types::{Command, ErrorBody, Event, EventKind, Request, RequestId, ServerMessage};

#[derive(Debug)]
pub enum ClientError {
    Io(io::Error),
    /// The server sent something that is not a valid message.
    Protocol(DecodeError),
    /// The server answered with an error.
    Remote(ErrorBody),
    /// The server closed the connection.
    Disconnected,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Protocol(e) => write!(f, "protocol error: {e}"),
            Self::Remote(body) => write!(f, "{:?}: {}", body.code, body.message),
            Self::Disconnected => f.write_str("the compositor closed the connection"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub struct IpcClient {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    next_id: u64,
    /// Events received while waiting for a reply.
    events: VecDeque<Event>,
}

impl IpcClient {
    pub fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_stream(UnixStream::connect(path)?)
    }

    /// Wraps an already connected stream.
    pub fn from_stream(writer: UnixStream) -> io::Result<Self> {
        let reader = BufReader::new(writer.try_clone()?);
        Ok(Self {
            reader,
            writer,
            next_id: 1,
            events: VecDeque::new(),
        })
    }

    /// Limits how long reads block; `None` blocks indefinitely.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.writer.set_read_timeout(timeout)
    }

    /// Sends `command` and waits for its reply. Events received meanwhile are kept for
    /// [`next_event`](Self::next_event).
    pub fn request(&mut self, command: Command) -> Result<Value, ClientError> {
        let id = RequestId::from(self.next_id);
        self.next_id += 1;
        self.writer.write_all(&encode_request(&Request {
            id: id.clone(),
            command,
        }))?;
        loop {
            match self.read_line()? {
                ServerMessage::Reply(reply) if reply.id.as_ref() == Some(&id) => {
                    return reply.outcome.map_err(ClientError::Remote);
                }
                ServerMessage::Reply(_) => {}
                ServerMessage::Event(event) => self.events.push_back(event),
            }
        }
    }

    /// Subscribes to `kinds` and turns the connection into an event iterator.
    pub fn subscribe(mut self, kinds: Vec<EventKind>) -> Result<Subscription, ClientError> {
        self.request(Command::Subscribe { events: kinds })?;
        Ok(Subscription { client: self })
    }

    /// Returns the next event, waiting for one if none is buffered.
    pub fn next_event(&mut self) -> Result<Event, ClientError> {
        if let Some(event) = self.events.pop_front() {
            return Ok(event);
        }
        loop {
            if let ServerMessage::Event(event) = self.read_line()? {
                return Ok(event);
            }
        }
    }

    /// Sends one raw line; a newline is appended if missing.
    pub fn send_raw(&mut self, line: &[u8]) -> io::Result<()> {
        self.writer.write_all(line)?;
        if !line.ends_with(b"\n") {
            self.writer.write_all(b"\n")?;
        }
        Ok(())
    }

    /// Returns the next message: buffered events first, then whatever arrives.
    pub fn read_message(&mut self) -> Result<ServerMessage, ClientError> {
        match self.events.pop_front() {
            Some(event) => Ok(ServerMessage::Event(event)),
            None => self.read_line(),
        }
    }

    fn read_line(&mut self) -> Result<ServerMessage, ClientError> {
        let mut line = Vec::new();
        if self.reader.read_until(b'\n', &mut line)? == 0 || !line.ends_with(b"\n") {
            return Err(ClientError::Disconnected);
        }
        decode_server_message(&line).map_err(ClientError::Protocol)
    }
}

/// Events of a subscribed connection.
pub struct Subscription {
    client: IpcClient,
}

impl Iterator for Subscription {
    type Item = Result<Event, ClientError>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.client.next_event() {
            Err(ClientError::Disconnected) => None,
            other => Some(other),
        }
    }
}
