//! Platform-neutral font masks and terminal grid drawing. The caller owns font discovery and presentation.
pub(crate) mod graphics;
mod preedit;
type Result<T> = std::result::Result<T, &'static str>;
pub(crate) const MAX_FONTS: usize = 16;
use crate::{
    config::{Config, palette::Palette},
    font::cache::{GlyphCache, GlyphKey},
    renderer::palette::color,
    terminal::Terminal,
};
use ab_glyph::{Font, FontVec, ScaleFont, point};
use alacritty_terminal::{
    term::{cell::Flags, color::Colors},
    vte::ansi::{Color, CursorShape},
};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy)]
enum Source<'a> {
    Live(&'a Terminal),
    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows selection input is TASK-235")
    )]
    Selection(&'a crate::terminal::SelectionSnapshot, crate::TabId),
}
impl<'a> Source<'a> {
    fn snapshot(self) -> Option<crate::terminal::TerminalSnapshot<'a>> {
        match self {
            Self::Live(terminal) => terminal.snapshot(),
            Self::Selection(snapshot, tab) => Some(snapshot.snapshot(tab)),
        }
    }
}

pub(crate) enum Canvas<'a> {
    Cpu(&'a mut [u8]),
    Gl(&'a mut crate::renderer::opengl::Renderer, (u32, u32)),
}

impl Canvas<'_> {
    pub(crate) fn fill(
        &mut self,
        size: (u32, u32),
        (x, y, w, h): (u32, u32, u32, u32),
        color: u32,
    ) -> Result<()> {
        let rect = (
            x,
            y,
            w.min(size.0.saturating_sub(x)),
            h.min(size.1.saturating_sub(y)),
        );
        match self {
            Self::Cpu(pixels) => {
                fill(pixels, size, rect, color);
                Ok(())
            }
            Self::Gl(renderer, origin) => {
                renderer.solid((x + origin.0, y + origin.1, rect.2, rect.3), color)
            }
        }
    }
}

fn next_glyph_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

enum Fonts {
    Owned(Vec<FontVec>),
    #[cfg(windows)]
    Mapped(Vec<crate::font::windows::MappedFont>),
}

impl Fonts {
    fn metrics(&self, size: f32) -> Result<((u32, u32), f32)> {
        fn measure(font: &impl Font, size: f32) -> Result<((u32, u32), f32)> {
            let scaled = font.as_scaled(size);
            let width = scaled.h_advance(scaled.glyph_id('M')).ceil().max(1.0) as u32;
            let height = (scaled.height() + scaled.line_gap()).ceil().max(1.0) as u32;
            if width > 256 || height > 512 {
                return Err("font metrics exceed limit");
            }
            Ok(((width, height), scaled.ascent()))
        }
        match self {
            Self::Owned(faces) => measure(faces.first().ok_or("no usable font")?, size),
            #[cfg(windows)]
            Self::Mapped(faces) => measure(faces.first().ok_or("no usable font")?.font(), size),
        }
    }

    fn outline(
        &self,
        ch: char,
        size: f32,
        baseline: f32,
        mapped: &mut bool,
    ) -> Option<ab_glyph::OutlinedGlyph> {
        fn lookup<'a, F: Font + 'a>(
            mut faces: impl Iterator<Item = &'a F>,
            ch: char,
            size: f32,
            baseline: f32,
            mapped: &mut bool,
        ) -> Option<ab_glyph::OutlinedGlyph> {
            faces.find_map(|font| {
                let id = font.glyph_id(ch);
                if id.0 == 0 {
                    return None;
                }
                *mapped = true;
                font.outline_glyph(id.with_scale_and_position(size, point(0.0, baseline)))
            })
        }
        match self {
            Self::Owned(faces) => lookup(faces.iter(), ch, size, baseline, mapped),
            #[cfg(windows)]
            Self::Mapped(faces) => lookup(
                faces.iter().map(|face| face.font()),
                ch,
                size,
                baseline,
                mapped,
            ),
        }
    }
}

