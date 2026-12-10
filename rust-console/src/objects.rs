//! Console object token、存取權及 share mode；OS duplicate/inherit 引用由 ConDrv 管理。
//! 固定 upstream f88b209：server/ObjectHeader.cpp、ObjectHandle.cpp、IoDispatchers.cpp。
#![forbid(unsafe_code)]

use crate::protocol::Tokens;
use std::collections::BTreeMap;

pub(crate) const READ: u32 = 0x8000_0000;
pub(crate) const WRITE: u32 = 0x4000_0000;
pub(crate) const INVALID_HANDLE: u32 = 0xc007_0006;
pub(crate) const ACCESS_DENIED: u32 = 0xc007_0005;
pub(crate) const SHARE_VIOLATION: u32 = 0xc007_0020;
pub(crate) const INVALID_PARAMETER: u32 = 0xc000_000d;
pub(crate) const NOT_SUPPORTED: u32 = 0xc000_00bb;
const INSUFFICIENT_RESOURCES: u32 = 0xc000_009a;
const MAX_OBJECTS: usize = 1024;
const FIRST_CREATED_TOKEN: u64 = 1 << 63;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Input,
    Output,
}

struct Object {
    kind: Kind,
    access: u32,
    share: u32,
    default_owner: Option<u64>,
}

pub(crate) struct Table {
    entries: BTreeMap<u64, Object>,
    next_token: u64,
}

