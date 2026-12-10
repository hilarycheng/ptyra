//! 有界 Win32 screen buffers；UTF-16 code unit 及 WORD attributes 保留作獨立 cell。
#![forbid(unsafe_code)]

use crate::objects::{INVALID_HANDLE, INVALID_PARAMETER};

pub(crate) const ORIGINAL: u64 = 1;
const MAX_BUFFERS: usize = 16;
const MAX_CELLS: usize = 1_048_576;
const INSUFFICIENT_RESOURCES: u32 = 0xc000_009a;

type Cell = [u16; 2]; // UTF-16 code unit、Win32 WORD attributes，唔經 char 轉換。

struct Buffer {
    id: u64,
    width: u16,
    height: u16,
    attributes: u16,
    cells: Vec<Cell>,
}

impl Buffer {
    fn new(id: u64, width: u16, height: u16, attributes: u16) -> Result<Self, u32> {
        if width == 0 || height == 0 || width > i16::MAX as u16 || height > i16::MAX as u16 {
            return Err(INVALID_PARAMETER);
        }
        let count = usize::from(width)
            .checked_mul(usize::from(height))
            .filter(|count| *count <= MAX_CELLS)
            .ok_or(INSUFFICIENT_RESOURCES)?;
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(count)
            .map_err(|_| INSUFFICIENT_RESOURCES)?;
        cells.resize(count, [0x20, attributes]);
        Ok(Self {
            id,
            width,
            height,
            attributes,
            cells,
        })
    }
}

pub(crate) struct Store {
    buffers: Vec<Buffer>,
    active: u64,
    next_id: u64,
    total_cells: usize,
}

impl Store {
    pub(crate) fn new(width: u16, height: u16, attributes: u16) -> Result<Self, u32> {
        let original = Buffer::new(ORIGINAL, width, height, attributes)?;
        let total_cells = original.cells.len();
        let mut buffers = Vec::new();
        buffers
            .try_reserve_exact(MAX_BUFFERS)
            .map_err(|_| INSUFFICIENT_RESOURCES)?;
        buffers.push(original);
        Ok(Self {
            buffers,
            active: ORIGINAL,
            next_id: ORIGINAL + 1,
            total_cells,
        })
    }

    pub(crate) fn active(&self) -> u64 {
        self.active
    }

    pub(crate) fn create(&mut self) -> Result<u64, u32> {
        if self.buffers.len() >= MAX_BUFFERS {
            return Err(INSUFFICIENT_RESOURCES);
        }
        let active = self
            .buffers
            .iter()
            .find(|buffer| buffer.id == self.active)
            .ok_or(INVALID_HANDLE)?;
        let total_cells = self
            .total_cells
            .checked_add(active.cells.len())
            .filter(|total| *total <= MAX_CELLS)
            .ok_or(INSUFFICIENT_RESOURCES)?;
        let next_id = self.next_id.checked_add(1).ok_or(INSUFFICIENT_RESOURCES)?;
        let id = self.next_id;
        let buffer = Buffer::new(id, active.width, active.height, active.attributes)?;
        self.buffers.push(buffer);
        self.total_cells = total_cells;
        self.next_id = next_id;
        Ok(id)
    }

    pub(crate) fn select(&mut self, id: u64) -> Result<(), u32> {
        if !self.buffers.iter().any(|buffer| buffer.id == id) {
            return Err(INVALID_HANDLE);
        }
        self.active = id;
        Ok(())
    }