pub struct Raster {
    fonts: Fonts,
    pub(crate) base_size: f64,
    pub(crate) zoom: crate::config::FontZoom,
    base_cell: (u32, u32),
    pub cell_width: u32,
    pub cell_height: u32,
    logical_cell: (u32, u32),
    pub(crate) logical_baseline: f32,
    logical_size: f32,
    scale: u32,
    pub(crate) baseline: f32,
    size: f32,
    pub(crate) cache: GlyphCache,
    glyph_generation: u64,
    pub(crate) palette: Palette,
}
impl Raster {
    #[cfg(windows)]
    pub(crate) fn windows(config: &Config) -> Result<Self> {
        let fonts = crate::font::windows::load_mapped(config)?;
        Self::from_fonts(Fonts::Mapped(fonts), config)
    }

    pub fn new(fonts: Vec<FontVec>, config: &Config) -> Result<Self> {
        if fonts.len() > MAX_FONTS {
            return Err("too many fonts");
        }
        Self::from_fonts(Fonts::Owned(fonts), config)
    }

    fn from_fonts(fonts: Fonts, config: &Config) -> Result<Self> {
        config
            .validate()
            .map_err(|_| "invalid raster configuration")?;
        let ((cell_width, cell_height), baseline) = fonts.metrics(config.font_size as f32)?;
        Ok(Self {
            fonts,
            base_size: config.font_size,
            zoom: config.zoom,
            base_cell: (cell_width, cell_height),
            palette: config.colors,
            cell_width,
            cell_height,
            logical_cell: (cell_width, cell_height),
            logical_baseline: baseline,
            logical_size: config.font_size as f32,
            scale: 1,
            baseline,
            size: config.font_size as f32,
            glyph_generation: next_glyph_generation(),
            cache: config
                .glyph_cache()
                .map_err(|_| "glyph cache allocation failed")?,
        })
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn font_storage(&self) -> *const FontVec {
        let Fonts::Owned(fonts) = &self.fonts;
        fonts.as_ptr()
    }

    pub fn logical_cell(&self) -> (u32, u32) {
        self.logical_cell
    }
    pub fn glyph_generation(&self) -> u64 {
        self.glyph_generation
    }

    pub(crate) fn ui_cell(&self) -> (u32, u32) {
        (self.base_cell.0 * self.scale, self.base_cell.1 * self.scale)
    }

    pub(crate) fn cell_for(&self, size: Option<f64>) -> Result<(u32, u32)> {
        let Some(size) = size else {
            return Ok(self.ui_cell());
        };
        let ((w, h), _) = self.fonts.metrics(size as f32)?;
        Ok((w * self.scale, h * self.scale))
    }

    pub(crate) fn use_font(&mut self, size: Option<f64>) {
        let size = size.unwrap_or(self.base_size) as f32;
        if self.logical_size == size {
            return;
        }
        // 只採用已通過字格及記憶體上限檢查嘅尺寸。
        if let Ok((cell, baseline)) = self.fonts.metrics(size) {
            self.logical_cell = cell;
            self.logical_baseline = baseline;
            self.logical_size = size;
            self.apply_scale();
        }
    }

    pub(crate) fn with_ui<T>(&mut self, draw: impl FnOnce(&mut Self) -> T) -> T {
        let previous = self.logical_size;
        self.use_font(None);
        let result = draw(self);
        self.use_font(Some(previous.into()));
        result
    }

    /// Use the same supported integer scale range on all platforms.
    pub fn set_scale(&mut self, scale: u32) {
        let scale = scale.clamp(1, 4);
        if self.scale == scale {
            return;
        }
        self.scale = scale;
        self.apply_scale();
        self.cache.clear();
        {
            self.glyph_generation = next_glyph_generation();
        }
    }
    fn apply_scale(&mut self) {
        self.cell_width = self.logical_cell.0 * self.scale;
        self.cell_height = self.logical_cell.1 * self.scale;
        self.baseline = self.logical_baseline * self.scale as f32;
        self.size = self.logical_size * self.scale as f32;
    }
    pub(crate) fn paint_glyph(
        &mut self,
        canvas: &mut Canvas<'_>,
        size: (u32, u32),
        cell: (u32, u32, u32),
        ch: char,
        fg: u32,
        flags: Flags,
    ) -> Result<()> {
        let (x, y, span) = cell;
        if ch == ' ' {
            return Ok(());
        }
        // Raster and GL cache share keys; new fonts or scale get a new generation.
        let key = GlyphKey {
            font_instance: (u64::from(self.size.to_bits()) << 32)
                | (u64::from((flags & Flags::BOLD_ITALIC).bits()) << 2)
                | u64::from(span),
            glyph: ch as u32,
        };
        let (width, height) = size;
        let (w, h) = (span * self.cell_width, self.cell_height);
        let stride = self.cell_width * 2;
        let (draw_w, draw_h) = (
            w.min(width.saturating_sub(x)),
            h.min(height.saturating_sub(y)),
        );
        if draw_w == 0 || draw_h == 0 {
            return Ok(());
        }
        match canvas {
            Canvas::Gl(renderer, origin) => {
                if !renderer.has_glyph(key) {
                    renderer.upload(key, w, h, stride, &self.glyph_mask(key, span, ch, flags)?)?;
                }
                renderer.glyph(key, (x + origin.0, y + origin.1, draw_w, draw_h), fg)
            }
            Canvas::Cpu(pixels) => {
                let mask = self.glyph_mask(key, span, ch, flags)?;
                for gy in 0..draw_h {
                    for gx in 0..draw_w {
                        let alpha = u32::from(mask[(gy * stride + gx) as usize]);
                        if alpha == 0 {
                            continue;
                        }
                        let offset = ((y + gy) * width + x + gx) as usize * 4;
                        let bg = u32::from_ne_bytes(
                            pixels[offset..offset + 4]
                                .try_into()
                                .map_err(|_| "pixel unavailable")?,
                        );
                        let mut result = 0xff000000;
                        for shift in [0, 8, 16] {
                            result |= ((((fg >> shift) & 255) * alpha
                                + ((bg >> shift) & 255) * (255 - alpha))
                                / 255)
                                << shift;
                        }
                        pixels[offset..offset + 4].copy_from_slice(&result.to_ne_bytes());
                    }
                }
                Ok(())
            }
        }
    }

    fn glyph_mask(
        &mut self,
        key: GlyphKey,
        span: u32,
        ch: char,
        flags: Flags,
    ) -> Result<std::borrow::Cow<'_, [u8]>> {
        let mut uncached = None;
        if self.cache.get(key).is_none() {
            let mut mask = vec![0u8; (2 * self.cell_width * self.cell_height) as usize];
            let mut mapped = false;
            let outline = self
                .fonts
                .outline(ch, self.size, self.baseline, &mut mapped);
            let missing =
                outline.is_none() && !ch.is_whitespace() && !(mapped && ch.width() == Some(0));
            if let Some(outline) = outline {
                let bounds = outline.px_bounds();
                if ![bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y]
                    .into_iter()
                    .all(f32::is_finite)
                    || bounds.width() > 1024.0
                    || bounds.height() > 1024.0
                {
                    return Err("glyph bounds exceed limit");
                }
                // shortcut: center scalar marks over the owning cell; no shaping/anchor tables.
                let left = if ch.width() == Some(0) {
                    ((span * self.cell_width) as f32 - bounds.width()) / 2.0
                } else {
                    bounds.min.x
                };
                outline.draw(|gx, gy, coverage| {
                    let px = (gx as i64).saturating_add(left.floor() as i64);
                    let py = (gy as i64).saturating_add(bounds.min.y as i64);
                    if px >= 0
                        && py >= 0
                        && px < i64::from(span * self.cell_width)
                        && py < i64::from(self.cell_height)
                    {
                        mask[py as usize * (2 * self.cell_width) as usize + px as usize] =
                            (coverage.clamp(0.0, 1.0) * 255.0) as u8;
                    }
                });
            }
            if missing {
                // Do not silently render glyph zero: even fonts with an empty .notdef get a box.
                let width = span * self.cell_width;
                let inset = self
                    .scale
                    .min((width.saturating_sub(1)) / 2)
                    .min((self.cell_height.saturating_sub(1)) / 2);
                for py in inset..self.cell_height - inset {
                    for px in inset..width - inset {
                        if px < inset + self.scale
                            || px >= width.saturating_sub(inset + self.scale)
                            || py < inset + self.scale
                            || py >= self.cell_height.saturating_sub(inset + self.scale)
                        {
                            mask[(py * 2 * self.cell_width + px) as usize] = 255;
                        }
                    }
                }
            }
            if flags.intersects(Flags::BOLD_ITALIC) {
                // shortcut: bounded synthetic styles; use designed faces only with measured need.
                let width = (span * self.cell_width) as usize;
                let mut row = vec![0; width];
                for gy in 0..self.cell_height {
                    let offset = (gy * 2 * self.cell_width) as usize;
                    row.copy_from_slice(&mask[offset..offset + width]);
                    mask[offset..offset + width].fill(0);
                    let slant = if flags.contains(Flags::ITALIC) {
                        (self.baseline as i64 - i64::from(gy)) / 5
                    } else {
                        0
                    };
                    let weight = if flags.contains(Flags::BOLD) {
                        self.scale
                    } else {
                        0
                    };
                    for (gx, alpha) in row.iter().copied().enumerate().filter(|(_, a)| *a != 0) {
                        for extra in 0..=weight {
                            let px = gx as i64 + slant + i64::from(extra);
                            if (0..width as i64).contains(&px) {
                                let target = &mut mask[offset + px as usize];
                                *target = (*target).max(alpha);
                            }
                        }
                    }
                }
            }
            uncached = self.cache.insert(key, mask.into_boxed_slice());
        }
        if let Some(mask) = uncached {
            Ok(std::borrow::Cow::Owned(mask.into_vec()))
        } else {
            self.cache
                .get(key)
                .map(std::borrow::Cow::Borrowed)
                .ok_or("glyph unavailable")
        }
    }

