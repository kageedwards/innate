//! IPC event fan-out to subscribed clients, and the per-connection buffers it shares with
//! the server.

use std::collections::{BTreeMap, BTreeSet};

use innate_ipc::{Event, EventKind, FramingError, LineCodec, encode_event};

/// An IPC connection; never reused within a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(u64);

#[derive(Debug, Default)]
struct Connection {
    codec: LineCodec,
    subscriptions: BTreeSet<EventKind>,
}

/// All IPC connections with their framing buffers and subscriptions.
#[derive(Debug, Default)]
pub struct Subscribers {
    next_id: u64,
    clients: BTreeMap<ClientId, Connection>,
}

impl Subscribers {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self) -> ClientId {
        let id = ClientId(self.next_id);
        self.next_id += 1;
        self.clients.insert(id, Connection::default());
        id
    }

    pub fn remove(&mut self, client: ClientId) {
        self.clients.remove(&client);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn contains(&self, client: ClientId) -> bool {
        self.clients.contains_key(&client)
    }

    /// Adds `kinds` to the client's subscriptions.
    pub fn subscribe(&mut self, client: ClientId, kinds: impl IntoIterator<Item = EventKind>) {
        if let Some(connection) = self.clients.get_mut(&client) {
            connection.subscriptions.extend(kinds);
        }
    }

    /// Queues `event` for every client subscribed to its kind. Clients whose backlog would
    /// exceed the out-queue limit are removed and returned.
    pub fn emit(&mut self, event: &Event) -> Vec<ClientId> {
        let kind = event.kind();
        let line = encode_event(event);
        let mut dropped = Vec::new();
        for (id, connection) in &mut self.clients {
            if connection.subscriptions.contains(&kind) && connection.codec.queue(&line).is_err() {
                dropped.push(*id);
            }
        }
        for id in &dropped {
            self.clients.remove(id);
        }
        dropped
    }

    /// Queues a reply line for `client`.
    pub fn queue(&mut self, client: ClientId, bytes: &[u8]) -> Result<(), FramingError> {
        match self.clients.get_mut(&client) {
            Some(connection) => connection.codec.queue(bytes),
            None => Ok(()),
        }
    }

    pub fn codec_mut(&mut self, client: ClientId) -> Option<&mut LineCodec> {
        self.clients.get_mut(&client).map(|c| &mut c.codec)
    }

    pub fn pending_output(&self, client: ClientId) -> Option<&[u8]> {
        self.clients.get(&client).map(|c| c.codec.pending_output())
    }

    pub fn consume_output(&mut self, client: ClientId, n: usize) {
        if let Some(connection) = self.clients.get_mut(&client) {
            connection.codec.consume_output(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use innate_ipc::{Event, EventKind, MAX_OUT_QUEUE};
    use serde_json::Value;

    use super::{ClientId, Subscribers};

    /// Takes everything queued for `client` and parses it as JSON lines.
    fn take_lines(subs: &mut Subscribers, client: ClientId) -> Vec<Value> {
        let bytes = subs.pending_output(client).expect("client exists").to_vec();
        subs.consume_output(client, bytes.len());
        bytes
            .split(|b| *b == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).expect("JSON line"))
            .collect()
    }

    fn removed(name: &str) -> Event {
        Event::OutputRemoved { name: name.into() }
    }

    #[test]
    fn subscriber_receives_only_subscribed_kinds() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        let b = subs.add();
        subs.subscribe(a, [EventKind::OutputRemoved, EventKind::LockChanged]);
        subs.subscribe(b, [EventKind::FocusChanged]);

        subs.emit(&removed("HEADLESS-1"));
        subs.emit(&Event::LockChanged { locked: true });

        let kinds: Vec<_> = take_lines(&mut subs, a)
            .iter()
            .map(|e| e["event"].clone())
            .collect();
        assert_eq!(kinds, ["output_removed", "lock_changed"]);
        assert!(take_lines(&mut subs, b).is_empty());
    }

    #[test]
    fn client_without_subscriptions_receives_nothing() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        subs.emit(&removed("HEADLESS-1"));
        assert!(take_lines(&mut subs, a).is_empty());
    }

    #[test]
    fn subscribing_again_adds_kinds() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        subs.subscribe(a, [EventKind::OutputRemoved]);
        subs.subscribe(a, [EventKind::LockChanged]);
        subs.emit(&removed("HEADLESS-1"));
        subs.emit(&Event::LockChanged { locked: false });
        assert_eq!(take_lines(&mut subs, a).len(), 2);
    }

    #[test]
    fn events_arrive_in_emission_order_without_id() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        subs.subscribe(a, [EventKind::OutputRemoved]);
        for n in 0..10 {
            subs.emit(&removed(&format!("OUT-{n}")));
        }
        let lines = take_lines(&mut subs, a);
        let names: Vec<_> = lines.iter().map(|e| e["name"].clone()).collect();
        let expected: Vec<_> = (0..10).map(|n| Value::from(format!("OUT-{n}"))).collect();
        assert_eq!(names, expected);
        for line in &lines {
            assert!(line.get("id").is_none(), "events carry no id: {line}");
        }
    }

    #[test]
    fn slow_subscriber_over_the_limit_is_disconnected_and_others_continue() {
        let mut subs = Subscribers::new();
        let fast = subs.add();
        let slow = subs.add();
        subs.subscribe(fast, [EventKind::OutputRemoved]);
        subs.subscribe(slow, [EventKind::OutputRemoved]);

        let big = "x".repeat(64 * 1024);
        let rounds = MAX_OUT_QUEUE / big.len() + 2;
        let mut disconnected = Vec::new();
        for _ in 0..rounds {
            disconnected.extend(subs.emit(&removed(&big)));
            // The fast subscriber reads everything after each event.
            assert_eq!(take_lines(&mut subs, fast).len(), 1);
        }

        assert_eq!(
            disconnected,
            [slow],
            "only the slow subscriber is dropped, once"
        );
        assert!(!subs.contains(slow));
        assert!(subs.pending_output(slow).is_none());
        assert!(subs.contains(fast));

        subs.emit(&removed("after"));
        let lines = take_lines(&mut subs, fast);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["name"], "after");
    }

    #[test]
    fn backlog_up_to_the_limit_is_kept() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        subs.subscribe(a, [EventKind::LockChanged]);
        let line_len = innate_ipc::encode_event(&Event::LockChanged { locked: true }).len();
        for _ in 0..(MAX_OUT_QUEUE / line_len) {
            assert!(subs.emit(&Event::LockChanged { locked: true }).is_empty());
        }
        assert!(subs.contains(a));
        assert!(subs.pending_output(a).expect("client exists").len() <= MAX_OUT_QUEUE);
    }

    #[test]
    fn removed_client_receives_nothing() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        subs.subscribe(a, [EventKind::OutputRemoved]);
        subs.remove(a);
        assert!(subs.emit(&removed("HEADLESS-1")).is_empty());
        assert!(!subs.contains(a));
    }

    #[test]
    fn client_ids_are_not_reused() {
        let mut subs = Subscribers::new();
        let a = subs.add();
        subs.remove(a);
        let b = subs.add();
        assert_ne!(a, b);
    }
}
