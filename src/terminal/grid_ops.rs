use super::{ClipboardEvents, Flags};
use alacritty_terminal::{Term, grid::Dimensions, index::Column, vte::ansi::Handler};

// Only the final byte of an observed ICH, DCH, ECH or CBT reaches this handler.
pub(super) struct Dispatch<'a> {
    pub term: &'a mut Term<ClipboardEvents>,
    pub edited_previous_row: &'a mut bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Insert,
    Delete,
    Erase,
}

impl Dispatch<'_> {
    fn edit(&mut self, edit: Edit, count: usize) {
        let grid = self.term.grid_mut();
        let point = grid.cursor.point;
        let start = point.column.0;
        let width = grid.columns();
        let count = count.min(width - start);
        let last = Column(width - 1);
        let bg = grid.cursor.template.bg;

        // A wrapped wide glyph can also own the placeholder on the preceding line.
        if start <= 1 && point.line > grid.topmost_line() {
            let previous = point.line - 1i32;
            if grid[previous][last]
                .flags
                .contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                grid[previous][last]
                    .flags
                    .remove(Flags::LEADING_WIDE_CHAR_SPACER);
                *self.edited_previous_row = true;
            }
        }

        let row = &mut grid[point.line];
        let wraps = row[last].flags.contains(Flags::WRAPLINE);
        // Clear split glyphs before moving cells. Two unrelated surviving halves can
        // otherwise look like a valid glyph after deletion.
        let other_cut = if edit == Edit::Insert {
            width - count
        } else {
            start + count
        };
        for cut in [start, other_cut] {
            if cut > 0
                && cut < width
                && row[Column(cut)].flags.contains(Flags::WIDE_CHAR_SPACER)
                && row[Column(cut - 1)].flags.contains(Flags::WIDE_CHAR)
            {
                row[Column(cut - 1)] = bg.into();
                row[Column(cut)] = bg.into();
            }
        }

        // Margin flags belong to the boundary between lines. DCH moves the last
        // cell into the line, where those flags would hide text or break selection.
        if edit == Edit::Delete && wraps {
            row[last]
                .flags
                .remove(Flags::WRAPLINE | Flags::LEADING_WIDE_CHAR_SPACER);
        }
        match edit {
            Edit::Insert => self.term.insert_blank(count),
            Edit::Delete => self.term.delete_chars(count),
            Edit::Erase => self.term.erase_chars(count),
        }
        if wraps {
            self.term.grid_mut()[point.line][last]
                .flags
                .insert(Flags::WRAPLINE);
        }
    }
}

impl Handler for Dispatch<'_> {
    fn move_backward_tabs(&mut self, count: u16) {
        // The pinned core stays put if no earlier stop exists. Each successful step
        // scans a disjoint range, so even the largest count costs at most one row.
        for _ in 0..count {
            let previous = self.term.grid().cursor.point.column;
            if previous == Column(0) {
                break;
            }
            self.term.move_backward_tabs(1);
            if self.term.grid().cursor.point.column == previous {
                self.term.carriage_return();
                break;
            }
        }
        self.term.grid_mut().cursor.input_needs_wrap = false;
    }

    fn insert_blank(&mut self, count: usize) {
        self.edit(Edit::Insert, count);
    }
    fn delete_chars(&mut self, count: usize) {
        self.edit(Edit::Delete, count);
    }
    fn erase_chars(&mut self, count: usize) {
        self.edit(Edit::Erase, count);
    }
}