    pub fn layout(&self, size: (u32, u32)) -> Result<crate::renderer::CellLayout> {
        crate::renderer::CellLayout::new(
            crate::window::WindowSize::new(size.0, size.1).map_err(|_| "invalid overlay size")?,
            crate::geometry::Scale::new(1).map_err(|_| "invalid overlay scale")?,
            f64::from(self.cell_width),
            f64::from(self.cell_height),
        )
        .map_err(|_| "invalid overlay layout")
    }

    pub fn draw(
        &mut self,
        terminal: &Terminal,
        size: (u32, u32),
        pixels: &mut [u8],
        focused: bool,
        cursor_visible: bool,
    ) -> Result<()> {
        self.draw_rows(terminal, size, pixels, focused, cursor_visible, 0..size.1)
    }

    // Whole cell rows preserve wide/combining glyph ownership without a per-pixel scissor.
    pub fn draw_rows(
        &mut self,
        terminal: &Terminal,
        size: (u32, u32),
        pixels: &mut [u8],
        focused: bool,
        cursor_visible: bool,
        rows: std::ops::Range<u32>,
    ) -> Result<()> {
        self.draw_source(
            Source::Live(terminal),
            size,
            &mut Canvas::Cpu(pixels),
            focused,
            cursor_visible,
            rows,
        )
    }

