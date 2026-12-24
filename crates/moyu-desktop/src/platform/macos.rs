use super::{DesktopPointerEvent, SingleInstanceGuard};
use objc2_app_kit::{NSView, NSWindow, NSWindowCollectionBehavior, NSWindowOcclusionState};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

pub fn acquire_single_instance(_wallpaper_mode: bool) -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard { _lock_path: None })
}

pub struct MacosWallpaper {
    wallpaper_mode: bool,
}

impl MacosWallpaper {
    pub fn attach(window: &Window, wallpaper_mode: bool) -> Result<Self, String> {
        if wallpaper_mode {
            if let Some(ns_win) = get_ns_window(window) {
                // CGWindowLevelForKey(kCGDesktopWindowLevelKey) == -2147483623; +1 sits right above static wallpaper, behind desktop icons
                ns_win.setLevel(-2147483622);
                ns_win.setCollectionBehavior(
                    NSWindowCollectionBehavior::CanJoinAllSpaces
                        | NSWindowCollectionBehavior::Stationary
                        | NSWindowCollectionBehavior::IgnoresCycle,
                );
                ns_win.setHasShadow(false);
            }
        }
        Ok(Self { wallpaper_mode })
    }

    /// Real macOS occlusion check via `NSWindow.occlusionState` (returns true when covered by fullscreen Space or minimized).
    pub fn is_occluded(&self, window: &Window) -> bool {
        if window.is_minimized().unwrap_or(false) {
            return true;
        }
        if let Some(ns_win) = get_ns_window(window) {
            let state = ns_win.occlusionState();
            return !state.contains(NSWindowOcclusionState::Visible);
        }
        let _ = self.wallpaper_mode;
        false
    }

    pub fn poll_desktop_events(&mut self) -> Vec<DesktopPointerEvent> {
        Vec::new()
    }
}

fn get_ns_window(window: &Window) -> Option<objc2::rc::Retained<NSWindow>> {
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::AppKit(h) => unsafe {
            let view_ptr = h.ns_view.as_ptr() as *const NSView;
            let view = &*view_ptr;
            view.window()
        },
        _ => None,
    }
}
