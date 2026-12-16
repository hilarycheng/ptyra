//! 單格直接存放，只有分割節點需要配置一對子節點。
use crate::TabId;

pub const MAX_PANES: usize = 16;
pub const MAX_DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaneId {
    pub tab: TabId,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Leaf(PaneId),
    Split(Axis, u16, Box<[Node; 2]>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneTree {
    root: Option<Node>,
    focus: Option<PaneId>,
    last: u64,
    count: usize,
}

impl PaneTree {
    pub fn owner(&self) -> Option<TabId> {
        self.focus.map(|id| id.tab)
    }
    pub fn is_split(&self) -> bool {
        self.count > 1
    }
    pub fn new(tab: TabId) -> Self {
        Self {
            root: Some(Node::Leaf(PaneId { tab, serial: 1 })),
            focus: Some(PaneId { tab, serial: 1 }),
            last: 1,
            count: 1,
        }
    }

    pub fn first(&self) -> Option<PaneId> {
        self.root.as_ref().map(Node::first)
    }

    pub fn contains(&self, id: PaneId) -> bool {
        self.root.as_ref().is_some_and(|n| n.contains(id))
    }

    pub fn split(&mut self, id: PaneId, axis: Axis) -> Option<PaneId> {
        if self.count >= MAX_PANES {
            return None;
        }
        let next = PaneId {
            tab: id.tab,
            serial: self.last.checked_add(1)?,
        };
        let leaf = self.root.as_mut()?.leaf_mut(id, MAX_DEPTH)?;
        *leaf = Node::Split(axis, 32768, Box::new([Node::Leaf(id), Node::Leaf(next)]));
        self.focus = Some(next);
        self.last = next.serial;
        self.count += 1;
        Some(next)
    }

    /// 找唔到回傳 None，成功時回報樹係咪已經清空。
    pub fn remove(&mut self, id: PaneId) -> Option<bool> {
        let root = self.root.as_mut()?;
        if *root == Node::Leaf(id) {
            self.root = None;
            self.focus = None;
        } else {
            let sibling = root.remove_child(id)?;
            if self.focus == Some(id) {
                self.focus = Some(sibling);
            }
        }
        self.count -= 1;
        Some(self.root.is_none())
    }
}

impl Node {
    fn first(&self) -> PaneId {
        match self {
            Self::Leaf(id) => *id,
            Self::Split(_, _, pair) => pair[0].first(),
        }
    }
    fn contains(&self, id: PaneId) -> bool {
        match self {
            Self::Leaf(current) => *current == id,
            Self::Split(_, _, pair) => pair.iter().any(|n| n.contains(id)),
        }
    }

    fn leaf_mut(&mut self, id: PaneId, remaining: usize) -> Option<&mut Self> {
        if remaining == 0 {
            return None;
        }
        match self {
            Self::Leaf(current) => (*current == id).then_some(self),
            Self::Split(_, _, pair) => pair.iter_mut().find_map(|n| n.leaf_mut(id, remaining - 1)),
        }
    }

    fn remove_child(&mut self, id: PaneId) -> Option<PaneId> {
        let Self::Split(_, _, pair) = self else {
            return None;
        };
        if let Some(index) = pair.iter().position(|n| *n == Self::Leaf(id)) {
            *self = std::mem::replace(&mut pair[1 - index], Self::Leaf(id));
            return Some(self.first());
        }
        pair.iter_mut().find_map(|n| n.remove_child(id))
    }
}

use crate::damage::Rect;
type Size = (u32, u32);

impl PaneTree {
    /// 內容區以實體像素計。None 代表一像素分隔線，空間不足時唔發出部分佈局。
    pub fn layout(
        &self,
        size: Size,
        cell: Size,
        mut visit: impl FnMut(Option<PaneId>, Rect),
    ) -> bool {
        self.visit(size, cell, |key, r, _| visit(key, r))
    }
    fn visit(
        &self,
        size: Size,
        cell: Size,
        mut visit: impl FnMut(Option<PaneId>, Rect, Option<Divider>),
    ) -> bool {
        let Some(root) = self.root.as_ref() else {
            return false;
        };
        if cell.0 == 0 || cell.1 == 0 || size.0.max(size.1) > i32::MAX as u32 {
            return false;
        }
        let min = (cell.0.saturating_mul(2), cell.1);
        let required = root.minimum(min);
        if required.0 > size.0 || required.1 > size.1 {
            return false;
        }
        root.walk(
            Rect {
                x: 0,
                y: 0,
                width: size.0,
                height: size.1,
            },
            min,
            &mut visit,
        );
        true
    }
}

impl Axis {
    fn span(self, s: Size) -> u32 {
        match self {
            Self::Horizontal => s.0,
            Self::Vertical => s.1,
        }
    }
    fn slice(self, mut rect: Rect, start: u32, len: u32) -> Rect {
        match self {
            Self::Horizontal => {
                rect.x += start as i32;
                rect.width = len;
            }
            Self::Vertical => {
                rect.y += start as i32;
                rect.height = len;
            }
        }
        rect
    }
}

impl Node {
    fn minimum(&self, cell: Size) -> Size {
        let Self::Split(axis, _, pair) = self else {
            return cell;
        };
        let a = pair[0].minimum(cell);
        let b = pair[1].minimum(cell);
        let sum = |a: u32, b: u32| a.saturating_add(b).saturating_add(1);
        match axis {
            Axis::Horizontal => (sum(a.0, b.0), a.1.max(b.1)),
            Axis::Vertical => (a.0.max(b.0), sum(a.1, b.1)),
        }
    }
    fn walk(
        &self,
        r: Rect,
        cell: Size,
        visit: &mut impl FnMut(Option<PaneId>, Rect, Option<Divider>),
    ) {
        match self {
            Self::Leaf(id) => visit(Some(*id), r, None),
            Self::Split(axis, ratio, pair) => {
                let free = axis.span((r.width, r.height)) - 1;
                let low = axis.span(pair[0].minimum(cell));
                let high = free - axis.span(pair[1].minimum(cell));
                let cut = ((u64::from(free) * u64::from(*ratio) / 65536) as u32).clamp(low, high);
                pair[0].walk(axis.slice(r, 0, cut), cell, visit);
                visit(
                    None,
                    axis.slice(r, cut, 1),
                    Some(Divider {
                        key: pair[1].first(),
                        axis: *axis,
                        start: axis.span((r.x as u32, r.y as u32)),
                        low,
                        high,
                        free,
                    }),
                );
                pair[1].walk(axis.slice(r, cut + 1, free - cut), cell, visit);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}
impl PaneTree {
    pub fn focus(&self) -> Option<PaneId> {
        self.focus
    }
    pub fn select(&mut self, id: PaneId) -> bool {
        if !self.contains(id) {
            return false;
        }
        self.focus = Some(id);
        true
    }

    pub fn rect(&self, id: PaneId, size: Size, cell: Size) -> Option<Rect> {
        let mut result = None;
        self.layout(size, cell, |key, r| {
            if key == Some(id) {
                result = Some(r)
            }
        });
        result
    }

    pub fn neighbor(
        &self,
        id: PaneId,
        direction: Direction,
        size: Size,
        cell: Size,
    ) -> Option<PaneId> {
        use Direction::*;
        let intervals = |r: Rect| {
            let x = (r.x, r.x + r.width as i32);
            let y = (r.y, r.y + r.height as i32);
            match direction {
                Left | Right => (x, y),
                Up | Down => (y, x),
            }
        };
        let (a, p) = intervals(self.rect(id, size, cell)?);
        let mut best = None;
        let mut result = None;
        self.layout(size, cell, |key, r| {
            let Some(other) = key else { return };
            let (b, q) = intervals(r);
            let gap = match direction {
                Left | Up => a.0 - b.1,
                Right | Down => b.0 - a.1,
            };
            let overlap = p.1.min(q.1) - p.0.max(q.0);
            let score = (gap, -overlap);
            if gap >= 0 && overlap > 0 && best.is_none_or(|s| score < s) {
                best = Some(score);
                result = Some(other);
            }
        });
        result
    }
}

#[derive(Clone, Copy)]
pub struct Divider {
    key: PaneId,
    axis: Axis,
    start: u32,
    low: u32,
    high: u32,
    free: u32,
}
impl PaneTree {
    pub fn divider(&self, size: Size, cell: Size, point: (i32, i32)) -> Option<Divider> {
        let mut found = None;
        self.visit(size, cell, |_, r, d| {
            if d.is_some()
                && r.intersects(Rect {
                    x: point.0,
                    y: point.1,
                    width: 1,
                    height: 1,
                })
            {
                found = d
            }
        });
        found
    }
    pub fn drag(&mut self, d: Divider, point: (i32, i32)) -> bool {
        let pixel = d.axis.span((point.0.max(0) as u32, point.1.max(0) as u32));
        let target = pixel.saturating_sub(d.start).clamp(d.low, d.high);
        let ratio = (u64::from(target) * 65536)
            .div_ceil(u64::from(d.free))
            .min(65535) as u16;
        self.root
            .as_mut()
            .is_some_and(|n| n.set_ratio(d.key, ratio))
    }
}
impl Node {
    fn set_ratio(&mut self, key: PaneId, value: u16) -> bool {
        let Self::Split(_, ratio, pair) = self else {
            return false;
        };
        if pair[1].first() == key {
            return std::mem::replace(ratio, value) != value;
        }
        pair.iter_mut().any(|node| node.set_ratio(key, value))
    }
}