    // shortcut: history selection renders text only; add image history anchors before retaining graphics.
    #[cfg(test)]
    pub(crate) fn draw_selection(
        &mut self,
        snapshot: &crate::terminal::SelectionSnapshot,
        tab: crate::TabId,
        size: (u32, u32),
        pixels: &mut [u8],
    ) -> Result<()> {
        self.draw_source(
            Source::Selection(snapshot, tab),
            size,
            &mut Canvas::Cpu(pixels),
            false,
            false,
            0..size.1,
        )
    }

    pub fn draw_gl(
        &mut self,
        terminal: &Terminal,
        size: (u32, u32),
        origin: u32,
        renderer: &mut crate::renderer::opengl::Renderer,
        cursor: (bool, bool),
    ) -> Result<()> {
        if origin.checked_add(size.1).is_none() {
            return Err("invalid OpenGL content origin");
        }
        self.draw_source(
            Source::Live(terminal),
            size,
            &mut Canvas::Gl(renderer, (0, origin)),
            cursor.0,
            cursor.1,
            0..size.1,
        )
    }

    pub(crate) fn draw_gl_patch(
        &mut self,
        terminal: &Terminal,
        size: (u32, u32),
        origin: (u32, u32),
        renderer: &mut crate::renderer::opengl::Renderer,
    ) -> Result<()> {
        self.draw_source(
            Source::Live(terminal),
            size,
            &mut Canvas::Gl(renderer, origin),
            false,
            false,
            0..size.1,
        )
    }

