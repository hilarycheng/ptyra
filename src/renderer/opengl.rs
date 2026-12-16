//! Context-independent OpenGL batching for a terminal. No window system, PTY or
//! readback. The caller supplies an OpenGL 3.3 core or OpenGL ES 3.0 context.
use crate::font::cache::{GlyphKey, MAX_CACHE_ENTRIES};
use glow::HasContext;
use std::collections::HashMap;

#[cfg(test)]
pub(crate) mod gpu_tests;

type Result<T> = std::result::Result<T, &'static str>;
type Rect = (u32, u32, u32, u32);
const EDGE: u32 = 2048;
const MAX_QUADS: usize = 4096;
const FLOATS_PER_QUAD: usize = 11;

struct Atlas {
    glyphs: HashMap<GlyphKey, Rect>,
    generation: Option<u64>,
    x: u32,
    y: u32,
    row: u32,
}

impl Atlas {
    fn new() -> Self {
        Self {
            glyphs: HashMap::new(),
            generation: None,
            x: 0,
            y: 1, // Pixel (0, 0) permanently holds a solid rectangle's opaque mask.
            row: 0,
        }
    }

    fn reset(&mut self) {
        self.glyphs.clear();
        self.x = 0;
        self.y = 1;
        self.row = 0;
    }

    fn use_generation(&mut self, generation: u64) {
        if self.generation != Some(generation) {
            self.reset();
            self.generation = Some(generation);
        }
    }

    fn allocate(&mut self, key: GlyphKey, w: u32, h: u32) -> Option<Rect> {
        if w == 0 || h == 0 || w > EDGE || h >= EDGE || self.glyphs.len() >= MAX_CACHE_ENTRIES {
            return None;
        }
        if self.x + w > EDGE {
            self.x = 0;
            self.y += self.row;
            self.row = 0;
        }
        if self.y + h > EDGE {
            return None;
        }
        let rect = (self.x, self.y, w, h);
        self.x += w;
        self.row = self.row.max(h);
        self.glyphs.insert(key, rect);
        Some(rect)
    }
}

/// Batched rectangle and glyph draws for an already-current GL context.
pub struct Renderer {
    gl: glow::Context,
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    buffer: Option<glow::Buffer>,
    texture: Option<glow::Texture>,
    image: Option<glow::Texture>,
    frozen: Option<glow::Texture>,
    rgba: Option<glow::UniformLocation>,

    size: (u32, u32),
    pane: Option<Rect>,
    atlas: Atlas,
    instances: Vec<f32>,
}

