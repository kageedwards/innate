//! Framing tests for `LineCodec` (data-model.md "IPC client": `in_buf` and `out_queue`).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers panic on failure"
)]

use innate_ipc::{FramingError, LineCodec, MAX_OUT_QUEUE, MAX_REQUEST_LINE};
use proptest::prelude::*;

fn drain_lines(codec: &mut LineCodec) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    while let Some(line) = codec.next_line().expect("no framing error") {
        lines.push(line);
    }
    lines
}

#[test]
fn limits_match_the_contract() {
    assert_eq!(MAX_REQUEST_LINE, 64 * 1024);
    assert_eq!(MAX_OUT_QUEUE, 1024 * 1024);
}

// --- in_buf -----------------------------------------------------------------------------

#[test]
fn complete_line_is_returned_without_newline() {
    let mut codec = LineCodec::new();
    codec.feed(b"{\"id\":1,\"cmd\":\"version\"}\n");
    assert_eq!(
        drain_lines(&mut codec),
        vec![b"{\"id\":1,\"cmd\":\"version\"}".to_vec()]
    );
}

#[test]
fn incomplete_line_is_held_back() {
    let mut codec = LineCodec::new();
    codec.feed(b"{\"id\":1,");
    assert_eq!(codec.next_line().expect("no error"), None);
}

#[test]
fn partial_lines_across_reads_are_reassembled() {
    let mut codec = LineCodec::new();
    codec.feed(b"{\"id\":1,");
    assert_eq!(codec.next_line().expect("no error"), None);
    codec.feed(b"\"cmd\":\"ver");
    assert_eq!(codec.next_line().expect("no error"), None);
    codec.feed(b"sion\"}\n{\"id\":2");
    assert_eq!(
        drain_lines(&mut codec),
        vec![b"{\"id\":1,\"cmd\":\"version\"}".to_vec()]
    );
    codec.feed(b"}\n");
    assert_eq!(drain_lines(&mut codec), vec![b"{\"id\":2}".to_vec()]);
}

#[test]
fn several_lines_in_one_read_come_out_in_order() {
    let mut codec = LineCodec::new();
    codec.feed(b"a\nb\n\nc\n");
    assert_eq!(
        drain_lines(&mut codec),
        vec![b"a".to_vec(), b"b".to_vec(), b"".to_vec(), b"c".to_vec()]
    );
}

#[test]
fn line_of_exactly_the_limit_is_accepted() {
    let mut codec = LineCodec::new();
    let mut data = vec![b'x'; MAX_REQUEST_LINE];
    data.push(b'\n');
    codec.feed(&data);
    let line = codec.next_line().expect("no error").expect("a line");
    assert_eq!(line.len(), MAX_REQUEST_LINE);
}

#[test]
fn line_over_the_limit_is_request_too_large() {
    let mut codec = LineCodec::new();
    let mut data = vec![b'x'; MAX_REQUEST_LINE + 1];
    data.push(b'\n');
    codec.feed(&data);
    assert_eq!(codec.next_line(), Err(FramingError::RequestTooLarge));
}

#[test]
fn unterminated_line_over_the_limit_is_request_too_large() {
    // A peer that never sends a newline must not grow the buffer without bound.
    let mut codec = LineCodec::new();
    for _ in 0..(MAX_REQUEST_LINE / 1024) {
        codec.feed(&[b'x'; 1024]);
        assert_eq!(codec.next_line(), Ok(None));
    }
    codec.feed(b"x");
    assert_eq!(codec.next_line(), Err(FramingError::RequestTooLarge));
}

#[test]
fn lines_before_an_oversized_line_are_still_delivered() {
    let mut codec = LineCodec::new();
    codec.feed(b"ok\n");
    codec.feed(&vec![b'x'; MAX_REQUEST_LINE + 1]);
    assert_eq!(codec.next_line(), Ok(Some(b"ok".to_vec())));
    assert_eq!(codec.next_line(), Err(FramingError::RequestTooLarge));
}

// --- out_queue --------------------------------------------------------------------------

#[test]
fn queued_output_is_pending_until_consumed() {
    let mut codec = LineCodec::new();
    codec.queue(b"one\n").expect("fits");
    codec.queue(b"two\n").expect("fits");
    assert_eq!(codec.pending_output(), b"one\ntwo\n");
    assert_eq!(codec.queued_len(), 8);
    codec.consume_output(5);
    assert_eq!(codec.pending_output(), b"wo\n");
    codec.consume_output(3);
    assert!(codec.pending_output().is_empty());
    assert_eq!(codec.queued_len(), 0);
}

#[test]
fn exactly_one_mebibyte_unread_is_allowed() {
    let mut codec = LineCodec::new();
    codec
        .queue(&vec![b'x'; MAX_OUT_QUEUE])
        .expect("exactly the limit fits");
    assert_eq!(codec.queued_len(), MAX_OUT_QUEUE);
}

#[test]
fn more_than_one_mebibyte_unread_is_overflow() {
    let mut codec = LineCodec::new();
    codec.queue(&vec![b'x'; MAX_OUT_QUEUE]).expect("fits");
    assert_eq!(codec.queue(b"y"), Err(FramingError::OutQueueOverflow));
}

#[test]
fn reading_frees_room_in_the_out_queue() {
    let mut codec = LineCodec::new();
    codec.queue(&vec![b'x'; MAX_OUT_QUEUE]).expect("fits");
    codec.consume_output(1024);
    codec.queue(&[b'y'; 1024]).expect("room was freed");
    assert_eq!(codec.queued_len(), MAX_OUT_QUEUE);
}

#[test]
fn a_single_oversized_message_is_overflow() {
    let mut codec = LineCodec::new();
    assert_eq!(
        codec.queue(&vec![b'x'; MAX_OUT_QUEUE + 1]),
        Err(FramingError::OutQueueOverflow)
    );
}

proptest! {
    /// Splitting a byte stream at arbitrary points yields the same lines as feeding it whole.
    #[test]
    fn arbitrary_chunking_reassembles_the_same_lines(
        lines in proptest::collection::vec("[^\n]{0,64}", 0..16),
        cuts in proptest::collection::vec(any::<prop::sample::Index>(), 0..16),
    ) {
        let stream: Vec<u8> = lines.iter().flat_map(|l| {
            let mut b = l.as_bytes().to_vec();
            b.push(b'\n');
            b
        }).collect();

        let mut points: Vec<usize> = cuts.iter().map(|i| i.index(stream.len() + 1)).collect();
        points.sort_unstable();
        let mut codec = LineCodec::new();
        let mut got = Vec::new();
        let mut start = 0;
        for point in points.into_iter().chain([stream.len()]) {
            codec.feed(&stream[start..point]);
            start = point;
            got.extend(drain_lines(&mut codec));
        }
        let expected: Vec<Vec<u8>> = lines.iter().map(|l| l.as_bytes().to_vec()).collect();
        prop_assert_eq!(got, expected);
    }

    #[test]
    fn arbitrary_bytes_never_panic(chunks in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..512), 0..32)) {
        let mut codec = LineCodec::new();
        for chunk in chunks {
            codec.feed(&chunk);
            while let Ok(Some(_)) = codec.next_line() {}
        }
    }
}