    pub(crate) fn draw_gl_history(
        &mut self,
        snapshot: &crate::terminal::SelectionSnapshot,
        tab: crate::TabId,
        size: (u32, u32),
        origin: u32,
        renderer: &mut crate::renderer::opengl::Renderer,
    ) -> Result<()> {
        self.draw_source(
            Source::Selection(snapshot, tab),
            size,
            &mut Canvas::Gl(renderer, (0, origin)),
            false,
            false,
            0..size.1,
        )
    }

    fn draw_source(
        &mut self,
        source: Source<'_>,
        size: (u32, u32),
        canvas: &mut Canvas<'_>,
        focused: bool,
        cursor_visible: bool,
        rows: std::ops::Range<u32>,
    ) -> Result<()> {
        let (width, height) = size;
        let valid_size = |len| {
            width
                .checked_mul(height)
                .and_then(|pixels| pixels.checked_mul(4))
                .is_some_and(|bytes| bytes as usize == len)
        };
        match &*canvas {
            Canvas::Cpu(pixels) if !valid_size(pixels.len()) => {
                return Err("invalid raster buffer");
            }
            _ => {}
        }
        if rows.start > rows.end
            || rows.end > height
            || !rows.start.is_multiple_of(self.cell_height)
            || (rows.end != height && !rows.end.is_multiple_of(self.cell_height))
        {
            return Err("invalid raster damage rows");
        }
        let damage_rows = rows;
        let snapshot = source.snapshot().ok_or("terminal unavailable")?;
        let colors = snapshot.content.colors;
        let cursor = snapshot.content.cursor;
        let block_cursor = cursor_visible && focused && cursor.shape == CursorShape::Block;
        let display_offset = snapshot.content.display_offset;
        let rows = snapshot.rows;
        let cell_height = self.cell_height;
        let viewport_y = |line: i32| {
            let row = display_offset.checked_add_signed(line as isize)?;
            let y = row as u32 * cell_height;
            (row < rows && damage_rows.contains(&y)).then_some(y)
        };
        let default_bg = color(
            Color::Named(alacritty_terminal::vte::ansi::NamedColor::Background),
            colors,
            &self.palette,
        );
        canvas.fill(
            size,
            (
                0,
                damage_rows.start,
                width,
                damage_rows.end - damage_rows.start,
            ),
            default_bg,
        )?;
        let mut block_rect = None;
        // Paint backgrounds first so wide cells never erase the preceding glyph.
        for cell in snapshot.content.display_iter {
            let x = cell.point.column.0 as u32 * self.cell_width;
            let Some(y) = viewport_y(cell.point.line.0) else {
                continue;
            };
            let bg = if cell.cell.flags.contains(Flags::INVERSE) {
                foreground(cell.cell.fg, cell.cell.flags, colors, &self.palette)
            } else {
                color(cell.cell.bg, colors, &self.palette)
            };
            if bg != default_bg {
                canvas.fill(size, (x, y, self.cell_width, self.cell_height), bg)?;
            }
            if block_cursor && cell.point == cursor.point {
                let span = if cell.cell.flags.contains(Flags::WIDE_CHAR) {
                    2
                } else {
                    1
                };
                block_rect = Some((x, y, span * self.cell_width, self.cell_height));
            }
        }
        if let Source::Live(terminal) = source {
            let cell = (self.cell_width, self.cell_height);
            match canvas {
                Canvas::Cpu(pixels) => graphics::draw(
                    terminal,
                    size,
                    cell,
                    pixels,
                    damage_rows.clone(),
                    true,
                    None,
                ),
                Canvas::Gl(renderer, origin) => {
                    graphics::draw_gl(terminal, size, cell, renderer, *origin, true, None)?
                }
            }
        }
        if let Some(rect) = block_rect {
            canvas.fill(
                size,
                rect,
                color(
                    Color::Named(alacritty_terminal::vte::ansi::NamedColor::Cursor),
                    colors,
                    &self.palette,
                ),
            )?;
        }
        for cell in source
            .snapshot()
            .ok_or("terminal unavailable")?
            .content
            .display_iter
        {
            let flags = cell.cell.flags;
            if flags.intersects(
                Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER | Flags::HIDDEN,
            ) {
                continue;
            }
            let x = cell.point.column.0 as u32 * self.cell_width;
            let Some(y) = viewport_y(cell.point.line.0) else {
                continue;
            };
            let cursor_cell = block_cursor && cell.point == cursor.point;
            let fg = if cursor_cell {
                default_bg
            } else if flags.contains(Flags::INVERSE) {
                color(cell.cell.bg, colors, &self.palette)
            } else {
                foreground(cell.cell.fg, flags, colors, &self.palette)
            };
            let span = if flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            for ch in std::iter::once(cell.cell.c)
                .chain(cell.cell.zerowidth().unwrap_or_default().iter().copied())
            {
                self.paint_glyph(canvas, size, (x, y, span), ch, fg, flags)?;
            }
            paint_underline(
                canvas,
                size,
                (x, y, span * self.cell_width, self.cell_height),
                flags,
                self.scale,
                if cursor_cell {
                    fg
                } else {
                    cell.cell
                        .underline_color()
                        .map(|value| color(value, colors, &self.palette))
                        .unwrap_or(fg)
                },
            )?;
            if flags.contains(Flags::STRIKEOUT) {
                canvas.fill(
                    size,
                    (
                        x,
                        y + self.cell_height / 2,
                        span * self.cell_width,
                        self.scale.min(self.cell_height - self.cell_height / 2),
                    ),
                    fg,
                )?;
            }
        }
        if let Source::Live(terminal) = source {
            let cell = (self.cell_width, self.cell_height);
            match canvas {
                Canvas::Cpu(pixels) => graphics::draw(
                    terminal,
                    size,
                    cell,
                    pixels,
                    damage_rows.clone(),
                    false,
                    block_rect,
                ),
                Canvas::Gl(renderer, origin) => {
                    graphics::draw_gl(terminal, size, cell, renderer, *origin, false, block_rect)?
                }
            }
        }
        let cursor = source
            .snapshot()
            .ok_or("terminal unavailable")?
            .content
            .cursor;
        if cursor_visible
            && !block_cursor
            && cursor.shape != CursorShape::Hidden
            && let Some(y) = viewport_y(cursor.point.line.0)
        {
            let x = cursor.point.column.0 as u32 * self.cell_width;
            paint_cursor(
                canvas,
                size,
                (x, y, self.cell_width, self.cell_height),
                cursor.shape,
                focused,
                color(
                    Color::Named(alacritty_terminal::vte::ansi::NamedColor::Cursor),
                    colors,
                    &self.palette,
                ),
            )?;
        }
        Ok(())
    }
}
// DIM affects the source foreground before inverse swaps foreground/background.
fn foreground(value: Color, flags: Flags, colors: &Colors, palette: &Palette) -> u32 {
    let value = color(value, colors, palette);
    if flags.contains(Flags::DIM) {
        (value & 0xfefefe) >> 1
    } else {
        value
    }
}

