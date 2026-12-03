//! Windows lifecycle model; native calls stay in the target-specific adapter.
use crate::{TabId, WindowId, input::KeyboardFocus, window::WindowSize};
use std::{collections::VecDeque, io};

#[cfg(target_os = "windows")]
pub mod native;

const MAX_EVENTS: usize = 256;
// Same surface budget as the Linux runtime; no framebuffer is allocated here.
const MAX_PIXELS: u64 = 4 * 1024 * 1024;

#[cfg(any(target_os = "windows", test))]
fn dark_title_bar(light: Option<u32>, high_contrast: Option<bool>) -> bool {
    light == Some(0) && high_contrast == Some(false)
}

#[test]
fn windows_title_bar_theme_respects_system_preferences() {
    for (light, contrast, expected) in [
        (Some(0), Some(false), true),
        (Some(1), Some(false), false),
        (Some(0), Some(true), false),
        (Some(1), Some(true), false),
        (None, Some(false), false),
        (Some(2), Some(false), false),
        (Some(0), None, false),
        (None, None, false),
    ] {
        assert_eq!(dark_title_bar(light, contrast), expected);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    /// None suspends rendering (minimized or either client dimension is zero).
    pub physical: Option<WindowSize>,
    pub dpi: u32,
    pub minimized: bool,
}

impl Geometry {
    fn new(width: u32, height: u32, dpi: u32, minimized: bool) -> io::Result<Self> {
        if !(1..=960).contains(&dpi)
            || width > i32::MAX as u32
            || height > i32::MAX as u32
            || u64::from(width) * u64::from(height) > MAX_PIXELS
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Windows geometry exceeds limits",
            ));
        }
        let physical = if minimized || width == 0 || height == 0 {
            None
        } else {
            Some(WindowSize::new(width, height).map_err(|_| io::ErrorKind::InvalidInput)?)
        };
        Ok(Self {
            physical,
            dpi,
            minimized,
        })
    }

    pub fn logical_size(self) -> Option<(f64, f64)> {
        self.physical.map(|size| {
            (
                f64::from(size.width()) * 96.0 / f64::from(self.dpi),
                f64::from(size.height()) * 96.0 / f64::from(self.dpi),
            )
        })
    }

    pub fn logical_point(self, x: f64, y: f64) -> io::Result<(f64, f64)> {
        let bounds = f64::from(i32::MIN)..=f64::from(i32::MAX);
        if !bounds.contains(&x) || !bounds.contains(&y) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok((
            x * 96.0 / f64::from(self.dpi),
            y * 96.0 / f64::from(self.dpi),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Focus(bool),
    Geometry(Geometry),
    Close,
    Destroyed,
    Wake,
    Input(crate::input::windows::Event),
    Ime(crate::ime::windows::Event),
    ImeRejected,
    Pointer(crate::input::pointer::Event),
    InputReset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowEvent {
    pub window: WindowId,
    pub kind: EventKind,
}

pub enum Message {
    Focus(bool),
    Geometry {
        width: u32,
        height: u32,
        dpi: u32,
        minimized: bool,
    },
    Close,
    Destroyed,
    Input(crate::input::windows::Kind),
    Ime(crate::ime::windows::Event),
    ImeRejected,
    Pointer(crate::input::pointer::NativePointer),
    InputReset,
}

pub struct WindowState {
    window: WindowId,
    tab: TabId,
    focus: KeyboardFocus,
    geometry: Geometry,
    closing: bool,
    destroyed: bool,
    events: VecDeque<WindowEvent>,
}

impl WindowState {
    pub fn new(window: WindowId, tab: TabId) -> Self {
        Self {
            window,
            tab,
            focus: KeyboardFocus::default(),
            geometry: Geometry {
                physical: None,
                dpi: 96,
                minimized: false,
            },
            closing: false,
            destroyed: false,
            events: VecDeque::with_capacity(MAX_EVENTS),
        }
    }

    pub fn keyboard_focus(&self) -> &KeyboardFocus {
        &self.focus
    }
    pub fn geometry(&self) -> Geometry {
        self.geometry
    }
    pub fn pop_event(&mut self) -> Option<WindowEvent> {
        self.events.pop_front()
    }

    pub fn select_tab(&mut self, tab: TabId) {
        if self.tab != tab {
            self.tab = tab;
            if self.focus.target().is_some() {
                self.focus.enter(self.window, tab);
            }
        }
    }

    pub fn apply(&mut self, message: Message) -> io::Result<()> {
        if self.destroyed || (self.closing && !matches!(message, Message::Destroyed)) {
            return Ok(());
        }
        let kind = match message {
            Message::Ime(event) => EventKind::Ime(event),
            Message::ImeRejected => EventKind::ImeRejected,
            Message::Pointer(input) => {
                let Some(event) = crate::input::pointer::Event::new(&self.focus, input) else {
                    return Ok(());
                };
                EventKind::Pointer(event)
            }
            Message::Input(input) => {
                let Some(event) = crate::input::windows::Event::new(&self.focus, input) else {
                    return Ok(());
                };
                EventKind::Input(event)
            }
            Message::InputReset => {
                if self.focus.target().is_some() {
                    self.focus.enter(self.window, self.tab);
                }
                EventKind::InputReset
            }
            Message::Focus(focused) => {
                if focused == self.focus.target().is_some() {
                    return Ok(());
                }
                if focused {
                    self.focus.enter(self.window, self.tab);
                } else {
                    self.focus.clear();
                }
                EventKind::Focus(focused)
            }
            Message::Geometry {
                width,
                height,
                dpi,
                minimized,
            } => {
                let geometry = Geometry::new(width, height, dpi, minimized)?;
                if geometry == self.geometry {
                    return Ok(());
                }
                self.geometry = geometry;
                if minimized {
                    self.focus.clear();
                }
                EventKind::Geometry(geometry)
            }
            Message::Close => {
                self.closing = true;
                self.focus.clear();
                EventKind::Close
            }
            Message::Destroyed => {
                self.destroyed = true;
                self.focus.clear();
                EventKind::Destroyed
            }
        };
        if self.events.len() == MAX_EVENTS {
            self.focus.clear();
            return Err(io::Error::other("Windows event queue exhausted"));
        }
        self.events.push_back(WindowEvent {
            window: self.window,
            kind,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_pointer_routes_selection_tabs_and_mouse_reports() {
        use crate::input::pointer::{NativeKind, NativePointer};
        let mut state = WindowState::new(WindowId(1), TabId(1));
        state.apply(Message::Focus(true)).unwrap();
        state.pop_event();
        state
            .apply(Message::Pointer(NativePointer {
                x: -12,
                y: 80,
                kind: NativeKind::Button {
                    button: 272,
                    pressed: true,
                },
                modifiers: Default::default(),
            }))
            .unwrap();
        let EventKind::Pointer(event) = state.pop_event().unwrap().kind else {
            panic!("pointer missing")
        };
        assert!(event.current(state.keyboard_focus()));
        assert_eq!(event.input.x, -12);
        state.select_tab(TabId(2));
        assert!(!event.current(state.keyboard_focus()));
        state.select_tab(TabId(1));
        assert!(!event.current(state.keyboard_focus()));
        state.apply(Message::Focus(false)).unwrap();
        assert!(!event.current(state.keyboard_focus()));
    }

    #[test]
    fn windows_window_events_preserve_focus_and_geometry() {
        let mut state = WindowState::new(WindowId(8), TabId(3));
        state.apply(Message::Focus(true)).unwrap();
        let pending = state.keyboard_focus().route_key(30, true).unwrap();
        state
            .apply(Message::Geometry {
                width: 800,
                height: 600,
                dpi: 96,
                minimized: false,
            })
            .unwrap();
        state.apply(Message::Focus(false)).unwrap();
        assert!(state.keyboard_focus().target().is_none());
        state.apply(Message::Focus(true)).unwrap();
        assert!(
            !state
                .keyboard_focus()
                .matches(pending.target, &pending.focus_epoch)
        );
        state
            .apply(Message::Geometry {
                width: 1200,
                height: 900,
                dpi: 144,
                minimized: false,
            })
            .unwrap();
        let geometry = state.geometry();
        assert_eq!(
            geometry.physical.unwrap(),
            WindowSize::new(1200, 900).unwrap()
        );
        assert_eq!(geometry.logical_size(), Some((800.0, 600.0)));
        assert_eq!(
            geometry.logical_point(150.0, -75.0).unwrap(),
            (100.0, -50.0)
        );
        assert!(geometry.logical_point(f64::NAN, 0.0).is_err());
        state
            .apply(Message::Geometry {
                width: 0,
                height: 0,
                dpi: 144,
                minimized: true,
            })
            .unwrap();
        assert_eq!(state.geometry().physical, None);
        assert!(state.keyboard_focus().target().is_none());
        state
            .apply(Message::Geometry {
                width: 1000,
                height: 750,
                dpi: 120,
                minimized: false,
            })
            .unwrap();
        assert_eq!(state.geometry().logical_size(), Some((800.0, 600.0)));
        assert!(
            state
                .apply(Message::Geometry {
                    width: u32::MAX,
                    height: 2,
                    dpi: 96,
                    minimized: false
                })
                .is_err()
        );
        assert_eq!(state.geometry().dpi, 120);
        assert!(
            state
                .apply(Message::Geometry {
                    width: 1,
                    height: 1,
                    dpi: 0,
                    minimized: false
                })
                .is_err()
        );
        state.apply(Message::Close).unwrap();
        state.apply(Message::Close).unwrap();
        state.apply(Message::Focus(true)).unwrap();
        assert!(state.keyboard_focus().target().is_none());
        state.apply(Message::Destroyed).unwrap();
        state.apply(Message::Destroyed).unwrap();
        let events: Vec<_> = std::iter::from_fn(|| state.pop_event()).collect();
        assert!(events.iter().all(|event| event.window == WindowId(8)));
        for event in &events {
            assert_eq!(
                crate::reduce(&crate::AppEvent::WindowsWindow(event.clone())),
                crate::AppEffect::Route(crate::EventSource::WindowsWindow)
            );
        }
        assert!(matches!(events[0].kind, EventKind::Focus(true)));
        assert!(matches!(events[1].kind, EventKind::Geometry(_)));
        assert!(matches!(events[2].kind, EventKind::Focus(false)));
        assert!(matches!(events[3].kind, EventKind::Focus(true)));
        assert_eq!(
            events.iter().filter(|e| e.kind == EventKind::Close).count(),
            1
        );
        assert_eq!(events.last().unwrap().kind, EventKind::Destroyed);

        let mut bounds = WindowState::new(WindowId(2), TabId(1));
        bounds
            .apply(Message::Geometry {
                width: 0,
                height: 600,
                dpi: 120,
                minimized: false,
            })
            .unwrap();
        assert_eq!(bounds.geometry().physical, None);
        bounds
            .apply(Message::Geometry {
                width: 2048,
                height: 2048,
                dpi: 96,
                minimized: false,
            })
            .unwrap();
        assert!(
            bounds
                .apply(Message::Geometry {
                    width: 2049,
                    height: 2048,
                    dpi: 96,
                    minimized: false
                })
                .is_err()
        );
        bounds.apply(Message::Focus(true)).unwrap();
        let old_tab = bounds.keyboard_focus().route_key(30, true).unwrap();
        bounds.select_tab(TabId(2));
        assert!(
            !bounds
                .keyboard_focus()
                .matches(old_tab.target, &old_tab.focus_epoch)
        );
        assert_eq!(bounds.keyboard_focus().target().unwrap().tab, TabId(2));

        let mut flood = WindowState::new(WindowId(1), TabId(1));
        for i in 0..MAX_EVENTS {
            flood.apply(Message::Focus(i % 2 == 0)).unwrap();
        }
        assert!(flood.apply(Message::Close).is_err());
        assert!(flood.keyboard_focus().target().is_none());
        assert_eq!(flood.events.len(), MAX_EVENTS);
    }
}