    pub(crate) fn close(&mut self, id: u64) -> Result<(), u32> {
        // 上游 original buffer 有永久引用；只隨整個 Store 釋放。
        if id == ORIGINAL {
            return Err(INVALID_HANDLE);
        }
        let index = self
            .buffers
            .iter()
            .position(|buffer| buffer.id == id)
            .ok_or(INVALID_HANDLE)?;
        let total_cells = self
            .total_cells
            .checked_sub(self.buffers[index].cells.len())
            .ok_or(INVALID_HANDLE)?;
        let active = if id == self.active {
            self.buffers
                .iter()
                .rev()
                .find(|buffer| buffer.id != id)
                .ok_or(INVALID_HANDLE)?
                .id
        } else {
            self.active
        };
        self.buffers.remove(index);
        self.active = active;
        self.total_cells = total_cells;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_console_screen_buffers_are_bounded_and_isolated() {
        let mut store = Store::new(2, 2, 7).unwrap();
        assert_eq!(store.active(), ORIGINAL);
        store.buffers[0].cells[0] = [0xd800, 0x4000];

        let second = store.create().unwrap();
        assert_eq!(store.active(), ORIGINAL);
        assert_eq!(store.buffers[1].cells, vec![[0x20, 7]; 4]);
        store.buffers[1].cells[1] = [0xdc00, 0x1000];
        store.buffers[1].attributes = 0x87;
        store.select(second).unwrap();
        let third = store.create().unwrap();
        assert_eq!(store.active(), second);
        assert_eq!(store.buffers[2].cells, vec![[0x20, 0x87]; 4]);
        assert_eq!((store.buffers[2].width, store.buffers[2].height), (2, 2));

        store.select(third).unwrap();
        store.select(ORIGINAL).unwrap();
        assert_eq!(store.buffers[0].cells[0], [0xd800, 0x4000]);
        assert_eq!(store.buffers[1].cells[1], [0xdc00, 0x1000]);
        assert_eq!(store.total_cells, 12);
    }

    #[test]
    fn dimensions_reject_zero_signed_overflow_and_excess_cells() {
        for (width, height) in [(0, 1), (1, 0), (0, 0), (32768, 1), (1, u16::MAX)] {
            assert!(matches!(
                Store::new(width, height, 7),
                Err(INVALID_PARAMETER)
            ));
        }
        assert!(matches!(
            Store::new(i16::MAX as u16, i16::MAX as u16, 7),
            Err(INSUFFICIENT_RESOURCES)
        ));
        let store = Store::new(1, 1, 0xffff).unwrap();
        assert_eq!(store.buffers[0].cells, [[0x20, 0xffff]]);
    }

    #[test]
    fn buffer_count_limit_is_atomic_and_closed_ids_are_not_reused() {
        let mut store = Store::new(1, 1, 7).unwrap();
        for _ in 1..MAX_BUFFERS {
            store.create().unwrap();
        }
        let next = store.next_id;
        assert_eq!(store.create(), Err(INSUFFICIENT_RESOURCES));
        assert_eq!(store.buffers.len(), MAX_BUFFERS);
        assert_eq!(store.total_cells, MAX_BUFFERS);
        assert_eq!(store.next_id, next);
        assert_eq!(store.active(), ORIGINAL);
        store.close(2).unwrap();
        assert_eq!(store.create(), Ok(next));
        assert_eq!(store.select(2), Err(INVALID_HANDLE));
        assert_eq!(store.close(2), Err(INVALID_HANDLE));
    }

    #[test]
    fn total_cell_limit_is_atomic_and_close_returns_the_budget() {
        let mut store = Store::new(1024, 512, 7).unwrap();
        let second = store.create().unwrap();
        store.select(second).unwrap();
        assert_eq!(store.total_cells, MAX_CELLS);
        let next = store.next_id;
        assert_eq!(store.create(), Err(INSUFFICIENT_RESOURCES));
        assert_eq!(store.buffers.len(), 2);
        assert_eq!(store.total_cells, MAX_CELLS);
        assert_eq!(store.next_id, next);
        assert_eq!(store.active(), second);
        store.close(second).unwrap();
        assert_eq!(store.total_cells, MAX_CELLS / 2);
        assert_eq!(store.create(), Ok(next));
    }

    #[test]
    fn counter_overflow_leaves_existing_state_untouched() {
        let mut store = Store::new(1, 1, 7).unwrap();
        store.buffers[0].cells[0] = [0xdfff, 0xffff];
        store.next_id = u64::MAX;
        assert_eq!(store.create(), Err(INSUFFICIENT_RESOURCES));
        assert_eq!(store.next_id, u64::MAX);
        assert_eq!(store.total_cells, 1);
        store.next_id = 2;
        store.total_cells = usize::MAX;
        assert_eq!(store.create(), Err(INSUFFICIENT_RESOURCES));
        assert_eq!(store.next_id, 2);
        assert_eq!(store.total_cells, usize::MAX);
        assert_eq!(store.buffers.len(), 1);
        assert_eq!(store.active(), ORIGINAL);
        assert_eq!(store.buffers[0].cells[0], [0xdfff, 0xffff]);
    }

    #[test]
    fn original_is_pinned_and_active_close_selects_newest_survivor() {
        let mut store = Store::new(1, 1, 7).unwrap();
        let second = store.create().unwrap();
        let third = store.create().unwrap();
        let fourth = store.create().unwrap();
        store.select(second).unwrap();
        assert_eq!(store.select(0), Err(INVALID_HANDLE));
        assert_eq!(store.close(0), Err(INVALID_HANDLE));
        assert_eq!(store.close(ORIGINAL), Err(INVALID_HANDLE));
        assert_eq!(store.active(), second);
        store.close(third).unwrap();
        assert_eq!(store.active(), second);
        store.close(second).unwrap();
        assert_eq!(store.active(), fourth);
        store.close(fourth).unwrap();
        assert_eq!(store.active(), ORIGINAL);
        assert_eq!(store.total_cells, 1);
        assert_eq!(store.buffers.len(), 1);
    }
}
