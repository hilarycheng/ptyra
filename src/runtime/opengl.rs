//! Linux presentation only. The terminal renderer owns no native window handles.
use super::Result;
use crate::renderer::opengl::Renderer;
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version},
    display::{Display, DisplayApiPreference},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use std::{num::NonZeroU32, ptr::NonNull};
use wayland_client::{Connection, Proxy, protocol::wl_surface::WlSurface};

pub(super) struct Window {
    draw: Option<Renderer>,
    context: PossiblyCurrentContext,
    egl_surface: Surface<WindowSurface>,
    size: (u32, u32),
    reported: bool,
    // Pin the display and keep the proxy alive until all EGL state is destroyed.
    _connection: Connection,
    _surface: WlSurface,
}

fn dimensions((w, h): (u32, u32)) -> Result<(NonZeroU32, NonZeroU32)> {
    Ok((
        NonZeroU32::new(w).ok_or("invalid OpenGL window width")?,
        NonZeroU32::new(h).ok_or("invalid OpenGL window height")?,
    ))
}

impl Window {
    pub(super) fn new(
        connection: &Connection,
        surface: &WlSurface,
        size: (u32, u32),
    ) -> Result<Self> {
        let connection_ptr = NonNull::new(connection.backend().display_ptr().cast())
            .ok_or("native Wayland display unavailable")?;
        let surface_ptr = NonNull::new(surface.id().as_ptr().cast())
            .ok_or("native Wayland surface unavailable")?;
        let (w, h) = dimensions(size)?;
        let raw_display = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(connection_ptr));
        let raw_window = RawWindowHandle::Wayland(WaylandWindowHandle::new(surface_ptr));
        // SAFETY: both native objects belong to this same live connection and
        // remain valid until Window drops; all EGL operations stay on this thread.
        let (display, egl_surface, context) = unsafe {
            let display = Display::new(raw_display, DisplayApiPreference::Egl)
                .map_err(|_| "Wayland EGL display unavailable")?;
            let template = ConfigTemplateBuilder::new().with_alpha_size(8).build();
            let mut configs = display
                .find_configs(template)
                .map_err(|_| "Wayland EGL config unavailable")?;
            let config = configs
                .find(|c| c.api().contains(glutin::config::Api::GLES3))
                .ok_or("Wayland EGL GLES 3 config unavailable")?;
            let attributes = ContextAttributesBuilder::new()
                .with_context_api(ContextApi::Gles(Some(Version::new(3, 0))))
                .build(Some(raw_window));
            let context = display
                .create_context(&config, &attributes)
                .map_err(|_| "Wayland EGL context unavailable")?;
            let attributes =
                SurfaceAttributesBuilder::<WindowSurface>::new().build(raw_window, w, h);
            let egl_surface = display
                .create_window_surface(&config, &attributes)
                .map_err(|_| "Wayland EGL window unavailable")?;
            let context = context
                .make_current(&egl_surface)
                .map_err(|_| "Wayland EGL context cannot become current")?;
            drop(configs);
            (display, egl_surface, context)
        };
        let mut this = Self {
            draw: None,
            context,
            egl_surface,
            size,
            reported: false,
            _connection: connection.clone(),
            _surface: surface.clone(),
        };
        // The Wayland frame callback already limits repaint submissions.
        let _ = this
            .egl_surface
            .set_swap_interval(&this.context, SwapInterval::DontWait);
        // SAFETY: context is current and stays current until draw is dropped.
        this.draw = Some(unsafe {
            Renderer::new(glow::Context::from_loader_function_cstr(|name| {
                display.get_proc_address(name)
            }))?
        });
        Ok(this)
    }

    pub(super) fn begin(&mut self, size: (u32, u32), generation: u64) -> Result<&mut Renderer> {
        if size != self.size {
            let (w, h) = dimensions(size)?;
            self.egl_surface.resize(&self.context, w, h);
            self.size = size;
        }
        let draw = self.draw.as_mut().ok_or("OpenGL renderer unavailable")?;
        draw.begin(size, generation)?;
        Ok(draw)
    }

    pub(super) fn present(&mut self) -> Result<()> {
        self.egl_surface
            .swap_buffers(&self.context)
            .map_err(|_| "Wayland EGL swap failed")?;
        if !self.reported {
            eprintln!(
                "Ptyra renderer: OpenGL active ({})",
                self.draw
                    .as_ref()
                    .map_or_else(String::new, Renderer::device_name)
            );
            self.reported = true;
        }
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        drop(self.draw.take());
        let _ = self.context.make_not_current_in_place();
    }
}
