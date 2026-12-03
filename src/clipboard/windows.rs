//! Bounded Unicode publication; adapters own allocation and transfer bookkeeping.

#[cfg(target_os = "windows")]
pub mod native;
pub mod read;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    InvalidText,
    Busy,
    Failed,
    Unavailable,
    Changed,
}

pub trait Adapter {
    type Memory;
    fn allocate(&mut self, units: &[u16]) -> Result<Self::Memory, Error>;
    fn open(&mut self) -> Result<(), Error>;
    fn empty(&mut self) -> Result<(), Error>;
    /// On success the adapter relinquishes memory ownership to the system.
    fn set(&mut self, memory: &mut Self::Memory) -> Result<(), Error>;
    fn close(&mut self) -> Result<(), Error>;
}

pub fn publish(
    text: Option<&str>,
    limit: usize,
    adapter: &mut impl Adapter,
) -> Result<bool, Error> {
    let Some(text) = text else {
        return Ok(false);
    };
    if limit > super::write::MAX_CLIPBOARD_BYTES || text.len() > limit {
        return Err(Error::TooLarge);
    }
    if text.contains('\0') {
        return Err(Error::InvalidText);
    }
    let mut units = Vec::new();
    // UTF-16 units never exceed UTF-8 bytes; allow one terminating NUL.
    units
        .try_reserve_exact(text.encode_utf16().count() + 1)
        .map_err(|_| Error::Failed)?;
    units.extend(text.encode_utf16());
    units.push(0);
    let mut memory = adapter.allocate(&units)?;
    adapter.open()?;
    let result = adapter.empty().and_then(|()| adapter.set(&mut memory));
    let closed = adapter.close();
    result.and(closed).map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    struct Memory(Rc<Cell<usize>>, bool);
    impl Drop for Memory {
        fn drop(&mut self) {
            if !self.1 {
                self.0.set(self.0.get() + 1);
            }
        }
    }
    #[derive(Default)]
    struct Fake {
        calls: Vec<&'static str>,
        units: Vec<u16>,
        freed: Rc<Cell<usize>>,
        fail: Option<&'static str>,
    }
    impl Fake {
        fn step(&mut self, name: &'static str) -> Result<(), Error> {
            self.calls.push(name);
            if self.fail == Some(name) {
                Err(if name == "open" {
                    Error::Busy
                } else {
                    Error::Failed
                })
            } else {
                Ok(())
            }
        }
    }
    impl Adapter for Fake {
        type Memory = Memory;
        fn allocate(&mut self, units: &[u16]) -> Result<Memory, Error> {
            self.step("allocate")?;
            self.units = units.to_vec();
            Ok(Memory(self.freed.clone(), false))
        }
        fn open(&mut self) -> Result<(), Error> {
            self.step("open")
        }
        fn empty(&mut self) -> Result<(), Error> {
            self.step("empty")
        }
        fn set(&mut self, memory: &mut Memory) -> Result<(), Error> {
            self.step("set")?;
            memory.1 = true;
            Ok(())
        }
        fn close(&mut self) -> Result<(), Error> {
            self.step("close")
        }
    }
    #[test]
    fn windows_clipboard_copy_preserves_text_and_ownership() {
        let text = " 繁體中文\t😀\r\n硬換行\n ";
        let mut fake = Fake::default();
        assert_eq!(publish(None, 1024, &mut fake), Ok(false));
        assert!(fake.calls.is_empty());
        assert_eq!(
            publish(Some("a\0b"), 1024, &mut fake),
            Err(Error::InvalidText)
        );
        assert_eq!(publish(Some(text), 1, &mut fake), Err(Error::TooLarge));
        assert!(fake.calls.is_empty());
        assert_eq!(publish(Some(text), 1024, &mut fake), Ok(true));
        assert_eq!(
            fake.units,
            text.encode_utf16().chain(Some(0)).collect::<Vec<_>>()
        );
        assert_eq!(fake.calls, ["allocate", "open", "empty", "set", "close"]);
        assert_eq!(fake.freed.get(), 0);
        for failure in ["allocate", "open", "empty", "set", "close"] {
            let mut fake = Fake {
                fail: Some(failure),
                ..Fake::default()
            };
            assert_eq!(
                publish(Some(text), 1024, &mut fake),
                Err(if failure == "open" {
                    Error::Busy
                } else {
                    Error::Failed
                })
            );
            assert_eq!(
                fake.freed.get(),
                usize::from(!matches!(failure, "allocate" | "close"))
            );
            assert_eq!(
                fake.calls.contains(&"close"),
                !matches!(failure, "allocate" | "open")
            );
            if failure == "open" {
                assert!(!fake.calls.contains(&"empty"));
            }
        }
        let mut fake = Fake::default();
        assert_eq!(publish(Some(""), 1024, &mut fake), Ok(true));
        assert_eq!(fake.units, [0]);
    }
}