impl Table {
    pub(crate) fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            next_token: FIRST_CREATED_TOKEN,
        }
    }

    pub(crate) fn connect(&mut self, tokens: Tokens) -> Result<(), u32> {
        let supplied = [tokens.process, tokens.input, tokens.output];
        if supplied.iter().any(|token| {
            *token == 0
                || *token >= FIRST_CREATED_TOKEN
                || self.entries.contains_key(token)
                || self
                    .entries
                    .values()
                    .any(|entry| entry.default_owner == Some(*token))
        }) || tokens.process == tokens.input
            || tokens.process == tokens.output
            || tokens.input == tokens.output
        {
            return Err(INVALID_PARAMETER);
        }
        if self.entries.len() > MAX_OBJECTS - 2 {
            return Err(INSUFFICIENT_RESOURCES);
        }
        self.check_share(Kind::Input, READ | WRITE, 3)?;
        self.check_share(Kind::Output, READ | WRITE, 3)?;
        // 兩個 share checks 都通過，先原子加入 process-owned defaults。
        for (token, kind) in [(tokens.input, Kind::Input), (tokens.output, Kind::Output)] {
            self.entries.insert(
                token,
                Object {
                    kind,
                    access: READ | WRITE,
                    share: 3,
                    default_owner: Some(tokens.process),
                },
            );
        }
        Ok(())
    }

    pub(crate) fn disconnect(&mut self, tokens: Tokens) {
        for token in [tokens.input, tokens.output] {
            if self
                .entries
                .get(&token)
                .is_some_and(|entry| entry.default_owner == Some(tokens.process))
            {
                self.entries.remove(&token);
            }
        }
    }

    pub(crate) fn create(&mut self, object_type: u32, access: u32, share: u32) -> Result<u64, u32> {
        let kind = match object_type {
            1 => Kind::Input,
            2 => Kind::Output,
            3 => return Err(NOT_SUPPORTED),
            4 if access & (READ | WRITE) == READ => Kind::Input,
            4 if access & (READ | WRITE) == WRITE => Kind::Output,
            _ => return Err(INVALID_PARAMETER),
        };
        if self.entries.len() >= MAX_OBJECTS {
            return Err(INSUFFICIENT_RESOURCES);
        }
        let next_token = self
            .next_token
            .checked_add(1)
            .ok_or(INSUFFICIENT_RESOURCES)?;
        self.check_share(kind, access, share)?;
        let token = self.next_token;
        self.entries.insert(
            token,
            Object {
                kind,
                access,
                share,
                default_owner: None,
            },
        );
        self.next_token = next_token;
        Ok(token)
    }

    pub(crate) fn get(&self, token: u64, access: u32, kind: Option<Kind>) -> Result<Kind, u32> {
        let entry = self.entries.get(&token).ok_or(INVALID_HANDLE)?;
        if entry.access & access != access {
            return Err(ACCESS_DENIED);
        }
        if kind.is_some_and(|kind| kind != entry.kind) {
            return Err(INVALID_HANDLE);
        }
        Ok(entry.kind)
    }

    pub(crate) fn close(&mut self, token: u64) -> Result<(), u32> {
        let entry = self.entries.get(&token).ok_or(INVALID_HANDLE)?;
        // defaults 由 process 擁有；只有 CREATE_OBJECT 成功後先交 driver 最終 Close。
        if entry.default_owner.is_some() {
            return Err(INVALID_HANDLE);
        }
        self.entries.remove(&token);
        Ok(())
    }

    fn check_share(&self, kind: Kind, access: u32, share: u32) -> Result<(), u32> {
        if self
            .entries
            .values()
            .filter(|entry| entry.kind == kind)
            .any(|entry| {
                (access & READ != 0 && entry.share & 1 == 0)
                    || (entry.access & READ != 0 && share & 1 == 0)
                    || (access & WRITE != 0 && entry.share & 2 == 0)
                    || (entry.access & WRITE != 0 && share & 2 == 0)
            })
        {
            return Err(SHARE_VIOLATION);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Tokens;

    const A: Tokens = Tokens {
        process: 1,
        input: 2,
        output: 3,
    };
    const B: Tokens = Tokens {
        process: 4,
        input: 5,
        output: 6,
    };

    #[test]
    fn rust_console_object_handles_preserve_access_and_inheritance() {
        let mut table = Table::new();
        table.connect(A).unwrap();
        table.connect(B).unwrap();
        assert_eq!(
            table.get(A.input, READ | WRITE, Some(Kind::Input)),
            Ok(Kind::Input)
        );
        assert_eq!(
            table.get(B.output, READ | WRITE, Some(Kind::Output)),
            Ok(Kind::Output)
        );
        let token = table.create(2, READ, 3).unwrap();
        assert!(token >= 1 << 63);
        assert_eq!(table.get(token, READ, Some(Kind::Output)), Ok(Kind::Output));
        assert_eq!(
            table.get(token, WRITE, Some(Kind::Output)),
            Err(ACCESS_DENIED)
        );

        // Fake driver：duplicate/inherit 共用 opaque token，只有最後 Close 才通知 host。
        let mut aliases = vec![token, token, token];
        aliases.pop();
        table.disconnect(A);
        assert_eq!(table.get(A.input, 0, None), Err(INVALID_HANDLE));
        assert_eq!(table.get(B.input, READ, None), Ok(Kind::Input));
        assert_eq!(table.get(aliases[0], READ, None), Ok(Kind::Output));
        aliases.pop();
        assert_eq!(table.get(aliases[0], WRITE, None), Err(ACCESS_DENIED));
        table.close(aliases.pop().unwrap()).unwrap();
        assert_eq!(table.get(token, 0, None), Err(INVALID_HANDLE));
        assert_eq!(table.close(token), Err(INVALID_HANDLE));
        assert!(table.create(2, READ, 3).unwrap() > token);
    }

    #[test]
    fn lookup_checks_access_before_kind_and_rejects_unknown_handles() {
        let mut table = Table::new();
        let token = table.create(1, READ | 0x100, 3).unwrap();
        assert_eq!(
            table.get(token, WRITE, Some(Kind::Output)),
            Err(ACCESS_DENIED)
        );
        assert_eq!(
            table.get(token, READ, Some(Kind::Output)),
            Err(INVALID_HANDLE)
        );
        assert_eq!(table.get(token, 0x100, Some(Kind::Input)), Ok(Kind::Input));
        assert_eq!(table.get(token, 0x200, None), Err(ACCESS_DENIED));
        for unknown in [0, 1, u64::MAX] {
            assert_eq!(table.get(unknown, 0, None), Err(INVALID_HANDLE));
            assert_eq!(table.close(unknown), Err(INVALID_HANDLE));
        }
    }

    #[test]
    fn generic_objects_use_access_and_unknown_kinds_fail() {
        let mut table = Table::new();
        let input = table.create(4, READ | 0x100, 3).unwrap();
        let output = table.create(4, WRITE, 3).unwrap();
        assert_eq!(table.get(input, READ, None), Ok(Kind::Input));
        assert_eq!(table.get(output, WRITE, None), Ok(Kind::Output));
        for access in [0, READ | WRITE, 0x100] {
            assert_eq!(table.create(4, access, 3), Err(INVALID_PARAMETER));
        }
        assert_eq!(table.create(3, READ | WRITE, 3), Err(NOT_SUPPORTED));
        for kind in [0, 5, u32::MAX] {
            assert_eq!(table.create(kind, READ, 3), Err(INVALID_PARAMETER));
        }
        assert_eq!(table.entries.len(), 2);
    }

    #[test]
    fn sharing_is_bidirectional_and_failed_creates_do_not_mutate() {
        let mut table = Table::new();
        let reader = table.create(1, READ, 1).unwrap();
        let next_token = table.next_token;
        assert_eq!(table.create(1, WRITE, 3), Err(SHARE_VIOLATION));
        assert_eq!(table.create(1, 0, 0), Err(SHARE_VIOLATION));
        assert_eq!(table.entries.len(), 1);
        assert_eq!(table.next_token, next_token);
        let other_kind = table.create(2, WRITE, 0).unwrap();
        table.close(other_kind).unwrap();
        table.close(reader).unwrap();
        let exclusive = table.create(1, WRITE, 0).unwrap();
        assert_eq!(table.create(1, READ, 3), Err(SHARE_VIOLATION));
        table.close(exclusive).unwrap();
        let ignored_bits = table.create(1, 0x100, 0x100).unwrap();
        table.create(1, 0x200, 0x200).unwrap();
        table.close(ignored_bits).unwrap();
    }

    #[test]
    fn connect_is_atomic_and_disconnect_only_removes_its_defaults() {
        let mut table = Table::new();
        let exclusive = table.create(2, WRITE, 0).unwrap();
        assert_eq!(table.connect(A), Err(SHARE_VIOLATION));
        assert_eq!(table.get(A.input, 0, None), Err(INVALID_HANDLE));
        assert_eq!(table.entries.len(), 1);
        table.close(exclusive).unwrap();
        table.connect(A).unwrap();
        table.connect(B).unwrap();
        assert_eq!(table.connect(A), Err(INVALID_PARAMETER));
        assert_eq!(table.close(A.input), Err(INVALID_HANDLE));
        assert_eq!(table.get(A.input, READ, None), Ok(Kind::Input));
        table.disconnect(Tokens {
            process: B.process,
            ..A
        });
        assert_eq!(table.get(A.output, WRITE, None), Ok(Kind::Output));
        table.disconnect(A);
        table.disconnect(A);
        assert_eq!(table.entries.len(), 2);
        assert_eq!(table.get(B.output, WRITE, None), Ok(Kind::Output));
    }

    #[test]
    fn invalid_connect_tokens_never_change_the_table() {
        let mut table = Table::new();
        for tokens in [
            Tokens { process: 0, ..A },
            Tokens { input: 0, ..A },
            Tokens {
                input: A.output,
                ..A
            },
            Tokens {
                input: A.process,
                ..A
            },
            Tokens {
                output: A.process,
                ..A
            },
            Tokens {
                process: 1 << 63,
                ..A
            },
            Tokens {
                input: 1 << 63,
                ..A
            },
            Tokens {
                output: 1 << 63,
                ..A
            },
        ] {
            assert_eq!(table.connect(tokens), Err(INVALID_PARAMETER));
            assert!(table.entries.is_empty());
        }
        table.connect(A).unwrap();
        assert_eq!(
            table.connect(Tokens {
                process: A.process,
                ..B
            }),
            Err(INVALID_PARAMETER)
        );
        assert_eq!(
            table.connect(Tokens {
                input: A.input,
                ..B
            }),
            Err(INVALID_PARAMETER)
        );
        assert_eq!(table.entries.len(), 2);
    }

    #[test]
    fn object_cap_and_counter_exhaustion_are_atomic() {
        let mut table = Table::new();
        for _ in 0..MAX_OBJECTS - 1 {
            table.create(1, READ, 3).unwrap();
        }
        assert_eq!(table.connect(A), Err(INSUFFICIENT_RESOURCES));
        assert_eq!(table.entries.len(), MAX_OBJECTS - 1);
        let last = table.create(1, READ, 3).unwrap();
        assert_eq!(table.create(1, READ, 3), Err(INSUFFICIENT_RESOURCES));
        table.close(last).unwrap();
        table.create(1, READ, 3).unwrap();

        let mut table = Table::new();
        table.next_token = u64::MAX;
        assert_eq!(table.create(1, READ, 3), Err(INSUFFICIENT_RESOURCES));
        assert!(table.entries.is_empty());
        assert_eq!(table.next_token, u64::MAX);
    }
}