impl Renderer {
    /// # Safety
    /// `gl` must be loaded from the caller's live, current context. Keep that
    /// context current while using or dropping this renderer on the same thread.
    /// Use a dedicated context or leave its draw and pixel-unpack state to this
    /// renderer from construction through drop.
    pub unsafe fn new(gl: glow::Context) -> Result<Self> {
        let mut this = Self {
            gl,
            program: None,
            vao: None,
            buffer: None,
            texture: None,
            image: None,
            frozen: None,
            rgba: None,

            size: (1, 1),
            pane: None,
            atlas: Atlas::new(),
            instances: Vec::with_capacity(MAX_QUADS * FLOATS_PER_QUAD),
        };
        let gl = &this.gl;
        // SAFETY: the caller keeps this context current; all IDs belong to it.
        unsafe {
            let version = gl.version();
            if (version.major, version.minor) < if version.is_embedded { (3, 0) } else { (3, 3) }
                || gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) < EDGE as i32
            {
                return Err("OpenGL renderer requirements unavailable");
            }
            let header = if version.is_embedded {
                "#version 300 es\nprecision highp float;\n"
            } else {
                "#version 330 core\n"
            };
            let program = program(gl, header)?;
            this.program = Some(program);
            this.rgba = gl.get_uniform_location(program, "rgba");
            this.vao = Some(
                gl.create_vertex_array()
                    .map_err(|_| "OpenGL VAO unavailable")?,
            );
            this.buffer = Some(
                gl.create_buffer()
                    .map_err(|_| "OpenGL buffer unavailable")?,
            );
            this.texture = Some(
                gl.create_texture()
                    .map_err(|_| "OpenGL glyph texture unavailable")?,
            );
            gl.bind_vertex_array(this.vao);
            gl.bind_buffer(glow::ARRAY_BUFFER, this.buffer);
            let stride = (FLOATS_PER_QUAD * size_of::<f32>()) as i32;
            for (index, count, offset) in [(0, 4, 0), (1, 4, 16), (2, 3, 32)] {
                gl.vertex_attrib_pointer_f32(index, count, glow::FLOAT, false, stride, offset);
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_divisor(index, 1);
            }
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, this.texture);
            for name in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, glow::NEAREST as i32);
            }
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8 as i32,
                EDGE as i32,
                EDGE as i32,
                0,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.pixel_store_i32(glow::UNPACK_SKIP_ROWS, 0);
            gl.pixel_store_i32(glow::UNPACK_SKIP_PIXELS, 0);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                1,
                1,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&[255])),
            );
        }
        this.check()?;
        Ok(this)
    }

    /// Bounded driver metadata for diagnostics, never terminal contents.
    pub fn device_name(&self) -> String {
        // SAFETY: context is current per new().
        unsafe { self.gl.get_parameter_string(glow::RENDERER) }
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect()
    }

    /// A lost native context releases its GL objects; do not delete their IDs in another context.
    #[cfg(target_os = "windows")]
    pub(crate) fn abandon_context(&mut self) {
        self.program = None;
        self.vao = None;
        self.buffer = None;
        self.texture = None;
        self.image = None;
        self.frozen = None;
    }

    pub fn begin(&mut self, size: (u32, u32), generation: u64) -> Result<()> {
        let w = i32::try_from(size.0).map_err(|_| "OpenGL viewport exceeds limit")?;
        let h = i32::try_from(size.1).map_err(|_| "OpenGL viewport exceeds limit")?;
        if w == 0 || h == 0 {
            return Err("OpenGL viewport empty");
        }
        self.size = size;
        self.instances.clear();
        self.atlas.use_generation(generation);
        let gl = &self.gl;
        // SAFETY: current context and owned IDs per new(); draws target the window.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, w, h);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::DITHER);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.use_program(self.program);
            gl.uniform_1_i32(self.rgba.as_ref(), 0);
            gl.bind_vertex_array(self.vao);
            gl.bind_buffer(glow::ARRAY_BUFFER, self.buffer);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        }
        self.check()
    }

    pub fn solid(&mut self, rect: Rect, color: u32) -> Result<()> {
        self.quad(rect, [0.5 / EDGE as f32; 4], color)
    }

    pub(crate) fn invert(&mut self, rects: impl IntoIterator<Item = Rect>) -> Result<()> {
        self.flush()?;
        // SAFETY: draw owns the current context's blending state.
        unsafe {
            self.gl.blend_func_separate(
                glow::ONE_MINUS_DST_COLOR,
                glow::ZERO,
                glow::ZERO,
                glow::ONE,
            );
        }
        let result = (|| {
            for rect in rects {
                self.solid(rect, 0xffffff)?;
            }
            self.flush()
        })();
        unsafe {
            self.gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
        }
        result
    }

    pub(crate) fn draw_image(
        &mut self,
        size: (u32, u32),
        pixels: &[u8],
        patches: impl IntoIterator<Item = (Rect, [f32; 4])>,
    ) -> Result<()> {
        let count = u64::from(size.0) * u64::from(size.1);
        if count == 0
            || count > crate::kitty::graphics::decode::MAX_IMAGE_PIXELS as u64
            || count * 4 != pixels.len() as u64
            || i32::try_from(size.0).is_err()
            || i32::try_from(size.1).is_err()
        {
            return Err("invalid OpenGL image");
        }
        self.flush()?;
        // SAFETY: valid bounded RGBA8 slice, current context, explicit unpack state.
        unsafe {
            let image = match self.image {
                Some(texture) => texture,
                None => {
                    let texture = self
                        .gl
                        .create_texture()
                        .map_err(|_| "OpenGL image texture unavailable")?;
                    self.image = Some(texture);
                    texture
                }
            };
            self.bind_rgba_texture(image);
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size.0 as i32,
                size.1 as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(pixels)),
            );
        }
        self.rgba_patches(patches)
    }

    pub(crate) fn release_image(&mut self) {
        // The image store owns retained images. The one GL upload texture is transient.
        if let Some(image) = self.image.take() {
            // SAFETY: owned texture, context current and no queued image draw.
            unsafe {
                self.gl.delete_texture(image);
            }
        }
    }

    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows selection drag is TASK-235")
    )]
    pub(crate) fn freeze_content(&mut self, size: (u32, u32)) -> Result<()> {
        if size.0 != self.size.0 || size.1 > self.size.1 || size.1 == 0 {
            return Err("invalid OpenGL selection geometry");
        }
        self.flush()?;
        // SAFETY: the content occupies the bottom of the current framebuffer;
        // the copy is entirely on the GL side, with no app RAM or readback.
        unsafe {
            let texture = if let Some(texture) = self.frozen {
                texture
            } else {
                let texture = self
                    .gl
                    .create_texture()
                    .map_err(|_| "OpenGL selection texture unavailable")?;
                self.frozen = Some(texture);
                texture
            };
            self.bind_rgba_texture(texture);
            self.gl.copy_tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8,
                0,
                0,
                size.0 as i32,
                size.1 as i32,
                0,
            );
            self.gl.bind_texture(glow::TEXTURE_2D, self.texture);
        }
        self.check()
    }

    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows selection drag is TASK-235")
    )]
    pub(crate) fn draw_frozen(&mut self, rect: Rect) -> Result<()> {
        self.flush()?;
        let texture = self.frozen.ok_or("OpenGL selection texture unavailable")?;
        // SAFETY: private live texture from freeze_content, current context.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        }
        self.rgba_patches([(rect, [0., 1., 1., 0.])])
    }

    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows selection drag is TASK-235")
    )]
    pub(crate) fn release_frozen(&mut self) {
        if let Some(texture) = self.frozen.take() {
            // SAFETY: private texture, context remains current.
            unsafe {
                self.gl.delete_texture(texture);
            }
        }
    }

    unsafe fn bind_rgba_texture(&self, texture: glow::Texture) {
        // SAFETY: current context and live owned texture from caller.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for name in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                self.gl
                    .tex_parameter_i32(glow::TEXTURE_2D, name, glow::NEAREST as i32);
            }
            for name in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                self.gl
                    .tex_parameter_i32(glow::TEXTURE_2D, name, glow::CLAMP_TO_EDGE as i32);
            }
        }
    }

    fn rgba_patches(&mut self, patches: impl IntoIterator<Item = (Rect, [f32; 4])>) -> Result<()> {
        // SAFETY: private program bound since begin; sample the selected RGBA texture.
        unsafe {
            self.gl.uniform_1_i32(self.rgba.as_ref(), 1);
        }
        let result = (|| {
            for (rect, uv) in patches {
                self.quad(rect, uv, 0xffffff)?;
            }
            self.flush()
        })();
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, self.texture);
            self.gl.uniform_1_i32(self.rgba.as_ref(), 0);
        }
        result
    }

    pub fn has_glyph(&self, key: GlyphKey) -> bool {
        self.atlas.glyphs.contains_key(&key)
    }

    /// Upload one alpha mask on a cache miss. Mask rows include any stride padding.
    pub fn upload(
        &mut self,
        key: GlyphKey,
        w: u32,
        h: u32,
        stride: u32,
        mask: &[u8],
    ) -> Result<()> {
        if w > stride
            || stride > EDGE
            || stride.checked_mul(h).map(|n| n as usize) != Some(mask.len())
        {
            return Err("invalid OpenGL glyph mask");
        }
        let rect = match self.atlas.allocate(key, w, h) {
            Some(rect) => rect,
            None => {
                self.flush()?;
                self.atlas.reset();
                self.atlas
                    .allocate(key, w, h)
                    .ok_or("OpenGL glyph exceeds atlas bounds")?
            }
        };
        // SAFETY: unpack state is set in begin; mask has at least stride*h bytes
        // and rect fits the owned texture. Reset unpack stride for the next upload.
        unsafe {
            self.gl
                .pixel_store_i32(glow::UNPACK_ROW_LENGTH, stride as i32);
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                rect.0 as i32,
                rect.1 as i32,
                w as i32,
                h as i32,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(mask)),
            );
            self.gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
        }
        Ok(())
    }

    pub fn glyph(&mut self, key: GlyphKey, rect: Rect, color: u32) -> Result<()> {
        let &(x, y, w, h) = self
            .atlas
            .glyphs
            .get(&key)
            .ok_or("OpenGL glyph unavailable")?;
        if rect.2 > w || rect.3 > h {
            return Err("OpenGL glyph rectangle exceeds mask");
        }
        let d = EDGE as f32;
        self.quad(
            rect,
            [
                x as f32 / d,
                y as f32 / d,
                (x + rect.2) as f32 / d,
                (y + rect.3) as f32 / d,
            ],
            color,
        )
    }

    /// 入批次前套用窗格偏移同裁剪，唔需要額外 framebuffer 或每格 flush。
    pub(crate) fn in_pane(
        &mut self,
        rect: Rect,
        paint: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let previous = self.pane.replace(rect);
        let result = paint(self);
        self.pane = previous;
        result
    }
    fn quad(&mut self, rect: Rect, uv: [f32; 4], color: u32) -> Result<()> {
        let ((x, y, w, h), [u0, v0, u1, v1]) = if let Some(pane) = self.pane {
            let Some(clipped) = pane_quad(pane, rect, uv) else {
                return Ok(());
            };
            clipped
        } else {
            (rect, uv)
        };
        if w == 0 || h == 0 {
            return Ok(());
        }
        if self.instances.len() == MAX_QUADS * FLOATS_PER_QUAD {
            self.flush()?;
        }
        let nx = |x: u32| 2.0 * x as f32 / self.size.0 as f32 - 1.0;
        let ny = |y: u32| 1.0 - 2.0 * y as f32 / self.size.1 as f32;
        let (x0, x1, y0, y1) = (
            nx(x),
            nx(x.saturating_add(w)),
            ny(y),
            ny(y.saturating_add(h)),
        );
        let rgb = [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.0);
        self.instances
            .extend_from_slice(&[x0, y0, x1, y1, u0, v0, u1, v1, rgb[0], rgb[1], rgb[2]]);
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        if !self.instances.is_empty() {
            // SAFETY: f32 has no padding; the byte slice borrows initialized instances
            // and is copied into the current context's owned VBO by GL before return.
            unsafe {
                let bytes = std::slice::from_raw_parts(
                    self.instances.as_ptr().cast::<u8>(),
                    self.instances.len() * size_of::<f32>(),
                );
                self.gl
                    .buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
                self.gl.draw_arrays_instanced(
                    glow::TRIANGLE_STRIP,
                    0,
                    4,
                    (self.instances.len() / FLOATS_PER_QUAD) as i32,
                );
            }
            self.instances.clear();
        }
        self.check()
    }

    fn check(&self) -> Result<()> {
        // SAFETY: current context per new(); no pointers.
        if unsafe { self.gl.get_error() } == glow::NO_ERROR {
            Ok(())
        } else {
            Err("OpenGL drawing failed")
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: current context lifetime contract is established by new().
        unsafe {
            for texture in [self.texture.take(), self.image.take(), self.frozen.take()]
                .into_iter()
                .flatten()
            {
                self.gl.delete_texture(texture);
            }
            if let Some(buffer) = self.buffer.take() {
                self.gl.delete_buffer(buffer);
            }
            if let Some(vao) = self.vao.take() {
                self.gl.delete_vertex_array(vao);
            }
            if let Some(program) = self.program.take() {
                self.gl.delete_program(program);
            }
        }
    }
}

