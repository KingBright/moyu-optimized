use super::{DesktopPointerEvent, SingleInstanceGuard};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use windows::core::{PCWSTR, w};
use windows::Win32::Foundation::{BOOL, CloseHandle, COLORREF, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Shell::{
    QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EnumWindows, FindWindowExW, FindWindowW, GWL_EXSTYLE,
    GWL_STYLE, GetClassNameW, GetLayeredWindowAttributes, GetMessageW, GetWindowLongW,
    GetWindowRect, HWND_BOTTOM, IsIconic, IsWindowVisible, LWA_ALPHA, MSG, MSLLHOOKSTRUCT,
    SMTO_NORMAL, SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageTimeoutW, SetParent, SetWindowLongW,
    SetWindowPos, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WS_BORDER, WS_CAPTION, WS_CHILD, WS_CLIPSIBLINGS,
    WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_THICKFRAME,
    WS_VISIBLE, WindowFromPoint,
};
use winit::window::Window;

const ERROR_ALREADY_EXISTS: u32 = 183;

pub fn acquire_single_instance(wallpaper_mode: bool) -> Option<SingleInstanceGuard> {
    unsafe {
        let name = if wallpaper_mode {
            w!("Local\\MoYuNativeWallpaper")
        } else {
            w!("Local\\MoYuNativeWindow")
        };
        let handle = CreateMutexW(None, false, name).ok()?;
        if GetLastError().0 == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(SingleInstanceGuard { _handle: handle.0 as isize })
    }
}

static HOOK_TX: OnceLock<Sender<DesktopPointerEvent>> = OnceLock::new();
static WALLPAPER_HWND: OnceLock<isize> = OnceLock::new();

pub struct WindowsWallpaper {
    hwnd: HWND,
    wallpaper_mode: bool,
    rx: Option<Receiver<DesktopPointerEvent>>,
}

impl WindowsWallpaper {
    pub fn attach(window: &Window, wallpaper_mode: bool) -> Result<Self, String> {
        let hwnd = extract_hwnd(window)?;
        let mut rx = None;

        if wallpaper_mode {
            attach_behind_desktop_icons(hwnd)?;
            let _ = WALLPAPER_HWND.set(hwnd.0 as isize);
            let (tx, recv) = mpsc::channel();
            if HOOK_TX.set(tx).is_ok() {
                std::thread::spawn(|| unsafe {
                    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), None, 0);
                    if let Ok(hh) = hook {
                        let mut msg = MSG::default();
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                        let _ = UnhookWindowsHookEx(hh);
                    }
                });
            }
            rx = Some(recv);
        }

        Ok(Self { hwnd, wallpaper_mode, rx })
    }

    pub fn poll_desktop_events(&mut self) -> Vec<DesktopPointerEvent> {
        let mut out = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                out.push(ev);
            }
        }
        out
    }

    /// True Z-order rectangle-subtraction occlusion engine:
    /// 1. Fullscreen D3D / Presentation / Busy -> occluded
    /// 2. Minimized -> occluded
    /// 3. Walk ALL visible, non-cloaked, opaque top-level windows front-to-back and subtract their
    ///    DWM extended frame bounds from this monitor's work area.
    ///    When 0 uncovered pixels remain (even if split-screen, multi-monitor focus elsewhere,
    ///    or small Task Manager focused on top of a maximized browser), returns `true` -> 0% GPU!
    pub fn is_occluded(&self, _window: &Window) -> bool {
        unsafe {
            if !self.wallpaper_mode {
                return IsIconic(self.hwnd).as_bool() || !IsWindowVisible(self.hwnd).as_bool();
            }

            // 1. Check Windows full-screen / busy notification state
            if let Ok(state) = SHQueryUserNotificationState() {
                if state != QUNS_ACCEPTS_NOTIFICATIONS {
                    return true;
                }
            }

            // 2. Determine work area of the monitor hosting our wallpaper window
            let mon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return false;
            }
            let work = mi.rcWork;
            if work.right <= work.left || work.bottom <= work.top {
                return true;
            }

            struct OcclusionCtx {
                self_hwnd: HWND,
                uncovered: Vec<RECT>,
            }

            let mut ctx = OcclusionCtx {
                self_hwnd: self.hwnd,
                uncovered: vec![work],
            };

            unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
                unsafe {
                    let ctx = &mut *(lparam.0 as *mut OcclusionCtx);
                    if ctx.uncovered.is_empty() {
                        return BOOL(0); // Completely covered -> stop early!
                    }
                    if hwnd == ctx.self_hwnd {
                        return BOOL(1);
                    }
                    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                        return BOOL(1);
                    }
                    // Skip DWM-cloaked UWP/virtual-desktop windows
                    let mut cloaked: u32 = 0;
                    if DwmGetWindowAttribute(
                        hwnd,
                        DWMWA_CLOAKED,
                        &mut cloaked as *mut u32 as *mut _,
                        std::mem::size_of::<u32>() as u32,
                    )
                    .is_ok()
                        && cloaked != 0
                    {
                        return BOOL(1);
                    }
                    // Skip desktop shell & taskbar windows
                    if is_shell_or_desktop_class(hwnd) {
                        return BOOL(1);
                    }
                    // Skip translucent layered windows
                    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    if (ex & WS_EX_LAYERED.0) != 0 {
                        let mut cr = COLORREF(0);
                        let mut alpha = 255u8;
                        let mut flags = Default::default();
                        if GetLayeredWindowAttributes(hwnd, Some(&mut cr), Some(&mut alpha), Some(&mut flags)).is_ok()
                            && (flags.0 & LWA_ALPHA.0) != 0
                            && alpha < 250
                        {
                            return BOOL(1);
                        }
                    }

                    // Get visual bounds via DWM (excludes invisible Win10/11 drop-shadow margins)
                    let mut rect = RECT::default();
                    if DwmGetWindowAttribute(
                        hwnd,
                        DWMWA_EXTENDED_FRAME_BOUNDS,
                        &mut rect as *mut RECT as *mut _,
                        std::mem::size_of::<RECT>() as u32,
                    )
                    .is_err()
                    {
                        if GetWindowRect(hwnd, &mut rect).is_err() {
                            return BOOL(1);
                        }
                    }
                    if rect.right <= rect.left || rect.bottom <= rect.top {
                        return BOOL(1);
                    }

                    subtract_rect_from_list(&mut ctx.uncovered, rect);
                    BOOL(if ctx.uncovered.is_empty() { 0 } else { 1 })
                }
            }

            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut OcclusionCtx as isize));
            ctx.uncovered.is_empty()
        }
    }
}

