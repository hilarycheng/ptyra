//! 有界 client 身份及 pending request ownership；唔實作 Console object access policy。
#![forbid(unsafe_code)]

use crate::protocol::{Descriptor, MAX_PAYLOAD, Tokens};
use std::{collections::BTreeMap, io};

const MAX_CLIENTS: usize = 16;
const MAX_PENDING: usize = 256;

struct Client {
    pid: u32,
    tid: u32,
    tokens: Tokens,
    connected: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Ticket {
    owner: u64,
    id: u64,
    generation: u64,
}

impl Ticket {
    pub(crate) fn owner(self) -> u64 {
        self.owner
    }

    pub(crate) fn id(self) -> u64 {
        self.id
    }
}

pub(crate) struct Registry {
    clients: BTreeMap<u64, Client>,
    pending: BTreeMap<u64, (Ticket, Descriptor)>,
    next_token: u64,
    next_generation: u64,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid Console client ownership or limit",
    )
}

impl Registry {
    pub(crate) fn new() -> Self {
        Self {
            clients: BTreeMap::new(),
            pending: BTreeMap::new(),
            next_token: 1,
            next_generation: 1,
        }
    }

    pub(crate) fn expect(&mut self, pid: u32, tid: u32) -> io::Result<Tokens> {
        if pid == 0
            || tid == 0
            || self.clients.len() >= MAX_CLIENTS
            || self.clients.values().any(|client| client.pid == pid)
        {
            return Err(invalid());
        }
        let next_token = self.next_token.checked_add(3).ok_or_else(invalid)?;
        if next_token > 1 << 63 {
            return Err(invalid());
        }
        let tokens = Tokens {
            process: self.next_token,
            input: self.next_token + 1,
            output: self.next_token + 2,
        };
        self.clients.insert(
            tokens.process,
            Client {
                pid,
                tid,
                tokens,
                connected: false,
            },
        );
        self.next_token = next_token;
        Ok(tokens)
    }

    pub(crate) fn begin(&mut self, descriptor: Descriptor) -> io::Result<(Tokens, Ticket)> {
        if descriptor.input > MAX_PAYLOAD
            || descriptor.output > MAX_PAYLOAD
            || descriptor.function == 4
            || self.pending.contains_key(&descriptor.id)
        {
            return Err(invalid());
        }
        let connect = descriptor.function == 1;
        let client = if connect {
            self.clients.values().find(|client| {
                descriptor.process == u64::from(client.pid)
                    && descriptor.object == u64::from(client.tid)
            })
        } else {
            self.clients.get(&descriptor.process)
        }
        .ok_or_else(invalid)?;
        if client.connected == connect {
            return Err(invalid());
        }
        let disconnect = descriptor.function == 2;
        let disconnects = self
            .pending
            .values()
            .filter(|(_, request)| request.function == 2)
            .count();
        // 正常 queue 滿時仍可斷線清理；每個 owner 只准一個有界 control ticket。
        if (disconnect
            && (disconnects >= MAX_CLIENTS
                || self.pending.values().any(|(ticket, request)| {
                    ticket.owner == client.tokens.process && request.function == 2
                })))
            || (!disconnect && self.pending.len() - disconnects >= MAX_PENDING)
        {
            return Err(invalid());
        }
        let tokens = client.tokens;
        // 所有可失敗驗證完成後先改狀態；失敗 CONNECT 唔會消耗預期身份。
        let ticket = self.record(descriptor, tokens.process)?;
        if connect {
            self.clients.get_mut(&tokens.process).unwrap().connected = true;
        }
        Ok((tokens, ticket))
    }

    pub(crate) fn begin_close(&mut self, descriptor: Descriptor) -> io::Result<Ticket> {
        // CLOSE 係 driver 最後 handle 釋放通知，上游唔要求仍有 live process。
        if descriptor.function != 4
            || descriptor.input != 0
            || descriptor.output != 0
            || self
                .pending
                .values()
                .any(|(_, request)| request.function == 4)
        {
            return Err(invalid());
        }
        self.record(descriptor, 0)
    }

    fn record(&mut self, descriptor: Descriptor, owner: u64) -> io::Result<Ticket> {
        if self.pending.contains_key(&descriptor.id) {
            return Err(invalid());
        }
        let next_generation = self.next_generation.checked_add(1).ok_or_else(invalid)?;
        let ticket = Ticket {
            owner,
            id: descriptor.id,
            generation: self.next_generation,
        };
        self.pending.insert(ticket.id, (ticket, descriptor));
        self.next_generation = next_generation;
        Ok(ticket)
    }

