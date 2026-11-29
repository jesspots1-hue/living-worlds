//! Win32 implementation: real window tree access, attach and detach.
//!
//! Threading: call `attach`/`detach` on the thread that owns the window (the
//! Tauri main thread). Parenting a window into Explorer's tree joins the
//! input queues of our UI thread and Explorer's desktop thread, so that
//! thread must never block for long.

use crate::model::{
    child_rect, AttachTarget, MonitorInfo, Rect, ShellApi, ShellLayout, CLASS_PROGMAN,
    MSG_SPAWN_WORKERW,
};
use crate::RawHwnd;
use serde::Serialize;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW,
};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const MONITORINFOF_PRIMARY: u32 = 1;
const SPAWN_TIMEOUT_MS: u32 = 1000;

fn hwnd(h: RawHwnd) -> HWND {
    HWND(h.0 as *mut core::ffi::c_void)
}

fn raw(h: HWND) -> RawHwnd {
    RawHwnd(h.0 as isize)
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The live Windows shell.
pub struct Win32Shell;

impl ShellApi for Win32Shell {
    type Handle = RawHwnd;

    fn find_progman(&self) -> Option<RawHwnd> {
        let wide: Vec<u16> = CLASS_PROGMAN.encode_utf16().chain(Some(0)).collect();
        unsafe { FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null()) }
            .ok()
            .filter(|h| !h.is_invalid())
            .map(raw)
    }

    fn request_workerw(&self, progman: RawHwnd, wparam: usize, lparam: isize) {
        let mut result = 0usize;
        unsafe {
            SendMessageTimeoutW(
                hwnd(progman),
                MSG_SPAWN_WORKERW,
                WPARAM(wparam),
                LPARAM(lparam),
                SMTO_NORMAL | SMTO_ABORTIFHUNG,
                SPAWN_TIMEOUT_MS,
                Some(&mut result),
            );
        }
    }

    fn children(&self, parent: Option<RawHwnd>) -> Vec<(RawHwnd, String)> {
        // FindWindowEx walks direct children (or top-level windows) in
        // z-order, top to bottom, which is exactly what discovery needs.
        let parent = parent.map(hwnd);
        let mut out = Vec::new();
        let mut after: Option<HWND> = None;
        loop {
            let next = unsafe { FindWindowExW(parent, after, PCWSTR::null(), PCWSTR::null()) };
            match next {
                Ok(h) if !h.is_invalid() => {
                    out.push((raw(h), class_name(h)));
                    after = Some(h);
                }
                _ => break,
            }
            if out.len() > 10_000 {
                break; // defensive: never spin on a pathological tree
            }
        }
        out
    }
}

/// State needed to undo an attach.
#[derive(Debug, Clone, Serialize)]
pub struct Attached {
    pub hwnd: RawHwnd,
    pub parent: RawHwnd,
    pub rect_in_parent: Rect,
    original_style: isize,
    original_ex_style: isize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Health {
    Ok,
    /// Explorer restarted or recreated its windows: the parent is gone.
    ParentGone,
    /// Something reparented our window.
    WrongParent,
    /// Still parented, but Explorer's own wallpaper is drawn above us or we
    /// ended up above the icons (raised layout only).
    WrongZOrder,
    /// The parent still exists but Explorer hid it (seen on the classic
    /// layout after a scaling change, when Explorer swaps its WorkerW).
    ParentHidden,
}

/// Parent `window` behind the desktop icons, covering `monitor`.
pub fn attach(
    window: RawHwnd,
    target: AttachTarget<RawHwnd>,
    monitor: Rect,
) -> Result<Attached, String> {
    let h = hwnd(window);
    let parent = hwnd(target.parent);
    unsafe {
        let original_style = GetWindowLongPtrW(h, GWL_STYLE);
        let original_ex_style = GetWindowLongPtrW(h, GWL_EXSTYLE);

        // Per SetParent docs: clear WS_POPUP and set WS_CHILD *before*
        // reparenting a top-level window.
        let strip = (WS_POPUP
            | WS_CAPTION
            | WS_THICKFRAME
            | WS_SYSMENU
            | WS_MINIMIZEBOX
            | WS_MAXIMIZEBOX)
            .0 as isize;
        let style =
            (original_style & !strip) | (WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN).0 as isize;
        SetWindowLongPtrW(h, GWL_STYLE, style);

        let mut ex = (original_ex_style & !(WS_EX_APPWINDOW.0 as isize))
            | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 as isize;
        if target.layered {
            ex |= WS_EX_LAYERED.0 as isize;
        }
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex);

        SetParent(h, Some(parent)).map_err(|e| format!("SetParent failed: {e}"))?;

        if target.layered {
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)
                .map_err(|e| format!("SetLayeredWindowAttributes failed: {e}"))?;
        }