fn extract_hwnd(window: &Window) -> Result<HWND, String> {
    let handle = window
        .window_handle()
        .map_err(|e| format!("window_handle failed: {e}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Ok(HWND(h.hwnd.get() as *mut _)),
        other => Err(format!("expected Win32 handle, got {other:?}")),
    }
}

/// Supports both Win10 / Win11 23H2 (`WorkerW` sibling) and Win11 24H2 (`Progman` layered child).
/// Deliberately avoids `WS_EX_LAYERED` so DX12/DX11 Flip Model presents directly with zero DWM copy!
fn attach_behind_desktop_icons(hwnd: HWND) -> Result<(), String> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None)
            .map_err(|e| format!("FindWindowW(Progman) failed: {e}"))?;
        let mut _res = 0usize;
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0x0D), LPARAM(0x01), SMTO_NORMAL, 1000, Some(&mut _res));

        // Find WorkerW sibling behind SHELLDLL_DefView (Win10 / Win11 23H2)
        let mut target_parent = progman;
        let def_view = FindWindowExW(progman, HWND::default(), w!("SHELLDLL_DefView"), None).ok();
        if def_view.is_some() {
            // Win11 24H2: check for WorkerW child inside Progman
            if let Ok(worker_child) = FindWindowExW(progman, HWND::default(), w!("WorkerW"), None) {
                target_parent = worker_child;
            }
        } else {
            struct FindCtx {
                worker: HWND,
            }
            let mut fctx = FindCtx { worker: HWND::default() };
            unsafe extern "system" fn find_worker(top: HWND, lparam: LPARAM) -> BOOL {
                unsafe {
                    if FindWindowExW(top, HWND::default(), w!("SHELLDLL_DefView"), None).is_ok() {
                        if let Ok(w) = FindWindowExW(HWND::default(), top, w!("WorkerW"), None) {
                            (*(lparam.0 as *mut FindCtx)).worker = w;
                            return BOOL(0);
                        }
                    }
                    BOOL(1)
                }
            }
            let _ = EnumWindows(Some(find_worker), LPARAM(&mut fctx as *mut FindCtx as isize));
            if !fctx.worker.0.is_null() {
                target_parent = fctx.worker;
            }
        }

        // Convert to pure child window WITHOUT WS_EX_LAYERED!
        let mut style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        style &= !(WS_CAPTION.0 | WS_THICKFRAME.0 | WS_BORDER.0 | WS_POPUP.0);
        style |= WS_CHILD.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0;
        SetWindowLongW(hwnd, GWL_STYLE, style as i32);

        let mut ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        ex &= !(WS_EX_APPWINDOW.0 | WS_EX_LAYERED.0);
        ex |= WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex as i32);

        let _ = SetParent(hwnd, target_parent);

        // Size to cover full target monitor / parent client rect
        let mut pr = RECT::default();
        let _ = GetWindowRect(target_parent, &mut pr);
        let w = (pr.right - pr.left).max(1);
        let h = (pr.bottom - pr.top).max(1);
        let _ = SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        Ok(())
    }
}