    pub(crate) fn check(&self, ticket: Ticket, reply_id: u64) -> io::Result<()> {
        if ticket.id != reply_id
            || !self
                .pending
                .get(&reply_id)
                .is_some_and(|(pending, _)| *pending == ticket)
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self, ticket: Ticket) -> io::Result<()> {
        self.check(ticket, ticket.id())?;
        self.pending.remove(&ticket.id);
        Ok(())
    }

    pub(crate) fn disconnect(&mut self, ticket: Ticket) -> io::Result<Vec<Descriptor>> {
        self.check(ticket, ticket.id)?;
        if self.pending[&ticket.id].1.function != 2
            || !self
                .clients
                .get(&ticket.owner)
                .is_some_and(|client| client.connected)
        {
            return Err(invalid());
        }
        let cancelled = self
            .pending
            .values()
            .filter(|(pending, _)| pending.owner == ticket.owner && *pending != ticket)
            .map(|(_, descriptor)| *descriptor)
            .collect();
        self.clients.remove(&ticket.owner);
        // DISCONNECT 自身仍要回覆；其他舊 tickets 即使 request ID 重用都已失效。
        self.pending
            .retain(|_, (pending, _)| pending.owner != ticket.owner || *pending == ticket);
        Ok(cancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Descriptor, Tokens};

    fn connect(id: u64, pid: u32, tid: u32) -> Descriptor {
        Descriptor {
            id,
            process: u64::from(pid),
            object: u64::from(tid),
            function: 1,
            input: 1340,
            output: 24,
        }
    }

    fn mode(id: u64, tokens: Tokens) -> Descriptor {
        Descriptor {
            id,
            process: tokens.process,
            object: tokens.input,
            function: 7,
            input: 12,
            output: 4,
        }
    }

    fn detach(id: u64, tokens: Tokens) -> Descriptor {
        Descriptor {
            function: 2,
            input: 0,
            output: 0,
            object: 0,
            ..mode(id, tokens)
        }
    }

    fn attached(registry: &mut Registry, pid: u32, tid: u32) -> Tokens {
        let expected = registry.expect(pid, tid).unwrap();
        let (tokens, ticket) = registry.begin(connect(u64::from(pid), pid, tid)).unwrap();
        assert_eq!(tokens.process, expected.process);
        assert_eq!(tokens.input, expected.input);
        assert_eq!(tokens.output, expected.output);
        registry.finish(ticket).unwrap();
        tokens
    }

    #[test]
    fn rust_console_client_disconnect_cancels_own_requests() {
        let mut registry = Registry::new();
        let a = attached(&mut registry, 101, 201);
        let b = attached(&mut registry, 102, 202);
        let (_, a_first) = registry.begin(mode(1, a)).unwrap();
        let (_, b_pending) = registry.begin(mode(2, b)).unwrap();
        let (_, a_second) = registry.begin(mode(3, a)).unwrap();
        let (_, disconnect) = registry.begin(detach(4, a)).unwrap();

        let cancelled = registry.disconnect(disconnect).unwrap();
        assert_eq!(
            cancelled
                .iter()
                .map(|request| request.id)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        assert!(cancelled.iter().all(|request| request.process == a.process));
        assert!(registry.check(a_first, 1).is_err());
        assert!(registry.finish(a_second).is_err());
        registry.check(b_pending, 2).unwrap();
        registry.check(disconnect, 4).unwrap();
        assert!(registry.disconnect(disconnect).is_err());
        assert!(registry.begin(mode(5, a)).is_err());
        registry.finish(disconnect).unwrap();
        registry.finish(b_pending).unwrap();

        let replacement = attached(&mut registry, 101, 201);
        assert!(replacement.process > b.output);
        assert!(registry.begin(mode(6, a)).is_err());
        let (_, new_pending) = registry.begin(mode(1, replacement)).unwrap();
        assert!(registry.finish(a_first).is_err());
        registry.check(new_pending, 1).unwrap();
    }

    #[test]
    fn completions_reject_wrong_owner_id_and_reused_request_generation() {
        let mut registry = Registry::new();
        let a = attached(&mut registry, 101, 201);
        let b = attached(&mut registry, 102, 202);
        let (_, first) = registry.begin(mode(1, a)).unwrap();
        assert_eq!(first.owner(), a.process);
        assert_eq!(first.id(), 1);
        assert!(registry.check(first, 2).is_err());
        let forged = Ticket {
            owner: b.process,
            ..first
        };
        assert!(registry.check(forged, 1).is_err());
        assert!(registry.finish(forged).is_err());
        assert!(registry.begin(mode(1, b)).is_err());
        assert!(registry.disconnect(first).is_err());
        registry.finish(first).unwrap();
        assert!(registry.finish(first).is_err());

        let (_, replacement) = registry.begin(mode(1, a)).unwrap();
        assert_ne!(first, replacement);
        assert!(registry.check(first, 1).is_err());
        assert!(registry.finish(first).is_err());
        registry.check(replacement, 1).unwrap();
        registry.finish(replacement).unwrap();
    }

    #[test]
    fn clients_require_expected_identity_and_unique_connect() {
        let mut registry = Registry::new();
        assert!(registry.expect(0, 201).is_err());
        assert!(registry.expect(101, 0).is_err());
        assert!(registry.begin(connect(1, 101, 201)).is_err());
        let tokens = registry.expect(101, 201).unwrap();
        assert!(tokens.process != 0 && tokens.input != 0 && tokens.output != 0);
        assert!(tokens.process != tokens.input && tokens.process != tokens.output);
        assert_ne!(tokens.input, tokens.output);
        assert!(registry.expect(101, 202).is_err());
        assert!(registry.begin(connect(1, 101, 202)).is_err());
        assert!(registry.begin(connect(1, 102, 201)).is_err());
        assert!(registry.begin(mode(1, tokens)).is_err());
        let (_, connect_ticket) = registry.begin(connect(1, 101, 201)).unwrap();
        assert!(registry.begin(connect(2, 101, 201)).is_err());
        registry.finish(connect_ticket).unwrap();
        assert!(registry.begin(connect(2, 101, 201)).is_err());
        assert!(
            registry
                .begin(Descriptor {
                    process: u64::MAX,
                    ..mode(2, tokens)
                })
                .is_err()
        );
        assert!(
            registry
                .begin(Descriptor {
                    input: u32::MAX,
                    ..mode(2, tokens)
                })
                .is_err()
        );
        assert!(
            registry
                .begin(Descriptor {
                    output: u32::MAX,
                    ..mode(2, tokens)
                })
                .is_err()
        );
        assert!(registry.begin(mode(2, tokens)).is_ok());
    }

    #[test]
    fn client_and_pending_limits_reject_without_partial_mutation() {
        let mut registry = Registry::new();
        for pid in 1..=16 {
            registry.expect(pid, pid + 100).unwrap();
        }
        assert!(registry.expect(17, 117).is_err());
        let (a, ticket) = registry.begin(connect(1, 1, 101)).unwrap();
        registry.finish(ticket).unwrap();
        let (_, disconnect) = registry.begin(detach(1, a)).unwrap();
        assert!(registry.disconnect(disconnect).unwrap().is_empty());
        registry.finish(disconnect).unwrap();
        assert!(registry.expect(17, 117).is_ok());

        let mut registry = Registry::new();
        let tokens = attached(&mut registry, 101, 201);
        registry.expect(102, 202).unwrap();
        let mut first = None;
        for id in 1..=256 {
            let (_, ticket) = registry.begin(mode(id, tokens)).unwrap();
            first.get_or_insert(ticket);
        }
        assert!(registry.begin(mode(257, tokens)).is_err());
        assert!(registry.begin(connect(257, 102, 202)).is_err());
        registry.finish(first.unwrap()).unwrap();
        let (_, ticket) = registry.begin(connect(257, 102, 202)).unwrap();
        registry.finish(ticket).unwrap();
    }

    #[test]
    fn full_request_queue_still_allows_each_client_to_disconnect() {
        let mut registry = Registry::new();
        let a = attached(&mut registry, 101, 201);
        let b = attached(&mut registry, 102, 202);
        let mut a_pending = Vec::new();
        let mut b_pending = Vec::new();
        for id in 1..=256 {
            let (tokens, own_pending) = if id % 2 == 0 {
                (a, &mut a_pending)
            } else {
                (b, &mut b_pending)
            };
            own_pending.push(registry.begin(mode(id, tokens)).unwrap().1);
        }
        assert!(registry.begin(mode(257, a)).is_err());
        let (_, a_disconnect) = registry.begin(detach(257, a)).unwrap();
        let (_, b_disconnect) = registry.begin(detach(258, b)).unwrap();
        assert!(registry.begin(mode(259, b)).is_err());

        let cancelled = registry.disconnect(a_disconnect).unwrap();
        assert_eq!(cancelled.len(), a_pending.len());
        assert!(cancelled.iter().all(|request| request.process == a.process));
        for ticket in a_pending {
            assert!(registry.check(ticket, ticket.id()).is_err());
        }
        for ticket in &b_pending {
            registry.check(*ticket, ticket.id()).unwrap();
        }
        registry.check(a_disconnect, 257).unwrap();
        registry.check(b_disconnect, 258).unwrap();

        let cancelled = registry.disconnect(b_disconnect).unwrap();
        assert_eq!(cancelled.len(), b_pending.len());
        assert!(cancelled.iter().all(|request| request.process == b.process));
        registry.finish(a_disconnect).unwrap();
        registry.finish(b_disconnect).unwrap();
        assert!(registry.pending.is_empty());
    }

    #[test]
    fn disconnect_reserve_is_bounded_and_rejects_duplicate_owner() {
        let mut registry = Registry::new();
        let clients: Vec<_> = (1001..=1016)
            .map(|pid| attached(&mut registry, pid, pid + 100))
            .collect();
        for id in 1..=256 {
            registry
                .begin(mode(id, clients[(id as usize - 1) % clients.len()]))
                .unwrap();
        }
        let mut disconnects = Vec::new();
        for (index, tokens) in clients.into_iter().enumerate() {
            let id = 10_001 + index as u64;
            disconnects.push(registry.begin(detach(id, tokens)).unwrap().1);
            assert!(registry.begin(detach(id + 100, tokens)).is_err());
        }
        assert_eq!(registry.pending.len(), MAX_PENDING + MAX_CLIENTS);
        let first = disconnects[0];
        assert_eq!(registry.disconnect(first).unwrap().len(), 16);
        let replacement = attached(&mut registry, 2001, 2101);
        // 已斷線但未回覆嘅 control ticket 仍佔用保留容量。
        assert!(registry.begin(detach(20_001, replacement)).is_err());
        registry.finish(first).unwrap();
        let (_, ticket) = registry.begin(detach(20_001, replacement)).unwrap();
        registry.check(ticket, 20_001).unwrap();
        assert!(registry.pending.len() <= MAX_PENDING + MAX_CLIENTS);
    }

    #[test]
    fn exhausted_counters_fail_before_client_or_pending_mutation() {
        let mut registry = Registry::new();
        registry.next_token = u64::MAX - 1;
        assert!(registry.expect(101, 201).is_err());
        registry.next_token = 1;
        let tokens = registry.expect(101, 201).unwrap();
        assert_eq!((tokens.process, tokens.input, tokens.output), (1, 2, 3));

        registry.next_generation = u64::MAX;
        assert!(registry.begin(connect(1, 101, 201)).is_err());
        registry.next_generation = 1;
        let (_, ticket) = registry.begin(connect(1, 101, 201)).unwrap();
        registry.finish(ticket).unwrap();

        registry.next_generation = u64::MAX;
        assert!(registry.begin(mode(2, tokens)).is_err());
        registry.next_generation = 2;
        let (_, ticket) = registry.begin(mode(2, tokens)).unwrap();
        registry.check(ticket, 2).unwrap();
    }

    #[test]
    fn driver_close_has_bounded_ownership_without_a_live_client() {
        let mut registry = Registry::new();
        let a = attached(&mut registry, 101, 201);
        let (_, pending) = registry.begin(mode(1, a)).unwrap();
        let close = Descriptor {
            id: 1,
            process: 0,
            object: 1 << 63,
            function: 4,
            input: 0,
            output: 0,
        };
        assert!(registry.begin_close(close).is_err());
        let ticket = registry.begin_close(Descriptor { id: 2, ..close }).unwrap();
        assert_eq!(ticket.owner(), 0);
        assert!(registry.begin_close(Descriptor { id: 3, ..close }).is_err());
        let (_, detach) = registry.begin(detach(4, a)).unwrap();
        registry.disconnect(detach).unwrap();
        assert!(registry.check(pending, 1).is_err());
        registry.check(ticket, 2).unwrap();
        registry.finish(ticket).unwrap();
        let ticket = registry.begin_close(Descriptor { id: 3, ..close }).unwrap();
        registry.finish(ticket).unwrap();
        assert!(
            registry
                .begin_close(Descriptor { input: 1, ..close })
                .is_err()
        );
        assert!(
            registry
                .begin_close(Descriptor {
                    function: 2,
                    ..close
                })
                .is_err()
        );
    }

    #[test]
    fn default_tokens_never_enter_the_driver_object_namespace() {
        let mut registry = Registry::new();
        registry.next_token = (1 << 63) - 2;
        assert!(registry.expect(101, 201).is_err());
        assert!(registry.clients.is_empty());
    }
}
