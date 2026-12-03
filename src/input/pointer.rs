//! Shared pointer vocabulary; positions are framebuffer pixels.
use super::{FocusTarget, KeyboardFocus, Point};
use crate::keymap::Modifiers;
use std::sync::Arc;

pub(crate) enum Kind {
    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Wayland enter event")
    )]
    Enter,
    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows uses explicit capture cancellation")
    )]
    Leave,
    Motion,
    Button {
        button: u32,
        pressed: bool,
        #[cfg_attr(
            target_os = "windows",
            allow(dead_code, reason = "Wayland input serial")
        )]
        serial: u32,
    },
    Axis {
        axis: u32,
        value: f64,
    },
}
pub(crate) struct Routed {
    pub target: FocusTarget,
    pub position: Point,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeKind {
    Motion,
    Button {
        button: u32,
        pressed: bool,
    },
    Wheel {
        horizontal: bool,
        delta: i16,
        lines: u32,
    },
    Cancel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativePointer {
    pub x: i32,
    pub y: i32,
    pub kind: NativeKind,
    pub modifiers: Modifiers,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub target: FocusTarget,
    epoch: Arc<()>,
    pub input: NativePointer,
}
impl Event {
    pub fn new(focus: &KeyboardFocus, input: NativePointer) -> Option<Self> {
        Some(Self {
            target: focus.target()?,
            epoch: focus.epoch(),
            input,
        })
    }
    pub fn current(&self, focus: &KeyboardFocus) -> bool {
        focus.matches(self.target, &self.epoch)
    }
}
