//! Windows input ownership; native layout/UTF-16 translation stays in the Win32 adapter.
use super::{FocusTarget, KeyboardFocus};
use crate::{
    config::bindings::{BindingAction, Bindings},
    ime::key::KeyOwner,
    keymap::{KeyState, Modifiers, TranslatedKey},
    kitty::encode::{KeyEncoder, encode_key},
};
use std::{collections::HashSet, io, sync::Arc};

const MAX_REPEAT: u16 = 256;
pub(crate) const MAX_TEXT_UNITS: usize = 16;

#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    pub code: u32,
    pub symbol: u32,
    pub base: u32,
    pub modifiers: Modifiers,
    pub num_lock: bool,
    pub state: KeyState,
    pub repeats: u16,
    /// Some means the native translator owns text, including an empty dead-key result.
    pub text: Option<Vec<u16>>,
    pub owner: KeyOwner,
}

impl Key {
    fn action(&self, bindings: &Bindings) -> Option<BindingAction> {
        use kbvm::ModifierMask as M;
        // 先按實際按鍵檢查設定。數字鍵盤只喺快捷鍵比對時沿用主鍵區別名。
        let ime = bindings.get(BindingAction::ImeToggle);
        if ime.matches(self.modifiers, self.symbol) || ime.matches(self.modifiers, self.base) {
            return None;
        }
        if let Some(action) = bindings.action(self.modifiers, &[self.symbol], &[self.base]) {
            return Some(action);
        }
        let alias = match self.symbol {
            0xff95 => 0xff50,
            0xff9c => 0xff57,
            0xff9a => 0xff55,
            0xff9b => 0xff56,
            0xff9e | 0xff63 => 0xff63,
            _ => return None,
        };
        if alias != self.symbol
            && let Some(action) = bindings.action(self.modifiers, &[alias], &[])
        {
            return Some(action);
        }
        if alias != 0xff63 || ime.matches(self.modifiers, alias) {
            return None;
        }
        let mask = M::CONTROL.0 | M::SHIFT.0 | M::ALT.0 | M::SUPER.0;
        match self.modifiers.effective() & mask {
            m if m == M::CONTROL.0 => Some(BindingAction::Copy),
            m if m == M::SHIFT.0 => Some(BindingAction::Paste),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Kind {
    Key(Key),
    Text {
        unit: u16,
        repeats: u16,
        alt: bool,
        owner: KeyOwner,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub struct Event {
    pub target: FocusTarget,
    epoch: Arc<()>,
    kind: Kind,
}

impl Event {
    // MSYS2 Fish 主畫面可能將 CSI u 當文字插入。只改單獨 Ctrl
    // 配英文字母或退格嘅編碼，保留協議狀態同其他修飾鍵組合。
    #[cfg(any(windows, test))]
    pub(crate) fn ctrl_flags(
        &self,
        flags: crate::kitty::KeyboardFlags,
        fish_main_screen: bool,
    ) -> crate::kitty::KeyboardFlags {
        use kbvm::ModifierMask as M;
        if fish_main_screen
            && let Kind::Key(key) = &self.kind
            && key.modifiers.effective() & (M::CONTROL.0 | M::ALT.0 | M::SHIFT.0 | M::SUPER.0)
                == M::CONTROL.0
            && matches!(key.base, 0x61..=0x7a | 0xff08)
        {
            return crate::kitty::KeyboardFlags::empty();
        }
        flags
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn current(&self, focus: &KeyboardFocus) -> bool {
        focus.matches(self.target, &self.epoch)
    }
    #[cfg(target_os = "windows")]
    pub(crate) fn key(&self) -> Option<&Key> {
        if let Kind::Key(key) = &self.kind {
            Some(key)
        } else {
            None
        }
    }

    pub fn new(focus: &KeyboardFocus, kind: Kind) -> Option<Self> {
        Some(Self {
            target: focus.target()?,
            epoch: focus.epoch(),
            kind,
        })
    }
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Input")
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

pub enum Output {
    None,
    Action(BindingAction),
    Bytes(Vec<u8>),
}

pub struct Keyboard {
    bindings: Bindings,
    context: Option<(FocusTarget, Arc<()>)>,
    held: HashSet<u32>,
    consumed: HashSet<u32>,
    surrogate: Option<(u16, u16, bool)>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

impl Keyboard {
    pub fn new(bindings: Bindings) -> Self {
        Self {
            bindings,
            context: None,
            held: HashSet::new(),
            consumed: HashSet::new(),
            surrogate: None,
        }
    }

    pub fn clear(&mut self) {
        self.context = None;
        self.held.clear();
        self.consumed.clear();
        self.surrogate = None;
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn fresh_press(&self, event: &Event, focus: &KeyboardFocus) -> bool {
        event.current(focus)
            && event.key().is_some_and(|key| {
                key.state == KeyState::Pressed
                    && key.repeats == 1
                    && key.owner != KeyOwner::Ime
                    && !self.held.contains(&key.code)
            })
    }

    /// blocked is the UI ownership gate for a menu or paste confirmation.
    pub fn route(
        &mut self,
        event: Event,
        focus: &KeyboardFocus,
        blocked: bool,
        encoder: &KeyEncoder,
    ) -> io::Result<Output> {
        if !focus.matches(event.target, &event.epoch) {
            return Ok(Output::None);
        }
        if self.context.as_ref().is_none_or(|(target, epoch)| {
            *target != event.target || !Arc::ptr_eq(epoch, &event.epoch)
        }) {
            self.clear();
            self.context = Some((event.target, event.epoch.clone()));
        }
        match event.kind {
            Kind::Key(mut key) => {
                self.surrogate = None;
                if key.code >= 1024
                    || !(1..=MAX_REPEAT).contains(&key.repeats)
                    || key
                        .text
                        .as_ref()
                        .is_some_and(|text| text.len() > MAX_TEXT_UNITS)
                {
                    return Err(invalid());
                }
                match key.state {
                    KeyState::Pressed => {
                        if !self.held.insert(key.code) {
                            key.state = KeyState::Repeated;
                        }
                    }
                    KeyState::Repeated if !self.held.contains(&key.code) => {
                        return Ok(Output::None);
                    }
                    KeyState::Released => {
                        if !self.held.remove(&key.code) {
                            return Ok(Output::None);
                        }
                        if self.consumed.remove(&key.code) {
                            return Ok(Output::None);
                        }
                    }
                    _ => {}
                }
                if blocked || key.owner == KeyOwner::Ime {
                    if key.state != KeyState::Released {
                        self.consumed.insert(key.code);
                    }
                    return Ok(Output::None);
                }
                if self.consumed.contains(&key.code) {
                    return Ok(Output::None);
                }
                if key.state == KeyState::Pressed
                    && let Some(action) = key.action(&self.bindings)
                {
                    self.consumed.insert(key.code);
                    return Ok(Output::Action(action));
                }
                if let Some(text) = key.text {
                    if key.state == KeyState::Released {
                        return Ok(Output::None);
                    }
                    let text = String::from_utf16(&text).map_err(|_| invalid())?;
                    return Ok(output(text.into_bytes().repeat(usize::from(key.repeats))));
                }
                let mut translated = TranslatedKey {
                    target: event.target,
                    physical_code: key.code,
                    keysyms: vec![key.symbol],
                    unshifted_keysyms: vec![key.base],
                    modifiers: key.modifiers,
                    num_lock: key.num_lock,
                    hyper: false,
                    meta: false,
                    state: key.state,
                    repeatable: false,
                    // Native focus/layout invalidation replaces the XKB epoch gate.
                    focus_epoch: event.epoch.clone(),
                    keymap_epoch: event.epoch,
                };
                let mut bytes = Vec::new();
                for _ in 0..key.repeats {
                    match encode_key(
                        &translated,
                        encoder.flags,
                        encoder.application_cursor,
                        encoder.application_keypad,
                    ) {
                        Ok(encoded) => bytes.extend(encoded),
                        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                            return Ok(Output::None);
                        }
                        Err(_) => return Err(invalid()),
                    }
                    if translated.state == KeyState::Pressed {
                        translated.state = KeyState::Repeated;
                    }
                }
                Ok(output(bytes))
            }
            Kind::Text {
                unit,
                repeats,
                alt,
                owner,
            } => {
                if blocked || owner == KeyOwner::Ime {
                    self.surrogate = None;
                    return Ok(Output::None);
                }
                if !(1..=MAX_REPEAT).contains(&repeats) {
                    self.surrogate = None;
                    return Err(invalid());
                }
                let pending = self.surrogate.take();
                let scalar = match (pending, unit) {
                    (None, 0xd800..=0xdbff) => {
                        self.surrogate = Some((unit, repeats, alt));
                        return Ok(Output::None);
                    }
                    (Some((high, count, prefix)), 0xdc00..=0xdfff)
                        if count == repeats && prefix == alt =>
                    {
                        0x10000 + ((u32::from(high) - 0xd800) << 10) + u32::from(unit) - 0xdc00
                    }
                    (None, 0xdc00..=0xdfff) | (Some(_), _) => return Err(invalid()),
                    (None, unit) => u32::from(unit),
                };
                let mut bytes = char::from_u32(scalar)
                    .ok_or_else(invalid)?
                    .to_string()
                    .into_bytes();
                if alt {
                    bytes.insert(0, 0x1b);
                }
                Ok(output(bytes.repeat(usize::from(repeats))))
            }
        }
    }
}

fn output(bytes: Vec<u8>) -> Output {
    if bytes.is_empty() {
        Output::None
    } else {
        Output::Bytes(bytes)
    }
}