fn paint_underline(
    canvas: &mut Canvas<'_>,
    size: (u32, u32),
    rect: (u32, u32, u32, u32),
    flags: Flags,
    scale: u32,
    color: u32,
) -> Result<()> {
    if !flags.intersects(Flags::ALL_UNDERLINES) {
        return Ok(());
    }
    let (x, y, width, height) = rect;
    let thickness = scale.min(height);
    let bottom = height - thickness;
    if flags.contains(Flags::DOUBLE_UNDERLINE) {
        for offset in [bottom, height.saturating_sub(3 * thickness)] {
            canvas.fill(size, (x, y + offset, width, thickness), color)?;
        }
    } else {
        for px in x..x.saturating_add(width).min(size.0) {
            let phase = px / scale;
            if (flags.contains(Flags::DOTTED_UNDERLINE) && !phase.is_multiple_of(2))
                || (flags.contains(Flags::DASHED_UNDERLINE) && phase % 6 >= 4)
            {
                continue;
            }
            let wave = if flags.contains(Flags::UNDERCURL) {
                [0, 1, 2, 1][phase as usize % 4] * thickness
            } else {
                0
            };
            canvas.fill(
                size,
                (px, y + bottom.saturating_sub(wave), 1, thickness),
                color,
            )?;
        }
    }
    Ok(())
}