        let mut origin = POINT { x: 0, y: 0 };
        let _ = ClientToScreen(parent, &mut origin);
        let r = child_rect(monitor, (origin.x, origin.y));

        // hWndInsertAfter = DefView places us directly *below* the icons.
        let insert_after = target.place_below.map(hwnd).unwrap_or(HWND_TOP);
        SetWindowPos(
            h,
            Some(insert_after),
            r.left,
            r.top,
            r.width(),
            r.height(),
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )
        .map_err(|e| format!("SetWindowPos failed: {e}"))?;

        if let Some(below) = target.keep_below_us {
            // Explorer's own wallpaper WorkerW goes to the bottom of Progman's
            // children, under every one of our per-monitor windows.
            let _ = SetWindowPos(
                hwnd(below),
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }

        Ok(Attached {
            hwnd: window,
            parent: target.parent,
            rect_in_parent: r,
            original_style,
            original_ex_style,
        })
    }
}

/// Wait (up to `timeout_ms`) for another process to exit. Used when the app
/// restarts itself, so the new copy does not meet the old one.
pub fn wait_for_process_exit(pid: u32, timeout_ms: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, timeout_ms);
            let _ = CloseHandle(h);
        }
    }
}

/// Whether a window handle still refers to a live window. Explorer destroys
/// our wallpaper windows together with its own when it restarts.
pub fn is_window(h: RawHwnd) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}

/// Check that an attached window is still where we put it.
pub fn health(a: &Attached, layout: &ShellLayout<RawHwnd>) -> Health {
    let h = hwnd(a.hwnd);
    unsafe {
        if !IsWindow(Some(hwnd(a.parent))).as_bool() {
            return Health::ParentGone;
        }
        match GetParent(h) {
            Ok(p) if raw(p) == a.parent => {}
            _ => return Health::WrongParent,
        }
        if !IsWindowVisible(hwnd(a.parent)).as_bool() {
            return Health::ParentHidden;
        }
    }
    if let ShellLayout::Raised {
        progman,
        defview,
        workerw,
    } = *layout
    {
        let order: Vec<RawHwnd> = Win32Shell
            .children(Some(progman))
            .into_iter()
            .map(|(h, _)| h)
            .collect();
        let pos = |x: RawHwnd| order.iter().position(|h| *h == x);
        match (pos(defview), pos(a.hwnd), pos(workerw)) {
            (Some(d), Some(me), Some(wk)) if d < me && me < wk => {}
            (Some(d), Some(me), None) if d < me => {}
            _ => return Health::WrongZOrder,
        }
    }
    Health::Ok
}

/// Move an attached window to a new monitor rectangle (resolution / DPI /
/// arrangement change) without reparenting.
pub fn reposition(a: &mut Attached, monitor: Rect) -> Result<(), String> {
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        let _ = ClientToScreen(hwnd(a.parent), &mut origin);
    }
    let r = child_rect(monitor, (origin.x, origin.y));
    unsafe {
        SetWindowPos(
            hwnd(a.hwnd),
            None,
            r.left,
            r.top,
            r.width(),
            r.height(),
            SWP_NOACTIVATE | SWP_NOZORDER,
        )
        .map_err(|e| format!("SetWindowPos failed: {e}"))?;
    }
    a.rect_in_parent = r;
    Ok(())
}

