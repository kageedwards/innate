//! The IPC server: a non-blocking listener and per-connection sources (research R9b).

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};

use calloop::generic::Generic;
use calloop::{Interest, LoopHandle, Mode, PostAction, RegistrationToken};
use innate_ipc::{ErrorBody, ErrorCode, Event, FramingError, Reply, decode_request, encode_reply};
use tracing::{debug, warn};

use crate::ipc::dispatch;
use crate::ipc::events::{ClientId, Subscribers};
use crate::runtime::IpcSocket;
use crate::state::{LoopData, State};

/// Bytes read from one connection per dispatch, so one peer cannot starve the loop.
const READ_BUDGET: usize = 256 * 1024;

pub struct IpcServer {
    pub socket: IpcSocket,
    pub subscribers: Subscribers,
    connections: HashMap<ClientId, Connection>,
}

struct Connection {
    stream: UnixStream,
    read_token: RegistrationToken,
    write_token: RegistrationToken,
    closing: bool,
}

impl IpcServer {
    pub fn new(
        socket: IpcSocket,
        listener: UnixListener,
        handle: &LoopHandle<'static, LoopData>,
    ) -> io::Result<Self> {
        handle
            .insert_source(
                Generic::new(listener, Interest::READ, Mode::Level),
                |_, listener, data: &mut LoopData| {
                    loop {
                        match listener.accept() {
                            Ok((stream, _)) => accept(&mut data.state, stream),
                            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                            Err(e) => {
                                warn!(error = %e, "IPC accept failed");
                                break;
                            }
                        }
                    }
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self {
            socket,
            subscribers: Subscribers::new(),
            connections: HashMap::new(),
        })
    }

    /// Sends `event` to its subscribers.
    #[allow(dead_code, reason = "no events are emitted until user story 1")]
    pub fn emit(state: &mut State, event: &Event) {
        for dropped in state.ipc.subscribers.emit(event) {
            debug!(?dropped, "IPC subscriber too slow, disconnecting");
            close(state, dropped);
        }
        let ids: Vec<ClientId> = state.ipc.connections.keys().copied().collect();
        for id in ids {
            flush(state, id);
        }
    }
}

fn accept(state: &mut State, stream: UnixStream) {
    let setup = || -> io::Result<(UnixStream, UnixStream, UnixStream)> {
        stream.set_nonblocking(true)?;
        Ok((
            stream.try_clone()?,
            stream.try_clone()?,
            stream.try_clone()?,
        ))
    };
    let (io_stream, read_fd, write_fd) = match setup() {
        Ok(streams) => streams,
        Err(e) => {
            warn!(error = %e, "cannot set up IPC connection");
            return;
        }
    };
    let id = state.ipc.subscribers.add();
    let read = state.loop_handle.insert_source(
        Generic::new(read_fd, Interest::READ, Mode::Level),
        move |_, _, data: &mut LoopData| Ok(readable(&mut data.state, id)),
    );
    let write = state.loop_handle.insert_source(
        Generic::new(write_fd, Interest::WRITE, Mode::Level),
        move |_, _, data: &mut LoopData| {
            flush(&mut data.state, id);
            let idle = data
                .state
                .ipc
                .subscribers
                .pending_output(id)
                .is_none_or(<[u8]>::is_empty);
            Ok(if idle {
                PostAction::Disable
            } else {
                PostAction::Continue
            })
        },
    );
    match (read, write) {
        (Ok(read_token), Ok(write_token)) => {
            if let Err(e) = state.loop_handle.disable(&write_token) {
                warn!(error = %e, "cannot disable IPC write source");
            }
            state.ipc.connections.insert(
                id,
                Connection {
                    stream: io_stream,
                    read_token,
                    write_token,
                    closing: false,
                },
            );
            debug!(?id, "IPC client connected");
        }
        (read, write) => {
            warn!("cannot register IPC connection sources");
            for token in [read.ok(), write.ok()].into_iter().flatten() {
                state.loop_handle.remove(token);
            }
            state.ipc.subscribers.remove(id);
        }
    }
}

fn readable(state: &mut State, id: ClientId) -> PostAction {
    let Some(connection) = state.ipc.connections.get_mut(&id) else {
        return PostAction::Remove;
    };
    if connection.closing {
        return PostAction::Disable;
    }
    let mut buf = [0u8; 16 * 1024];
    let mut total = 0;
    let mut eof = false;
    while total < READ_BUDGET {
        match connection.stream.read(&mut buf) {
            Ok(0) => {
                eof = true;
                break;
            }
            Ok(n) => {
                total += n;
                if let Some(codec) = state.ipc.subscribers.codec_mut(id) {
                    codec.feed(&buf[..n]);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                debug!(?id, error = %e, "IPC read failed");
                eof = true;
                break;
            }
        }
    }

    let mut too_large = false;
    let mut lines = Vec::new();
    if let Some(codec) = state.ipc.subscribers.codec_mut(id) {
        loop {
            match codec.next_line() {
                Ok(Some(line)) => lines.push(line),
                Ok(None) => break,
                Err(_) => {
                    too_large = true;
                    break;
                }
            }
        }
    }
    for line in lines {
        let reply = match decode_request(&line) {
            Ok(request) => Reply {
                outcome: dispatch::dispatch(state, id, request.command),
                id: Some(request.id),
            },
            Err(e) => e.into_reply(),
        };
        if queue(state, id, &encode_reply(&reply)).is_err() {
            return PostAction::Disable;
        }
    }
    if too_large {
        let reply = Reply {
            id: None,
            outcome: Err(ErrorBody {
                code: ErrorCode::RequestTooLarge,
                message: "request line over 64 KiB".into(),
                details: None,
            }),
        };
        let _ = queue(state, id, &encode_reply(&reply));
        flush(state, id);
        close(state, id);
        return PostAction::Disable;
    }
    flush(state, id);
    if eof {
        close(state, id);
        return PostAction::Disable;
    }
    PostAction::Continue
}

/// Queues bytes for `id`, disconnecting it if its out queue overflows.
fn queue(state: &mut State, id: ClientId, bytes: &[u8]) -> Result<(), FramingError> {
    let result = state.ipc.subscribers.queue(id, bytes);
    if result.is_err() {
        debug!(?id, "IPC client too slow, disconnecting");
        close(state, id);
    }
    result
}

/// Writes as much pending output as the socket takes; arms the write source for the rest.
fn flush(state: &mut State, id: ClientId) {
    let Some(connection) = state.ipc.connections.get_mut(&id) else {
        return;
    };
    let mut failed = false;
    while let Some(pending) = state.ipc.subscribers.pending_output(id) {
        if pending.is_empty() {
            break;
        }
        match connection.stream.write(pending) {
            Ok(0) => {
                failed = true;
                break;
            }
            Ok(n) => state.ipc.subscribers.consume_output(id, n),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if let Err(e) = state.loop_handle.enable(&connection.write_token) {
                    warn!(error = %e, "cannot enable IPC write source");
                }
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                debug!(?id, error = %e, "IPC write failed");
                failed = true;
                break;
            }
        }
    }
    if failed {
        close(state, id);
    }
}

/// Drops the connection. Its sources are removed after the current dispatch, because a
/// source must not be removed from inside its own callback.
fn close(state: &mut State, id: ClientId) {
    state.ipc.subscribers.remove(id);
    let Some(connection) = state.ipc.connections.get_mut(&id) else {
        return;
    };
    if connection.closing {
        return;
    }
    connection.closing = true;
    debug!(?id, "IPC client disconnected");
    state.loop_handle.insert_idle(move |data: &mut LoopData| {
        if let Some(connection) = data.state.ipc.connections.remove(&id) {
            data.state.loop_handle.remove(connection.read_token);
            data.state.loop_handle.remove(connection.write_token);
        }
    });
}