unsafe fn is_shell_or_desktop_class(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    if n == 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&buf[..n]);
    matches!(
        name.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "SHELLDLL_DefView"
            | "SysListView32"
            | "Windows.UI.Core.CoreWindow"
    )
}

/// Exact 2D rectangle subtraction: removes `cover` from every rect in `list` (splits into up to 4 remainders).
fn subtract_rect_from_list(list: &mut Vec<RECT>, cover: RECT) {
    let mut next = Vec::with_capacity(list.len() + 4);
    for r in list.drain(..) {
        // No overlap
        if cover.right <= r.left || cover.left >= r.right || cover.bottom <= r.top || cover.top >= r.bottom {
            next.push(r);
            continue;
        }
        // Top strip
        if cover.top > r.top {
            next.push(RECT { left: r.left, top: r.top, right: r.right, bottom: cover.top });
        }
        // Bottom strip
        if cover.bottom < r.bottom {
            next.push(RECT { left: r.left, top: cover.bottom, right: r.right, bottom: r.bottom });
        }
        let mid_top = r.top.max(cover.top);
        let mid_bot = r.bottom.min(cover.bottom);
        if mid_bot > mid_top {
            // Left strip
            if cover.left > r.left {
                next.push(RECT { left: r.left, top: mid_top, right: cover.left, bottom: mid_bot });
            }
            // Right strip
            if cover.right < r.right {
                next.push(RECT { left: cover.right, top: mid_top, right: r.right, bottom: mid_bot });
            }
        }
    }
    // Cap fragmentation in pathological multi-window cases
    if next.len() > 64 {
        next.truncate(64);
    }
    *list = next;
}

unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            let msg = wparam.0 as u32;
            if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP || msg == WM_MOUSEMOVE {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let hit = WindowFromPoint(info.pt);
                if !hit.0.is_null() && is_shell_or_desktop_class(hit) {
                    if let (Some(&raw_hwnd), Some(tx)) = (WALLPAPER_HWND.get(), HOOK_TX.get()) {
                        let mut pt = POINT { x: info.pt.x, y: info.pt.y };
                        let _ = ScreenToClient(HWND(raw_hwnd as *mut _), &mut pt);
                        let ev = match msg {
                            WM_LBUTTONDOWN => DesktopPointerEvent::Down { x: pt.x as f32, y: pt.y as f32 },
                            WM_LBUTTONUP => DesktopPointerEvent::Up,
                            _ => DesktopPointerEvent::Move { x: pt.x as f32, y: pt.y as f32 },
                        };
                        let _ = tx.send(ev);
                    }
                }
            }
        }
        let _ = GetAsyncKeyState(0);
        CallNextHookEx(None, code, wparam, lparam)
    }
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VAL: PCWSTR = w!("MoYuNative");

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = Default::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut hkey)
            .ok()
            .map_err(|e| format!("RegOpenKeyExW failed: {e}"))?;
        let res = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\" --wallpaper", exe.display());
            let mut wide: Vec<u16> = cmd.encode_utf16().collect();
            wide.push(0);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, RUN_VAL, 0, REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("RegSetValueExW failed: {e}"))
        } else {
            let _ = RegDeleteValueW(hkey, RUN_VAL);
            Ok(())
        };
        let _ = RegCloseKey(hkey);
        res
    }
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = Default::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let ok = RegQueryValueExW(hkey, RUN_VAL, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}