/// Put an attached window back on its monitor (and on screen) if something
/// resized, moved or hid it. Compares in screen coordinates against the
/// monitor and recomputes the position from the parent's current origin, so
/// it also follows Explorer moving or resizing its own window. Returns true
/// when it had to correct the window.
pub fn enforce_rect(a: &mut Attached, monitor: Rect) -> bool {
    let h = hwnd(a.hwnd);
    let mut fixed = false;
    let mut origin = POINT { x: 0, y: 0 };
    let mut wr = RECT::default();
    unsafe {
        // Something (seen on the classic layout after a scaling change) can
        // hide our window while it stays parented: show it without activating.
        if !IsWindowVisible(h).as_bool() && IsWindowVisible(hwnd(a.parent)).as_bool() {
            let _ = ShowWindow(h, SW_SHOWNA);
            fixed = true;
        }
        let _ = ClientToScreen(hwnd(a.parent), &mut origin);
        if GetWindowRect(h, &mut wr).is_err() {
            return fixed;
        }
    }
    let on_screen = Rect { left: wr.left, top: wr.top, right: wr.right, bottom: wr.bottom };
    if on_screen == monitor {
        return fixed;
    }
    let r = child_rect(monitor, (origin.x, origin.y));
    unsafe {
        let _ = SetWindowPos(h, None, r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE | SWP_NOZORDER);
    }
    a.rect_in_parent = r;
    true
}

/// From any thread: if `window` lost its visibility while its parent is
/// visible, show it again asynchronously (never blocks on the window's
/// thread). Returns true when it did.
pub fn show_if_hidden(window: RawHwnd, parent: RawHwnd) -> bool {
    let h = hwnd(window);
    unsafe {
        if IsWindow(Some(h)).as_bool() && !IsWindowVisible(h).as_bool() && IsWindowVisible(hwnd(parent)).as_bool() {
            let _ = ShowWindowAsync(h, SW_SHOWNA);
            return true;
        }
    }
    false
}

/// Undo `attach`: back to a hidden top-level window.
pub fn detach(a: &Attached) {
    let h = hwnd(a.hwnd);
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
        let _ = SetParent(h, None);
        SetWindowLongPtrW(h, GWL_STYLE, a.original_style & !(WS_VISIBLE.0 as isize));
        SetWindowLongPtrW(h, GWL_EXSTYLE, a.original_ex_style);
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Ask Explorer to repaint the user's normal wallpaper (used after detach so
/// the last rendered frame does not linger).
pub fn refresh_system_wallpaper() {
    let mut buf = [0u16; 1024];
    unsafe {
        if SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            let _ = SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                Some(buf.as_mut_ptr() as *mut _),
                SPIF_SENDCHANGE,
            );
        }
    }
}

unsafe extern "system" fn monitor_cb(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let out = &mut *(data.0 as *mut Vec<MonitorInfo>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(m, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = info.monitorInfo.rcMonitor;
        let wk = info.monitorInfo.rcWork;
        let len = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        out.push(MonitorInfo {
            device: String::from_utf16_lossy(&info.szDevice[..len]),
            rect: Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            work: Rect {
                left: wk.left,
                top: wk.top,
                right: wk.right,
                bottom: wk.bottom,
            },
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            dpi: dx,
        });
    }
    BOOL(1)
}

/// For standalone tools: make this process per-monitor DPI aware so monitor
/// coordinates are physical pixels. (Tauri/tao already does this for the app.)
pub fn ensure_per_monitor_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// All monitors in physical pixels. The process must be per-monitor DPI
/// aware (Tauri's manifest sets PerMonitorV2) for these to be physical.
pub fn monitors() -> Vec<MonitorInfo> {
    let mut out: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_cb),
            LPARAM(&mut out as *mut Vec<MonitorInfo> as isize),
        );
    }
    out
}

