//! Selection presentation consumes the owned Tab range without mutating terminal cells.
type Result<T> = std::result::Result<T, &'static str>;
use crate::{
    geometry::Scale,
    renderer::{
        CellLayout,
        overlay::{OverlayCommand, overlay_commands},
    },
    tabs::Tab,
    window::WindowSize,
};

pub(crate) fn commands<P>(
    tab: &Tab<P>,
    size: (u32, u32),
    cell: (u32, u32),
) -> Result<Vec<crate::damage::Rect>> {
    let layout = CellLayout::new(
        WindowSize::new(size.0, size.1).map_err(|_| "invalid selection size")?,
        Scale::new(1).unwrap(),
        f64::from(cell.0),
        f64::from(cell.1),
    )
    .map_err(|_| "invalid selection layout")?;
    let snapshot = tab
        .selection_overlay_snapshot()
        .ok_or("terminal unavailable")?;
    Ok(overlay_commands(snapshot, &layout, None)
        .map_err(|_| "invalid selection overlay")?
        .filter_map(|command| match command {
            OverlayCommand::Selection { rect } => Some(rect),
            _ => None,
        })
        .collect())
}

pub(crate) fn draw_gl<P>(
    tab: &Tab<P>,
    size: (u32, u32),
    cell: (u32, u32),
    origin: u32,
    draw: &mut crate::renderer::opengl::Renderer,
) -> Result<()> {
    if tab
        .selection_overlay_snapshot()
        .and_then(|s| s.content.selection)
        .is_none()
    {
        return Ok(());
    }
    draw.invert(commands(tab, size, cell)?.into_iter().map(|rect| {
        (
            rect.x as u32,
            rect.y as u32 + origin,
            rect.width,
            rect.height,
        )
    }))
}
