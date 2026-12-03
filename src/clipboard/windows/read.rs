//! Only CF_UNICODETEXT is read; the first NUL terminates text, not allocation padding.
use super::Error;

pub trait Reader {
    fn identity(&self) -> (usize, u32);
    fn open(&mut self) -> Result<(), Error>;
    fn unicode(&mut self, limit: usize) -> Result<String, Error>;
    fn close(&mut self) -> Result<(), Error>;
}
pub fn receive(limit: usize, reader: &mut impl Reader) -> Result<String, Error> {
    if limit > crate::clipboard::read::MAX_PASTE_BYTES {
        return Err(Error::TooLarge);
    }
    let identity = reader.identity();
    reader.open()?;
    let result = if reader.identity() != identity {
        Err(Error::Changed)
    } else {
        reader.unicode(limit).and_then(|text| {
            // Delayed rendering can advance sequence while this same owner holds the lock.
            if reader.identity().0 != identity.0 {
                Err(Error::Changed)
            } else {
                Ok(text)
            }
        })
    };
    let closed = reader.close();
    result.and_then(|text| closed.map(|()| text))
}
pub fn decode(units: &[u16], limit: usize) -> Result<String, Error> {
    if limit > crate::clipboard::read::MAX_PASTE_BYTES {
        return Err(Error::TooLarge);
    }
    let end = units
        .iter()
        .take(limit + 1)
        .position(|&unit| unit == 0)
        .ok_or(if units.len() > limit {
            Error::TooLarge
        } else {
            Error::InvalidText
        })?;
    let length =
        char::decode_utf16(units[..end].iter().copied()).try_fold(0usize, |size, value| {
            let size = size + value.map_err(|_| Error::InvalidText)?.len_utf8();
            if size > limit {
                Err(Error::TooLarge)
            } else {
                Ok(size)
            }
        })?;
    let mut text = String::new();
    text.try_reserve_exact(length).map_err(|_| Error::Failed)?;
    for value in char::decode_utf16(units[..end].iter().copied()) {
        text.push(value.map_err(|_| Error::InvalidText)?);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake {
        units: Vec<u16>,
        opened: bool,
        busy: bool,
        changed: bool,
        owner: usize,
    }
    impl Reader for Fake {
        fn identity(&self) -> (usize, u32) {
            (self.owner, 1)
        }
        fn open(&mut self) -> Result<(), Error> {
            if self.busy {
                Err(Error::Busy)
            } else {
                self.opened = true;
                Ok(())
            }
        }
        fn unicode(&mut self, limit: usize) -> Result<String, Error> {
            assert!(self.opened);
            if self.changed {
                self.owner += 1;
            }
            decode(&self.units, limit)
        }
        fn close(&mut self) -> Result<(), Error> {
            self.opened = false;
            Ok(())
        }
    }
    #[test]
    fn windows_clipboard_paste_preserves_payload_and_original_tab() {
        let text = " 繁體\t😀e\u{301}\r\n尾\n ";
        let mut fake = Fake {
            units: text.encode_utf16().chain(Some(0)).collect(),
            opened: false,
            busy: false,
            changed: false,
            owner: 1,
        };
        assert_eq!(receive(1024, &mut fake).unwrap(), text);
        assert!(!fake.opened);
        fake.busy = true;
        assert_eq!(receive(1024, &mut fake), Err(Error::Busy));
        fake.busy = false;
        fake.changed = true;
        assert_eq!(receive(1024, &mut fake), Err(Error::Changed));
        assert!(!fake.opened);
        for units in [vec![], vec![65], vec![0xd800, 0], vec![0xdc00, 0]] {
            assert_eq!(decode(&units, 1024), Err(Error::InvalidText));
        }
        assert_eq!(decode(&[0x4e2d, 0], 2), Err(Error::TooLarge));
        assert_eq!(decode(&[65, 65, 65, 0], 2), Err(Error::TooLarge));
        assert_eq!(decode(&[0], 1024), Ok(String::new()));
        // Allocation padding after the CF_UNICODETEXT terminator is not text.
        assert_eq!(decode(&[65, 0, 0xffff], 1024), Ok("A".into()));
    }
}
