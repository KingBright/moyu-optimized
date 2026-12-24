use super::{DesktopPointerEvent, SingleInstanceGuard};
use winit::window::Window;

pub fn acquire_single_instance(_wallpaper_mode: bool) -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard { _lock_path: None })
}

pub struct LinuxWallpaper;

impl LinuxWallpaper {
    pub fn attach(_window: &Window, _wallpaper_mode: bool) -> Result<Self, String> {
        Ok(Self)
    }

    pub fn is_occluded(&self, window: &Window) -> bool {
        window.is_minimized().unwrap_or(false)
    }

    pub fn poll_desktop_events(&mut self) -> Vec<DesktopPointerEvent> {
        Vec::new()
    }
}
