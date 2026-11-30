//! Windows presentation policy, independent of Win32 for deterministic tests.
use crate::window::WindowSize;

#[cfg(target_os = "windows")]
mod native;
#[cfg(target_os = "windows")]
pub use native::Window;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
struct FrameState {
    size: Option<WindowSize>,
    dirty: bool,
    error: Option<&'static str>,
}

impl FrameState {
    fn configure(&mut self, size: Option<WindowSize>) -> Result<()> {
        if size.is_some_and(|s| u64::from(s.width()) * u64::from(s.height()) > 4 * 1024 * 1024) {
            self.error = Some("Windows OpenGL surface exceeds pixel limit");
            return Err(self.error.unwrap());
        }
        if size != self.size {
            self.size = size;
            self.dirty = true;
        }
        Ok(())
    }

    fn damage(&mut self) {
        self.dirty = true;
    }

    fn paint(&mut self, draw: impl FnOnce(WindowSize) -> Result<()>) -> Result<bool> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let Some(size) = self.size.filter(|_| self.dirty) else {
            return Ok(false);
        };
        if let Err(error) = draw(size) {
            self.error = Some(error);
            return Err(error);
        }
        self.dirty = false;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_gl_context_preserves_renderer_lifecycle() {
        let size = WindowSize::new(800, 600).unwrap();
        let mut state = FrameState::default();
        let mut frames = Vec::new();
        assert!(
            !state
                .paint(|_| panic!("zero-sized surface rendered"))
                .unwrap()
        );
        state.configure(Some(size)).unwrap();
        assert!(
            state
                .paint(|size| {
                    frames.push(size);
                    Ok(())
                })
                .unwrap()
        );
        assert!(!state.paint(|_| panic!("idle surface rendered")).unwrap());
        state.configure(Some(size)).unwrap();
        assert!(!state.paint(|_| panic!("unchanged size rendered")).unwrap());
        state.configure(None).unwrap();
        state.damage();
        assert!(
            !state
                .paint(|_| panic!("minimized surface rendered"))
                .unwrap()
        );
        let resized = WindowSize::new(1200, 900).unwrap();
        state.configure(Some(resized)).unwrap();
        assert!(
            state
                .paint(|size| {
                    frames.push(size);
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(frames, [size, resized]);
        assert!(
            state
                .configure(Some(WindowSize::new(4096, 4096).unwrap()))
                .is_err()
        );

        for failure in ["current", "resize", "draw", "swap"] {
            let mut state = FrameState::default();
            state.configure(Some(size)).unwrap();
            let mut calls = Vec::new();
            assert_eq!(
                state.paint(|_| {
                    for operation in ["current", "resize", "draw", "swap"] {
                        calls.push(operation);
                        if operation == failure {
                            return Err(failure);
                        }
                    }
                    Ok(())
                }),
                Err(failure)
            );
            assert_eq!(calls.last(), Some(&failure));
            state.damage();
            assert_eq!(
                state.paint(|_| panic!("failed context reused")),
                Err(failure)
            );
        }
    }
}
