use winit::window::Window;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
mod linux;

#[derive(Debug, Clone, Copy)]
pub enum DesktopPointerEvent {
    Move { x: f32, y: f32 },
    Down { x: f32, y: f32 },
    Up,
}

pub struct SingleInstanceGuard {
    #[cfg(target_os = "windows")]
    _handle: isize,
    #[cfg(not(target_os = "windows"))]
    _lock_path: Option<std::path::PathBuf>,
}

pub fn acquire_single_instance(wallpaper_mode: bool) -> Option<SingleInstanceGuard> {
    #[cfg(target_os = "windows")]
    {
        windows::acquire_single_instance(wallpaper_mode)
    }
    #[cfg(target_os = "macos")]
    {
        macos::acquire_single_instance(wallpaper_mode)
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        linux::acquire_single_instance(wallpaper_mode)
    }
}

pub struct PlatformWallpaper {
    #[cfg(target_os = "windows")]
    inner: windows::WindowsWallpaper,
    #[cfg(target_os = "macos")]
    inner: macos::MacosWallpaper,
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    inner: linux::LinuxWallpaper,
}

impl PlatformWallpaper {
    pub fn attach(window: &Window, wallpaper_mode: bool) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            Ok(Self { inner: windows::WindowsWallpaper::attach(window, wallpaper_mode)? })
        }
        #[cfg(target_os = "macos")]
        {
            Ok(Self { inner: macos::MacosWallpaper::attach(window, wallpaper_mode)? })
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            Ok(Self { inner: linux::LinuxWallpaper::attach(window, wallpaper_mode)? })
        }
    }

    /// True Z-order occlusion / screen-lock / display-off detection.
    /// Returns `true` when the wallpaper/window has 0 visible pixels -> suspend GPU & audio to 0%!
    pub fn is_occluded(&self, window: &Window) -> bool {
        self.inner.is_occluded(window)
    }

    /// Poll forwarded desktop pointer events (when embedded behind desktop icons).
    pub fn poll_desktop_events(&mut self) -> Vec<DesktopPointerEvent> {
        self.inner.poll_desktop_events()
    }

    pub fn set_autostart(enabled: bool) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            windows::set_autostart(enabled)
        }
        #[cfg(target_os = "macos")]
        {
            let _ = enabled;
            Ok(())
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = enabled;
            Ok(())
        }
    }

    pub fn is_autostart_enabled() -> bool {
        #[cfg(target_os = "windows")]
        {
            windows::is_autostart_enabled()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }
}