/// Windows build and update revision, e.g. (26100, 2314). 24H2 is 26100.
pub fn windows_build() -> (u32, u32) {
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let mut build = 0u32;
    unsafe {
        let mut buf = [0u16; 32];
        let mut size = (buf.len() * 2) as u32;
        if RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
        .is_ok()
        {
            let len = buf.iter().position(|c| *c == 0).unwrap_or(0);
            build = String::from_utf16_lossy(&buf[..len]).parse().unwrap_or(0);
        }
        let mut ubr = 0u32;
        let mut size = 4u32;
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            w!("UBR"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut ubr as *mut u32 as *mut _),
            Some(&mut size),
        );
        (build, ubr)
    }
}

/// Registered message Explorer broadcasts when the taskbar is (re)created,
/// i.e. after an Explorer restart.
pub fn taskbar_created_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}

/// Snapshot of the shell windows for diagnostics (class names only; no
/// window titles or content are read).
#[derive(Debug, Serialize)]
pub struct TreeNode {
    pub hwnd: isize,
    pub class: String,
    pub children: Vec<TreeNode>,
}

pub fn shell_tree() -> Vec<TreeNode> {
    let shell = Win32Shell;
    let interesting = |c: &str| c == "Progman" || c == "WorkerW";
    fn walk(shell: &Win32Shell, h: RawHwnd, class: String, depth: u32) -> TreeNode {
        let children = if depth < 3 {
            shell
                .children(Some(h))
                .into_iter()
                .map(|(c, cls)| walk(shell, c, cls, depth + 1))
                .collect()
        } else {
            vec![]
        };
        TreeNode {
            hwnd: h.0,
            class,
            children,
        }
    }
    shell
        .children(None)
        .into_iter()
        .filter(|(_, c)| interesting(c))
        .map(|(h, c)| walk(&shell, h, c, 0))
        .collect()
}

// ---------------------------------------------------------------- activity

/// Why a wallpaper need not draw right now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// A window fills this monitor (a maximized or fullscreen app): the
    /// wallpaper cannot be seen, so it stops drawing.
    pub covered_by: Option<String>,
    /// The session is locked (or on the secure desktop).
    pub locked: bool,
    /// Running on battery: draw at a lower frame rate.
    pub on_battery: bool,
}

impl Activity {
    pub fn paused(&self) -> bool {
        self.covered_by.is_some() || self.locked
    }
}

/// Window classes that belong to the desktop itself and never count as covering it.
const SHELL_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "SHELLDLL_DefView"];

/// The top-level, visible, not minimized window whose rectangle covers all of
/// `monitor` (pass the work area: a maximized window leaves the taskbar free), if any, by class and title. Only the windows above the desktop
/// in z-order are looked at, front to back.
pub fn covering_window(monitor: Rect, own_pid: u32) -> Option<String> {
    unsafe {
        let mut h = GetTopWindow(None).ok()?;
        loop {
            if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                let class = class_name(h);
                if SHELL_CLASSES.contains(&class.as_str()) {
                    // Reached the desktop: nothing above it covers the monitor.
                    if class == "Progman" || class == "WorkerW" {
                        return None;
                    }
                } else {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(h, Some(&mut pid));
                    let mut r = RECT::default();
                    let cloaked = is_cloaked(h);
                    if pid != own_pid
                        && !cloaked
                        && GetWindowRect(h, &mut r).is_ok()
                        && r.left <= monitor.left
                        && r.top <= monitor.top
                        && r.right >= monitor.right
                        && r.bottom >= monitor.bottom
                    {
                        return Some(class);
                    }
                }
            }
            match GetWindow(h, GW_HWNDNEXT) {
                Ok(n) if !n.is_invalid() => h = n,
                _ => return None,
            }
        }
    }
}

/// UWP frames and windows on other virtual desktops are "cloaked": visible
/// by style but not on screen.
fn is_cloaked(h: HWND) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let mut v = 0u32;
    unsafe {
        DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut u32 as *mut _, 4).is_ok() && v != 0
    }
}

/// True while the workstation is locked: the input desktop cannot be opened
/// (it is the secure Winlogon desktop).
pub fn session_locked() -> bool {
    use windows::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_ACCESS_FLAGS};
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(0x0100)) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                false
            }
            Err(_) => true,
        }
    }
}

/// True when the machine runs on battery (a laptop unplugged).
pub fn on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.ACLineStatus == 0 }
}
