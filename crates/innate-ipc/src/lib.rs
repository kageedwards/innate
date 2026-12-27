//! Innate IPC message types, codec and bounded framing (Smithay-free).

#![forbid(unsafe_code)]

mod client;
mod codec;
mod types;

pub use client::{ClientError, IpcClient, Subscription};
pub use codec::{
    DecodeError, FramingError, LineCodec, MAX_OUT_QUEUE, MAX_REQUEST_LINE, decode_request,
    decode_server_message, encode_event, encode_reply, encode_request,
};
pub use types::*;
