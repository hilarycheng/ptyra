//! Shared, bounded tab-strip geometry. Paging always includes the active Tab.
use super::{Result, raster::Raster};
use crate::{
    TabId,
    tabs::{TabPty, TabRegistry},
    terminal::Terminal,
};

pub(super) struct Item {
    pub tab: TabId,
    pub column: usize,
    pub columns: usize,
}
pub(super) struct Layout {
    pub height: u32,
    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows tab hit input is TASK-235")
    )]
    pub size: (u32, u32),
    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows tab hit input is TASK-235")
    )]
    cell_width: u32,
    pub content: (u32, u32),
    pub columns: u16,
    pub items: Vec<Item>,
}
impl Layout {
    pub fn new<P: TabPty>(
        tabs: &TabRegistry<P>,
        size: (u32, u32),
        cell: (u32, u32),
        scale: u32,
    ) -> Self {
        let height = (cell.1 + 8 * scale).min(size.1.saturating_sub(1));
        let columns = (size.0 / cell.0.max(1)).clamp(2, 1024) as u16;
        let ids: Vec<_> = tabs.tab_ids().collect();
        let count = (usize::from(columns) / 12).max(1).min(ids.len());
        let mut items = Vec::new();
        let active = ids
            .iter()
            .position(|id| Some(*id) == tabs.active())
            .unwrap_or(0);
        if let Some(page) = active.checked_div(count) {
            let start = page * count;
            let visible = count.min(ids.len() - start);
            let slot = usize::from(columns) / visible;
            for (index, &tab) in ids[start..start + visible].iter().enumerate() {
                let column = index * slot;
                let width = if index + 1 == visible {
                    usize::from(columns) - column
                } else {
                    slot
                };
                items.push(Item {
                    tab,
                    column,
                    columns: width,
                });
            }
        }
        Self {
            height,
            size,
            cell_width: cell.0.max(1),
            content: (size.0, size.1 - height),
            columns,
            items,
        }
    }
    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows tab hit input is TASK-235")
    )]
    pub fn tab_at<P: TabPty>(
        &self,
        tabs: &TabRegistry<P>,
        size: (u32, u32),
        point: crate::input::Point,
    ) -> Option<TabId> {
        if size != self.size
            || point.x() < 0.0
            || point.y() < 0.0
            || point.x() >= f64::from(size.0)
            || point.y() >= f64::from(self.height)
        {
            return None;
        }
        let column = (point.x() / f64::from(self.cell_width)) as usize;
        let item = self
            .items
            .iter()
            .find(|item| column >= item.column && column < item.column + item.columns)?;
        tabs.get(item.tab).map(|_| item.tab)
    }
    #[cfg(all(test, target_os = "linux"))]
    pub fn draw<P: TabPty>(
        &self,
        tabs: &TabRegistry<P>,
        raster: &mut Raster,
        size: (u32, u32),
        pixels: &mut [u8],
    ) -> Result<()> {
        let strip = self.strip(tabs)?;
        raster.draw(&strip, (size.0, self.height), pixels, false, true)
    }

    pub(super) fn draw_gl<P: TabPty>(
        &self,
        tabs: &TabRegistry<P>,
        raster: &mut Raster,
        width: u32,
        renderer: &mut crate::renderer::opengl::Renderer,
    ) -> Result<()> {
        if self.height == 0 {
            return Ok(());
        }
        raster.draw_gl(
            &self.strip(tabs)?,
            (width, self.height),
            0,
            renderer,
            (false, true),
        )
    }

    fn strip<P: TabPty>(&self, tabs: &TabRegistry<P>) -> Result<Terminal> {
        let mut strip = Terminal::with_scrollback(TabId(0), 1, self.columns, 0)
            .map_err(|_| "tab strip allocation failed")?;
        let mut bytes = String::from("\x1b[?25l");
        for item in &self.items {
            let tab = tabs.get(item.tab).ok_or("tab strip target unavailable")?;
            let color = if tabs.active() == Some(item.tab) {
                "\x1b[37;44m"
            } else {
                "\x1b[37;40m"
            };
            bytes.push_str(&format!(
                "\x1b[1;{}H{color}{}\x1b[1;{}H",
                item.column + 1,
                " ".repeat(item.columns),
                item.column + 1
            ));
            let label = format!(" {} {}", item.tab.0, tab.title());
            let mut used = 0;
            for ch in label.chars().filter(|ch| !ch.is_control()) {
                let width = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                if used + width > item.columns {
                    break;
                }
                bytes.push(ch);
                used += width;
            }
        }
        for chunk in bytes.as_bytes().chunks(crate::terminal::MAX_FEED_BYTES) {
            strip
                .feed(TabId(0), chunk)
                .map_err(|_| "tab strip text rejected")?;
        }
        Ok(strip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake(TabId);
    impl TabPty for Fake {
        fn tab(&self) -> TabId {
            self.0
        }
    }
    #[test]
    fn runtime_scaled_tab_hit_targets_match_logical_positions() {
        let mut tabs = TabRegistry::<Fake>::with_scrollback(0).unwrap();
        for id in [1, 5, 9] {
            tabs.insert(TabId(id), 2, 8).unwrap();
        }
        let base = Layout::new(&tabs, (288, 200), (8, 16), 1);
        let scaled = Layout::new(&tabs, (576, 400), (16, 32), 2);
        assert_eq!(scaled.height, base.height * 2);
        assert_eq!(scaled.content, (base.content.0 * 2, base.content.1 * 2));
        for x in [-0.1, 0., 95.9, 96., 287.9, 288.] {
            let point = crate::input::Point::new(x, 5.).unwrap();
            assert_eq!(
                base.tab_at(&tabs, base.size, point),
                scaled.tab_at(
                    &tabs,
                    scaled.size,
                    crate::input::Point::new(point.x() * 2.0, point.y() * 2.0).unwrap()
                )
            );
        }
    }
    #[test]
    fn runtime_tab_bar_click_selects_exact_tab() {
        use crate::input::Point;
        let mut tabs = TabRegistry::<Fake>::with_scrollback(0).unwrap();
        for id in [1, 5, 9] {
            tabs.insert(TabId(id), 2, 8).unwrap();
        }
        let size = (288, 200);
        let layout = Layout::new(&tabs, size, (8, 16), 1);
        for (x, expected) in [
            (0.0, Some(TabId(1))),
            (95.9, Some(TabId(1))),
            (96.0, Some(TabId(5))),
            (287.9, Some(TabId(9))),
            (288.0, None),
            (-0.1, None),
        ] {
            assert_eq!(
                layout.tab_at(&tabs, size, Point::new(x, 5.0).unwrap()),
                expected
            );
        }
        assert!(
            layout
                .tab_at(&tabs, size, Point::new(1.0, 24.0).unwrap())
                .is_none()
        );
        assert!(
            layout
                .tab_at(&tabs, (200, 200), Point::new(100.0, 5.0).unwrap())
                .is_none()
        );
        tabs.close(TabId(5));
        assert!(
            layout
                .tab_at(&tabs, size, Point::new(100.0, 5.0).unwrap())
                .is_none()
        );
        assert_eq!(tabs.active(), Some(TabId(1)));
    }
    #[test]
    fn runtime_tab_bar_layout_reserves_content_area() {
        let mut tabs = TabRegistry::<Fake>::with_scrollback(0).unwrap();
        for id in 1..=20 {
            tabs.insert(TabId(id), 2, 8).unwrap();
        }
        for id in 1..=20 {
            tabs.activate(TabId(id));
            let layout = Layout::new(&tabs, (240, 200), (8, 16), 1);
            assert_eq!(layout.height, 24);
            assert_eq!(layout.content, (240, 176));
            assert!(layout.items.len() <= 2);
            assert!(layout.items.iter().any(|item| item.tab == TabId(id)));
            assert_eq!(
                layout.items.iter().map(|item| item.columns).sum::<usize>(),
                30
            );
        }
        let narrow = Layout::new(&tabs, (1, 1), (8, 16), 1);
        assert_eq!(narrow.height, 0);
        assert_eq!(narrow.items.len(), 1);
    }
}
