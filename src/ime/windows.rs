//! Windows composition ownership; no native calls or Wayland transaction serials.
use super::{ImePreedit, MAX_IME_TEXT_BYTES};
use crate::{
    TabId,
    input::{FocusTarget, KeyboardFocus},
};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub fn decode(units: &[u16]) -> io::Result<String> {
    if units.len() > MAX_IME_TEXT_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let text = String::from_utf16(units).map_err(|_| io::ErrorKind::InvalidData)?;
    if text.len() > MAX_IME_TEXT_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(text)
}

pub fn preedit(units: &[u16], cursor: i32) -> io::Result<ImePreedit> {
    let prefix = units
        .get(..usize::try_from(cursor).map_err(|_| io::ErrorKind::InvalidData)?)
        .ok_or(io::ErrorKind::InvalidData)?;
    let cursor = decode(prefix)?.len() as i32;
    Ok(ImePreedit {
        text: decode(units)?,
        cursor_begin: cursor,
        cursor_end: cursor,
    })
}

#[derive(Clone)]
pub struct Event {
    target: FocusTarget,
    epoch: Arc<()>,
    sequence: u64,
    preedit: ImePreedit,
    commit: String,
    valid: Arc<AtomicBool>,
}
impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        self.sequence == other.sequence && Arc::ptr_eq(&self.valid, &other.valid)
    }
}
impl Eq for Event {}
impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImeEvent")
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}
impl Event {
    fn current(&self, focus: &KeyboardFocus) -> bool {
        self.valid.load(Ordering::Relaxed) && focus.matches(self.target, &self.epoch)
    }
}

#[derive(Default)]
pub struct Source {
    owner: Option<(FocusTarget, Arc<()>)>,
    sequence: u64,
    result_ready: bool,
    valid: Arc<AtomicBool>,
}
impl Source {
    pub fn active(&self) -> bool {
        self.owner.is_some()
    }

    pub fn start(&mut self, focus: &KeyboardFocus) -> Option<Event> {
        if self.active() {
            self.cancel();
        }
        // Keep completed, queued events cancellable until the next explicit cancellation.
        if !self.valid.load(Ordering::Relaxed) {
            self.valid = Arc::new(AtomicBool::new(true));
        }
        self.owner = focus.target().map(|target| (target, focus.epoch()));
        self.result_ready = true;
        self.event(ImePreedit::default(), String::new())
    }

    fn event(&mut self, preedit: ImePreedit, commit: String) -> Option<Event> {
        let (target, epoch) = self.owner.as_ref()?;
        self.sequence = self.sequence.checked_add(1)?;
        Some(Event {
            target: *target,
            epoch: epoch.clone(),
            sequence: self.sequence,
            preedit,
            commit,
            valid: self.valid.clone(),
        })
    }

    pub fn update(
        &mut self,
        focus: &KeyboardFocus,
        preedit: Option<ImePreedit>,
        result: Option<String>,
    ) -> io::Result<Option<Event>> {
        if !self
            .owner
            .as_ref()
            .is_some_and(|(target, epoch)| focus.matches(*target, epoch))
        {
            return Ok(None);
        }
        if let Some(preedit) = &preedit {
            preedit.validate().map_err(|_| io::ErrorKind::InvalidData)?;
        }
        if result
            .as_ref()
            .is_some_and(|text| text.len() > MAX_IME_TEXT_BYTES)
        {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let has_result = result.is_some();
        let commit = if self.result_ready {
            result.unwrap_or_default()
        } else {
            String::new()
        };
        if has_result {
            self.result_ready = false;
        }
        if preedit.as_ref().is_some_and(|p| !p.text.is_empty()) {
            self.result_ready = true;
        }
        if preedit.is_none() && commit.is_empty() {
            return Ok(None);
        }
        Ok(self.event(preedit.unwrap_or_default(), commit))
    }

    pub fn end(&mut self) -> Option<Event> {
        let event = self.event(ImePreedit::default(), String::new());
        self.owner = None;
        self.result_ready = false;
        event
    }

    pub fn cancel(&mut self) {
        self.valid.store(false, Ordering::Relaxed);
        self.owner = None;
        self.result_ready = false;
    }
}

#[derive(Default)]
pub struct State {
    sequence: u64,
    last: Option<Event>,
}
impl State {
    pub fn apply(&mut self, mut event: Event, focus: &KeyboardFocus) -> Option<(TabId, String)> {
        if event.sequence <= self.sequence || !event.current(focus) {
            return None;
        }
        self.sequence = event.sequence;
        let commit = std::mem::take(&mut event.commit);
        let target = event.target.tab;
        self.last = Some(event);
        Some((target, commit))
    }

    pub fn preedit(&self, focus: &KeyboardFocus) -> Option<&ImePreedit> {
        self.last
            .as_ref()
            .filter(|event| event.current(focus))
            .map(|event| &event.preedit)
    }

    pub fn clear(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TabId, WindowId};

