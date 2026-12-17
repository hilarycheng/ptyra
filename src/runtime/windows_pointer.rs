//! Windows routing reuses the selection and application mouse controllers.
use super::{Runtime, notice::Notice, selection::Geometry};
use crate::input::pointer::{Event, NativeKind};
pub(super) use crate::input::pointer::{Kind, Routed};
use alacritty_terminal::{grid::Dimensions, term::TermMode};

impl Runtime {
    pub(super) fn cancel_pointer(&mut self) {
        self.tabs.divider_drag = None;
        self.dirty |= self.selection_input.cancel(&mut self.tabs);
        self.mouse.reset();
        self.wheel.reset();
        self.menu = None;
    }
    pub(super) fn pointer_geometry(&self) -> Geometry {
        let layout = self.layout();
        let full = Geometry {
            origin: layout.height,
            size: layout.content,
            cell: (self.raster.cell_width, self.raster.cell_height),
        };
        full.active(&self.tabs)
            .map_or(full, |(geometry, _)| geometry)
    }
    pub(super) fn pointer_event(&mut self, event: Event) {
        if self.close_prompt.is_some()
            || !event.current(&self.window.native_window().keyboard_focus())
            || self.tabs.active() != Some(event.target.tab)
            || self.quit
        {
            return;
        }
        if matches!(event.input.kind, NativeKind::Cancel) {
            self.cancel_pointer();
            self.dirty = true;
            return;
        }
        let Some(layout) = self.presented_bar.as_ref() else {
            return;
        };
        if self
            .window
            .geometry()
            .physical
            .map(|s| (s.width(), s.height()))
            != Some(layout.size)
        {
            return;
        }
        let position =
            crate::input::Point::new(f64::from(event.input.x), f64::from(event.input.y)).unwrap();
        let geometry = self.pointer_geometry();
        let modifiers = event.input.modifiers;
        let kind = match event.input.kind {
            NativeKind::Motion => Kind::Motion,
            NativeKind::Button { button, pressed } => Kind::Button {
                button,
                pressed,
                serial: 0,
            },
            NativeKind::Wheel {
                horizontal,
                delta,
                lines,
            } => {
                let lines = if lines == u32::MAX {
                    self.tabs
                        .get(event.target.tab)
                        .and_then(|t| t.terminal().grid())
                        .map_or(1, |g| g.screen_lines() as u32)
                } else {
                    lines.min(100)
                };
                Kind::Axis {
                    axis: u32::from(horizontal),
                    value: f64::from(delta) / 120.
                        * f64::from(lines)
                        * if horizontal { 10. } else { -10. },
                }
            }
            NativeKind::Cancel => unreachable!(),
        };
        let mut routed = Routed {
            target: event.target,
            position,
            kind,
        };
        if let Some(menu) = self.menu.as_mut() {
            if matches!(routed.kind, Kind::Button { pressed: false, .. })
                && self
                    .mouse
                    .route(
                        &mut self.tabs,
                        &routed,
                        geometry,
                        modifiers,
                        self.focus.target(),
                    )
                    .is_err()
            {
                self.notice = Some(Notice::MouseRejected);
            }
            if let Some(action) = menu.pointer(&routed) {
                self.menu_action(action);
            }
            self.dirty = true;
            return;
        }
        if matches!(
            routed.kind,
            Kind::Button {
                button: 272,
                pressed: true,
                ..
            }
        ) && let Some(id) = layout.tab_at(&self.tabs, layout.size, position)
        {
            self.activate_tab(id);
            return;
        }
        if self
            .paste
            .as_ref()
            .and_then(|paste| paste.prompt_token(&self.window.native_window().keyboard_focus()))
            .is_some()
        {
            return;
        }
        let full = Geometry {
            origin: layout.height,
            size: layout.content,
            cell: geometry.cell,
        };
        if let Some(moved) = full.divider_event(&mut self.tabs, &routed) {
            self.pane_resize |= moved;
            return;
        }
        let Some((geometry, left)) = full.active(&self.tabs) else {
            return;
        };
        if let Kind::Button { pressed: true, .. } | Kind::Axis { .. } = routed.kind
            && position.y() >= f64::from(full.origin)
        {
            let Some(id) = full.hit(&self.tabs, position) else {
                return;
            };
            if id != event.target.tab {
                if let Kind::Axis { axis, value } = routed.kind {
                    self.dirty |= self.wheel.scroll_sibling(&mut self.tabs, id, axis, value);
                } else {
                    self.activate_tab(id);
                }
                return;
            }
        }
        let screen_position = position;
        let Ok(position) = crate::input::Point::new(position.x() - f64::from(left), position.y())
        else {
            return;
        };
        routed.position = position;
        let mode = self
            .tabs
            .get(event.target.tab)
            .and_then(|t| t.terminal().mode())
            .copied()
            .unwrap_or_default();
        let inside = position.x() >= 0.
            && position.x() < f64::from(geometry.size.0)
            && position.y() >= f64::from(geometry.origin)
            && position.y() < f64::from(geometry.origin + geometry.size.1);
        if inside
            && modifiers.ctrl()
            && !modifiers.alt()
            && !modifiers.shift()
            && let NativeKind::Wheel {
                horizontal: false,
                delta,
                ..
            } = event.input.kind
        {
            let steps = self.wheel.zoom(event.target.tab, f64::from(delta) / 120.);
            if steps != 0 {
                self.zoom_font(steps);
            }
            return;
        }
        if inside
            && matches!(
                routed.kind,
                Kind::Button {
                    button: 273,
                    pressed: true,
                    ..
                }
            )
            && (!mode.intersects(TermMode::MOUSE_MODE) || modifiers.shift())
        {
            self.selection_input.cancel(&mut self.tabs);
            self.wheel.reset();
            let menu = super::menu::Menu::new(screen_position, layout.size, self.raster.ui_cell());
            self.cancel_ime();
            self.menu = menu;
            self.dirty = true;
            return;
        }
        match self.mouse.route(
            &mut self.tabs,
            &routed,
            geometry,
            modifiers,
            self.focus.target(),
        ) {
            Ok(false) => {}
            result => {
                self.wheel.reset();
                self.dirty |= self.selection_input.cancel(&mut self.tabs);
                if result.is_err() {
                    self.notice = Some(Notice::MouseRejected);
                    self.dirty = true;
                }
                return;
            }
        }
        if let Kind::Axis { axis, value } = routed.kind {
            if inside
                && let Some(scroll) =
                    self.wheel
                        .input(event.target.tab, mode & !TermMode::MOUSE_MODE, axis, value)
            {
                self.keyboard_scroll(scroll);
            }
            return;
        }
        // Windows has no Primary Selection; a local middle click performs no paste.
        self.dirty |= self
            .selection_input
            .route(&mut self.tabs, &routed, geometry, &self.clock);
        if self.selection_input.error.take().is_some() {
            self.notice = Some(Notice::InputRejected);
            self.dirty = true;
        }
        self.selection_input.take_publication();
    }
}