fn paint_cursor(
    canvas: &mut Canvas<'_>,
    size: (u32, u32),
    rect: (u32, u32, u32, u32),
    shape: CursorShape,
    focused: bool,
    cursor_color: u32,
) -> Result<()> {
    let (x, y, w, h) = rect;
    if shape == CursorShape::Hidden {
        return Ok(());
    }
    if !focused || shape == CursorShape::HollowBlock {
        for rect in [
            (x, y, w, 1),
            (x, y + h - 1, w, 1),
            (x, y, 1, h),
            (x + w - 1, y, 1, h),
        ] {
            canvas.fill(size, rect, cursor_color)?;
        }
    } else if shape == CursorShape::Block {
        canvas.fill(size, rect, cursor_color)?;
    } else if shape == CursorShape::Beam {
        canvas.fill(size, (x, y, 1, h), cursor_color)?;
    } else if shape == CursorShape::Underline {
        canvas.fill(size, (x, y + h - 1, w, 1), cursor_color)?;
    }
    Ok(())
}

pub(crate) fn fill(pixels: &mut [u8], size: (u32, u32), rect: (u32, u32, u32, u32), color: u32) {
    let (x, y, w, h) = rect;
    if x == 0 && w == size.0 {
        let stride = size.0 as usize * 4;
        let end = y.saturating_add(h).min(size.1);
        for pixel in pixels[y.min(end) as usize * stride..end as usize * stride].chunks_exact_mut(4)
        {
            pixel.copy_from_slice(&(0xff000000 | color).to_ne_bytes());
        }
        return;
    }
    for row in y..y.saturating_add(h).min(size.1) {
        for col in x..x.saturating_add(w).min(size.0) {
            let offset = (row * size.0 + col) as usize * 4;
            pixels[offset..offset + 4].copy_from_slice(&(0xff000000 | color).to_ne_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CURSOR: u32 = 0xeeeeec;
    #[test]
    fn runtime_cursor_matches_focus_and_shape() {
        let mut pixels = vec![0; 8 * 8 * 4];
        paint_cursor(
            &mut Canvas::Cpu(&mut pixels),
            (8, 8),
            (1, 1, 6, 6),
            CursorShape::Block,
            true,
            CURSOR,
        )
        .unwrap();
        assert_ne!(&pixels[(3 * 8 + 3) * 4..(3 * 8 + 3) * 4 + 4], &[0; 4]);
        pixels.fill(0);
        paint_cursor(
            &mut Canvas::Cpu(&mut pixels),
            (8, 8),
            (1, 1, 6, 6),
            CursorShape::Block,
            false,
            CURSOR,
        )
        .unwrap();
        assert_eq!(&pixels[(3 * 8 + 3) * 4..(3 * 8 + 3) * 4 + 4], &[0; 4]);
        assert_ne!(&pixels[(8 + 1) * 4..(8 + 1) * 4 + 4], &[0; 4]);
        pixels.fill(0);
        paint_cursor(
            &mut Canvas::Cpu(&mut pixels),
            (8, 8),
            (1, 1, 6, 6),
            CursorShape::Hidden,
            true,
            CURSOR,
        )
        .unwrap();
        assert!(pixels.iter().all(|b| *b == 0));
    }
}