unsafe fn program(gl: &glow::Context, header: &str) -> Result<glow::Program> {
    let stages = [
        (
            glow::VERTEX_SHADER,
            "
            layout(location=0) in vec4 rect;
            layout(location=1) in vec4 uv;
            layout(location=2) in vec3 rgb;
            out vec2 texcoord;
            out vec3 color;
            void main() {
                vec2 corner = vec2(gl_VertexID >> 1, gl_VertexID & 1);
                gl_Position = vec4(mix(rect.xy, rect.zw, corner), 0.0, 1.0);
                texcoord = mix(uv.xy, uv.zw, corner);
                color = rgb;
            }
        ",
        ),
        (
            glow::FRAGMENT_SHADER,
            "
            uniform sampler2D atlas;
            uniform bool rgba;
            in vec2 texcoord;
            in vec3 color;
            out vec4 pixel;
            void main() {
                vec4 t = texture(atlas, texcoord);
                pixel = rgba ? t : vec4(color, t.r);
            }
        ",
        ),
    ];
    // SAFETY: caller has a current context; sources are fixed, no terminal payload.
    unsafe {
        let program = gl
            .create_program()
            .map_err(|_| "OpenGL program unavailable")?;
        for (stage, source) in stages {
            let Ok(shader) = gl.create_shader(stage) else {
                gl.delete_program(program);
                return Err("OpenGL shader unavailable");
            };
            gl.shader_source(shader, &format!("{header}{source}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                gl.delete_shader(shader);
                gl.delete_program(program);
                return Err("OpenGL shader compile failed");
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader); // retained by program until detached/deleted
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            gl.delete_program(program);
            return Err("OpenGL shader link failed");
        }
        Ok(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gl_renderer_reuses_bounded_glyphs_and_falls_back() {
        let mut atlas = Atlas::new();
        let glyph = |glyph| GlyphKey {
            font_instance: 1,
            glyph,
        };
        atlas.use_generation(1);
        let first = atlas.allocate(glyph(1), EDGE, EDGE - 1).unwrap();
        assert_eq!(first, (0, 1, EDGE, EDGE - 1));
        assert_eq!(atlas.glyphs.get(&glyph(1)), Some(&first));
        atlas.use_generation(1);
        assert_eq!(atlas.glyphs.len(), 1);
        assert!(atlas.allocate(glyph(2), 1, 1).is_none());
        atlas.reset();
        assert_eq!(atlas.allocate(glyph(2), EDGE, EDGE - 1), Some(first));
        atlas.use_generation(2);
        assert!(atlas.glyphs.is_empty());
        assert!(atlas.allocate(glyph(1), EDGE + 1, 1).is_none());
        assert!(atlas.allocate(glyph(1), 1, EDGE).is_none());
        for n in 0..MAX_CACHE_ENTRIES as u32 {
            assert!(atlas.allocate(glyph(n), 1, 1).is_some());
        }
        assert!(atlas.allocate(glyph(u32::MAX), 1, 1).is_none());
    }
}

fn pane_quad(
    (left, top, width, height): Rect,
    (x, y, w, h): Rect,
    mut uv: [f32; 4],
) -> Option<(Rect, [f32; 4])> {
    if x >= width || y >= height || w == 0 || h == 0 {
        return None;
    }
    let cw = w.min(width - x);
    let ch = h.min(height - y);
    if cw < w {
        uv[2] = uv[0] + (uv[2] - uv[0]) * cw as f32 / w as f32;
    }
    if ch < h {
        uv[3] = uv[1] + (uv[3] - uv[1]) * ch as f32 / h as f32;
    }
    Some(((left.checked_add(x)?, top.checked_add(y)?, cw, ch), uv))
}

#[test]
fn pane_render_clips_to_visible_rectangles() {
    let pane = (30, 42, 81, 39);
    let uv = [0., 0., 1., 1.];
    assert_eq!(
        pane_quad(pane, (71, 29, 20, 20), uv),
        Some(((101, 71, 10, 10), [0., 0., 0.5, 0.5]))
    );
    assert_eq!(pane_quad(pane, (81, 0, 1, 1), uv), None);
    assert_eq!(pane_quad(pane, (0, 39, 1, 1), uv), None);
    assert_eq!(pane_quad(pane, (0, 0, 81, 39), uv), Some((pane, uv)));
}
