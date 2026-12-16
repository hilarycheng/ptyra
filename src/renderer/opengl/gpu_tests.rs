//! One pixel oracle for Linux GLES/GL and native Windows GL.
use super::Renderer;
use crate::{
    TabId,
    config::Config,
    renderer::raster::{Raster, fill},
    terminal::Terminal,
};
use ab_glyph::FontVec;
use glow::HasContext;

pub(crate) struct Fixture {
    pub raster: Raster,
    terminal: Terminal,
}

impl Fixture {
    pub fn new() -> Self {
        let fonts = [
            include_bytes!("../../../tests/fixtures/fallback-primary.ttf").as_slice(),
            include_bytes!("../../../tests/fixtures/fallback-cjk.ttf").as_slice(),
            include_bytes!("../../../tests/fixtures/fallback-mark.ttf").as_slice(),
        ]
        .map(|font| FontVec::try_from_vec(font.to_vec()).unwrap());
        Self::with_raster(Raster::new(fonts.into(), &Config::default()).unwrap())
    }

    pub fn with_raster(raster: Raster) -> Self {
        let mut terminal = Terminal::with_scrollback(TabId(1), 4, 10, 0).unwrap();
        terminal
            .feed(
                TabId(1),
                "\x1b[41;1mA中e\u{301}\x1b[0m\r\n\x1b[4;36mA中".as_bytes(),
            )
            .unwrap();
        Self { raster, terminal }
    }

    // SAFETY: the caller keeps this renderer's context current until readback finishes.
    pub unsafe fn draw_and_check(
        &mut self,
        draw: &mut Renderer,
        read: &glow::Context,
        size: (u32, u32),
    ) {
        let mut cpu = vec![0; (size.0 * size.1 * 4) as usize];
        self.raster
            .draw(&self.terminal, size, &mut cpu, true, true)
            .unwrap();
        self.raster
            .draw_gl(&self.terminal, size, 0, draw, (true, true))
            .unwrap();
        let overlay = (2, size.1 - 12, 20, 8);
        draw.solid(overlay, 0xabcdef).unwrap();
        fill(&mut cpu, size, overlay, 0xabcdef);
        draw.invert([overlay]).unwrap();
        fill(&mut cpu, size, overlay, 0x543210);
        let image = (size.0 - 12, size.1 - 12, 8, 8);
        draw.draw_image((1, 1), &[210, 30, 70, 255], [(image, [0., 0., 1., 1.])])
            .unwrap();
        fill(&mut cpu, size, image, 0xd21e46);
        let pane = (size.0 / 2, 2, 7, 5);
        draw.in_pane(pane, |draw| draw.solid((0, 0, 50, 30), 0x36ab80))
            .unwrap();
        fill(&mut cpu, size, pane, 0x36ab80);
        draw.freeze_content(size).unwrap();
        draw.begin(size, self.raster.glyph_generation()).unwrap();
        draw.draw_frozen((0, 0, size.0, size.1)).unwrap();
        draw.flush().unwrap();
        let mut pixels = vec![0; cpu.len()];
        unsafe {
            read.read_pixels(
                0,
                0,
                size.0 as i32,
                size.1 as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
            assert_eq!(read.get_error(), glow::NO_ERROR);
        }
        let width = size.0 as usize * 4;
        for (y, (cpu_row, gl_row)) in cpu
            .chunks_exact(width)
            .zip(pixels.chunks_exact(width).rev())
            .enumerate()
        {
            for (x, (cpu, gl)) in cpu_row
                .chunks_exact(4)
                .zip(gl_row.chunks_exact(4))
                .enumerate()
            {
                let src = u32::from_ne_bytes(cpu.try_into().unwrap());
                for (shift, channel) in [16, 8, 0, 24].into_iter().zip(gl) {
                    // One rounding unit per mask layer: base glyph + combining mark.
                    let tolerance = if shift == 24 { 0 } else { 2 };
                    assert!(
                        ((src >> shift) as u8).abs_diff(*channel) <= tolerance,
                        "at {x},{y}: CPU {src:#010x}, GL {gl:?}, shift {shift}"
                    );
                }
            }
        }
        draw.release_image();
        draw.release_frozen();
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires Mesa EGL device/pbuffer support; run with LIBGL_ALWAYS_SOFTWARE=1 if needed"]
fn opengl_profiles_match_cpu_terminal_pixels() {
    use glutin::{
        api::egl::{device::Device, display::Display},
        config::{Api, ConfigSurfaceTypes, ConfigTemplateBuilder},
        context::{ContextApi, ContextAttributesBuilder, GlProfile, Version},
        prelude::*,
        surface::{PbufferSurface, SurfaceAttributesBuilder},
    };
    let device = Device::query_devices()
        .expect("EGL device query")
        .find(|device| device.extensions().contains("EGL_MESA_device_software"))
        .expect("Mesa software EGL device");
    let size = (192u32, 96u32);
    let mut fixture = Fixture::new();
    for (api, context_api) in [
        (Api::GLES3, ContextApi::Gles(Some(Version::new(3, 0)))),
        (Api::OPENGL, ContextApi::OpenGl(Some(Version::new(3, 3)))),
    ] {
        // SAFETY: offscreen display has no borrowed native-window handles;
        // the context stays current until both GL wrappers are dropped.
        unsafe {
            let display = Display::with_device(&device, None).unwrap();
            let template = ConfigTemplateBuilder::new()
                .with_surface_type(ConfigSurfaceTypes::PBUFFER)
                .with_api(api)
                .with_alpha_size(8)
                .build();
            let config = display.find_configs(template).unwrap().next().unwrap();
            let mut attrs = ContextAttributesBuilder::new().with_context_api(context_api);
            if api == Api::OPENGL {
                attrs = attrs.with_profile(GlProfile::Core);
            }
            let surface = display
                .create_pbuffer_surface(
                    &config,
                    &SurfaceAttributesBuilder::<PbufferSurface>::new()
                        .build(size.0.try_into().unwrap(), size.1.try_into().unwrap()),
                )
                .unwrap();
            let context = display
                .create_context(&config, &attrs.build(None))
                .unwrap()
                .make_current(&surface)
                .unwrap();
            let load = || glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s));
            let read = load();
            let mut draw = Renderer::new(load()).unwrap();
            for scale in [1, 1, 2, 1] {
                fixture.raster.set_scale(scale);
                draw.begin(size, fixture.raster.glyph_generation()).unwrap();
                fixture.draw_and_check(&mut draw, &read, size);
            }
            drop(draw);
            drop(read);
            context.make_not_current().unwrap();
        }
    }
}
