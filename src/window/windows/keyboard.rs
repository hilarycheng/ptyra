//! Win32 translation is performed once here; TranslateMessage must not translate these keys again.
use crate::{
    ime::key::KeyOwner,
    input::windows::{Key, MAX_TEXT_UNITS},
    keymap::{KeyState, Modifiers},
};
use kbvm::{Keysym, ModifierMask as M};
use std::io;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub(super) fn read(
    vk: usize,
    lp: isize,
    pressed: bool,
    ime: bool,
) -> io::Result<(Key, Option<bool>, HKL)> {
    if vk > 255 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut state = [0; 256];
    // SAFETY: fixed-size writable keyboard-state buffer; this UI thread owns translation.
    if unsafe { GetKeyboardState(state.as_mut_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let layout = unsafe { GetKeyboardLayout(0) };
    let (key, dead) = translate(vk as u32, lp as u32, pressed, ime, &state, layout)?;
    Ok((key, dead, layout))
}

fn unicode(
    vk: u32,
    scan: u32,
    state: &[u8; 256],
    layout: HKL,
    flags: u32,
) -> io::Result<(Vec<u16>, bool)> {
    let mut text = [0; MAX_TEXT_UNITS + 1];
    // SAFETY: bounded stack buffers, thread layout handle, no retained pointers. Flag 4 previews without changing dead-key state.
    let count = unsafe {
        ToUnicodeEx(
            vk,
            scan,
            state.as_ptr(),
            text.as_mut_ptr(),
            text.len() as i32,
            flags,
            layout,
        )
    };
    let length = count.unsigned_abs() as usize;
    if length > MAX_TEXT_UNITS {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((text[..length].to_vec(), count < 0))
}

fn symbol(text: &[u16]) -> Option<u32> {
    let text = String::from_utf16(text).ok()?;
    let ch = text.chars().next_back().filter(|ch| !ch.is_control())?;
    Some(keysym(ch))
}

fn keysym(ch: char) -> u32 {
    if ch as u32 <= 0xff {
        ch as u32
    } else {
        0x0100_0000 | ch as u32
    }
}

fn translate(
    vk: u32,
    lp: u32,
    pressed: bool,
    ime: bool,
    state: &[u8; 256],
    layout: HKL,
) -> io::Result<(Key, Option<bool>)> {
    let down = |key: u16| state[usize::from(key)] & 0x80 != 0;
    let altgr = down(VK_RMENU) && down(VK_CONTROL) && !down(VK_LMENU);
    let modifiers = Modifiers {
        depressed: (u32::from(down(VK_SHIFT)) * M::SHIFT.0)
            | (u32::from(down(VK_CONTROL) && !altgr) * M::CONTROL.0)
            | (u32::from(down(VK_MENU) && !altgr) * M::ALT.0)
            | (u32::from(down(VK_LWIN) || down(VK_RWIN)) * M::SUPER.0),
        locked: u32::from(state[usize::from(VK_CAPITAL)] & 1 != 0) * M::LOCK.0,
        ..Default::default()
    };
    let extended = lp & (1 << 24) != 0;
    let scan = (lp >> 16) & 0xff;
    let code = if scan == 0 {
        512 + vk
    } else {
        scan | u32::from(extended) << 8
    };
    let key_state = if !pressed {
        KeyState::Released
    } else if lp & (1 << 30) != 0 {
        KeyState::Repeated
    } else {
        KeyState::Pressed
    };
    let owner = if ime || vk == u32::from(VK_PROCESSKEY) {
        KeyOwner::Ime
    } else {
        KeyOwner::Terminal
    };
    let functional = functional(vk, extended);
    let mut preview = *state;
    if !altgr {
        for modifier in [
            VK_CONTROL,
            VK_LCONTROL,
            VK_RCONTROL,
            VK_MENU,
            VK_LMENU,
            VK_RMENU,
        ] {
            preview[usize::from(modifier)] = 0;
        }
    }
    let current = if owner == KeyOwner::Ime {
        None
    } else if let Some(symbol) = functional {
        Some(symbol)
    } else {
        symbol(&unicode(vk, scan, &preview, layout, 4)?.0)
    };
    for modifier in [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CAPITAL] {
        preview[usize::from(modifier)] = 0;
    }
    let base = if let Some(symbol) = functional {
        symbol
    } else if owner == KeyOwner::Ime {
        0
    } else if (0x41..=0x5a).contains(&vk) {
        // Windows virtual letters retain Ctrl+C and configured shortcuts on non-Latin layouts.
        vk + 32
    } else {
        symbol(&unicode(vk, scan, &preview, layout, 4)?.0)
            .map(|s| Keysym(s).to_lowercase().0)
            .unwrap_or(0)
    };
    let mut dead = None;
    let text = if functional.is_none()
        && !modifiers.ctrl()
        && !modifiers.alt()
        && modifiers.effective() & M::SUPER.0 == 0
    {
        if pressed && owner == KeyOwner::Terminal {
            let (text, pending) = unicode(vk, scan, state, layout, 0)?;
            dead = if pending {
                Some(true)
            } else if !text.is_empty() {
                Some(false)
            } else {
                None
            };
            Some(if pending { vec![] } else { text })
        } else {
            Some(vec![])
        }
    } else {
        None
    };
    Ok((
        Key {
            code,
            symbol: current.unwrap_or(base),
            base,
            modifiers,
            num_lock: state[usize::from(VK_NUMLOCK)] & 1 != 0,
            state: key_state,
            repeats: (lp as u16).max(1),
            text,
            owner,
        },
        dead,
    ))
}

pub(super) fn clear_dead(layout: HKL) {
    // A pending accent belongs to the old focus/Tab. Only this UI thread's translator state is drained.
    for _ in 0..4 {
        if unicode(u32::from(VK_SPACE), 0, &[0; 256], layout, 0).is_ok_and(|(_, dead)| !dead) {
            break;
        }
    }
}

fn functional(vk: u32, extended: bool) -> Option<u32> {
    Some(match vk as u16 {
        VK_BACK => 0xff08,
        VK_TAB => 0xff09,
        VK_RETURN => {
            if extended {
                0xff8d
            } else {
                0xff0d
            }
        }
        VK_ESCAPE => 0xff1b,
        VK_PAUSE => 0xff13,
        VK_SNAPSHOT => 0xff61,
        VK_INSERT => {
            if extended {
                0xff63
            } else {
                0xff9e
            }
        }
        VK_DELETE => {
            if extended {
                0xffff
            } else {
                0xff9f
            }
        }
        VK_HOME => {
            if extended {
                0xff50
            } else {
                0xff95
            }
        }
        VK_END => {
            if extended {
                0xff57
            } else {
                0xff9c
            }
        }
        VK_LEFT => {
            if extended {
                0xff51
            } else {
                0xff96
            }
        }
        VK_UP => {
            if extended {
                0xff52
            } else {
                0xff97
            }
        }
        VK_RIGHT => {
            if extended {
                0xff53
            } else {
                0xff98
            }
        }
        VK_DOWN => {
            if extended {
                0xff54
            } else {
                0xff99
            }
        }
        VK_PRIOR => {
            if extended {
                0xff55
            } else {
                0xff9a
            }
        }
        VK_NEXT => {
            if extended {
                0xff56
            } else {
                0xff9b
            }
        }
        VK_CLEAR => 0xff9d,
        VK_MULTIPLY => 0xffaa,
        VK_ADD => 0xffab,
        VK_SEPARATOR => 0xffac,
        VK_SUBTRACT => 0xffad,
        VK_DECIMAL => 0xffae,
        VK_DIVIDE => 0xffaf,
        VK_NUMPAD0..=VK_NUMPAD9 => 0xffb0 + vk - u32::from(VK_NUMPAD0),
        VK_F1..=VK_F24 => 0xffbe + vk - u32::from(VK_F1),
        VK_SHIFT | VK_LSHIFT => 0xffe1,
        VK_RSHIFT => 0xffe2,
        VK_CONTROL | VK_LCONTROL => 0xffe3,
        VK_RCONTROL => 0xffe4,
        VK_MENU | VK_LMENU => 0xffe9,
        VK_RMENU => 0xffea,
        VK_LWIN => 0xffeb,
        VK_RWIN => 0xffec,
        VK_CAPITAL => 0xffe5,
        VK_NUMLOCK => 0xff7f,
        VK_SCROLL => 0xff14,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keyboard_native_altgr_and_physical_keys() {
        // SAFETY: read-only thread layout lookup; previews never change keyboard state.
        let layout = unsafe { GetKeyboardLayout(0) };
        let mut state = [0u8; 256];
        state[VK_CONTROL as usize] = 0x80;
        state[VK_MENU as usize] = 0x80;
        state[VK_RMENU as usize] = 0x80;
        let (altgr, _) = translate(
            u32::from(VK_RMENU),
            1 | (1 << 24),
            true,
            false,
            &state,
            layout,
        )
        .unwrap();
        assert!(!altgr.modifiers.ctrl() && !altgr.modifiers.alt());
        state[VK_RMENU as usize] = 0;
        state[VK_LMENU as usize] = 0x80;
        let (shortcut, _) = translate(u32::from(VK_LMENU), 1, true, false, &state, layout).unwrap();
        assert!(shortcut.modifiers.ctrl() && shortcut.modifiers.alt());
        let (arrow, _) = translate(
            u32::from(VK_LEFT),
            1 | (1 << 24),
            true,
            false,
            &[0; 256],
            layout,
        )
        .unwrap();
        assert_eq!(arrow.symbol, 0xff51);
        let (keypad, _) = translate(u32::from(VK_LEFT), 1, true, false, &[0; 256], layout).unwrap();
        assert_eq!(keypad.symbol, 0xff96);
        let (ime, _) = translate(u32::from(VK_PROCESSKEY), 1, true, false, &state, layout).unwrap();
        assert!(ime.owner == KeyOwner::Ime);
        assert!(ime.text.as_ref().is_none_or(Vec::is_empty));
    }
}