    #[test]
    fn windows_ime_commits_once_to_matching_focus_epoch() {
        let mut focus = KeyboardFocus::default();
        focus.enter(WindowId(1), TabId(1));
        let mut source = Source::default();
        let mut state = State::default();
        let start = source.start(&focus).unwrap();
        assert!(state.apply(start, &focus).unwrap().1.is_empty());
        let units: Vec<_> = "中𠀀文".encode_utf16().collect();
        let composing = preedit(&units, 3).unwrap();
        assert_eq!(composing.cursor_begin, 7);
        let update = source
            .update(&focus, Some(composing), None)
            .unwrap()
            .unwrap();
        assert!(state.apply(update, &focus).unwrap().1.is_empty());
        assert_eq!(state.preedit(&focus).unwrap().text, "中𠀀文");
        let result = source
            .update(&focus, None, Some(decode(&units).unwrap()))
            .unwrap()
            .unwrap();
        let duplicate = result.clone();
        let (tab, bytes) = state.apply(result, &focus).unwrap();
        assert_eq!((tab, bytes.as_str()), (TabId(1), "中𠀀文"));
        assert!(state.apply(duplicate, &focus).is_none());
        assert!(
            source
                .update(&focus, None, Some("中𠀀文".into()))
                .unwrap()
                .is_none()
        );
        let end = source.end().unwrap();
        assert!(state.apply(end, &focus).unwrap().1.is_empty());
        assert!(state.preedit(&focus).unwrap().text.is_empty());

        // A later composition may legitimately commit the same text again.
        state.apply(source.start(&focus).unwrap(), &focus);
        let result = source
            .update(&focus, None, Some("中𠀀文".into()))
            .unwrap()
            .unwrap();
        assert_eq!(state.apply(result, &focus).unwrap().1, "中𠀀文");
        state.apply(source.end().unwrap(), &focus);
        let queued_start = source.start(&focus).unwrap();
        let queued_result = source
            .update(&focus, None, Some("先提交".into()))
            .unwrap()
            .unwrap();
        let queued_end = source.end().unwrap();
        let next_start = source.start(&focus).unwrap();
        state.apply(queued_start, &focus);
        assert_eq!(state.apply(queued_result, &focus).unwrap().1, "先提交");
        state.apply(queued_end, &focus);
        state.apply(next_start, &focus);
        let cancelled = source
            .update(&focus, None, Some("同 focus 取消".into()))
            .unwrap()
            .unwrap();
        source.cancel();
        assert!(state.apply(cancelled, &focus).is_none());
        source.start(&focus).unwrap();
        let finished = source
            .update(&focus, None, Some("已排隊".into()))
            .unwrap()
            .unwrap();
        source.end();
        source.start(&focus).unwrap();
        source.cancel();
        assert!(
            state.apply(finished, &focus).is_none(),
            "cancel must cover earlier queued compositions too"
        );
        for transition in 0..3 {
            state.apply(source.start(&focus).unwrap(), &focus);
            let stale = source
                .update(&focus, None, Some("不得誤送".into()))
                .unwrap()
                .unwrap();
            if transition == 0 {
                focus.enter(WindowId(1), TabId(2));
            } else {
                focus.clear();
            }
            focus.enter(WindowId(1), TabId(1));
            assert!(state.apply(stale, &focus).is_none());
            assert!(state.preedit(&focus).is_none());
            assert!(
                source
                    .update(&focus, None, Some("舊事件".into()))
                    .unwrap()
                    .is_none()
            );
            source.cancel();
        }
        state.apply(source.start(&focus).unwrap(), &focus);
        state.apply(source.end().unwrap(), &focus);
        assert!(
            source
                .update(&focus, None, Some("取消".into()))
                .unwrap()
                .is_none()
        );
        assert!(
            preedit(&units, 2).is_err(),
            "cursor cannot split surrogate pair"
        );
        assert!(decode(&[0xd800]).is_err());
        assert!(decode(&[0xdc00]).is_err());
        assert!(decode(&vec![0x4e2d; MAX_IME_TEXT_BYTES]).is_err());
        assert!(preedit(&units, -1).is_err());
        assert!(preedit(&units, 5).is_err());

        use crate::{
            ime::key::KeyOwner,
            input::windows::{Event as KeyEvent, Key, Keyboard, Kind, Output},
            keymap::KeyState,
        };
        let mut keyboard = Keyboard::new(Default::default());
        let encoder = crate::kitty::encode::KeyEncoder {
            flags: crate::kitty::KeyboardFlags::REPORT_EVENT_TYPES,
            application_cursor: false,
            application_keypad: false,
        };
        for (key_state, owner) in [
            (KeyState::Pressed, KeyOwner::Ime),
            (KeyState::Repeated, KeyOwner::Terminal),
            (KeyState::Released, KeyOwner::Terminal),
        ] {
            let key = Key {
                code: 28,
                symbol: 0xff0d,
                base: 0xff0d,
                modifiers: Default::default(),
                num_lock: false,
                state: key_state,
                repeats: 1,
                text: Some(vec![13]),
                owner,
            };
            let event = KeyEvent::new(&focus, Kind::Key(key)).unwrap();
            assert!(matches!(
                keyboard.route(event, &focus, false, &encoder).unwrap(),
                Output::None
            ));
        }
        let text = KeyEvent::new(
            &focus,
            Kind::Text {
                unit: 0x4e2d,
                repeats: 1,
                alt: false,
                owner: KeyOwner::Ime,
            },
        )
        .unwrap();
        assert!(matches!(
            keyboard.route(text, &focus, false, &encoder).unwrap(),
            Output::None
        ));
    }
}
