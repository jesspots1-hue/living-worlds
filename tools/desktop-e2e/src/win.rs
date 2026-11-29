//! Win32 helpers for the desktop end-to-end test: screen capture, real mouse
//! and keyboard input, window/process inspection and UI Automation lookups.

use desktop_host::model::{ShellApi, CLASS_DEFVIEW};
use desktop_host::win32::Win32Shell;
use desktop_host::{RawHwnd, Rect};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Children};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn h(r: RawHwnd) -> HWND {
    HWND(r.0 as *mut core::ffi::c_void)
}
pub fn raw(x: HWND) -> RawHwnd {
    RawHwnd(x.0 as isize)
}

pub fn wait_until<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if start.elapsed() > timeout {
            return None;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

// ---------- screen capture ----------

pub struct Image {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// RGBA, top-down.
    pub rgba: Vec<u8>,
}

pub fn capture_screen() -> Option<Image> {
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if width <= 0 || height <= 0 {
            return None;
        }
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(mem, bmp.into());
        // CAPTUREBLT includes layered windows (our 24H2 wallpaper is layered).
        let ok = BitBlt(
            mem,
            0,
            0,
            width,
            height,
            Some(screen),
            left,
            top,
            SRCCOPY | CAPTUREBLT,
        )
        .is_ok();
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height; // top-down
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        let mut buf = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            height as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !ok || lines == 0 {
            return None;
        }
        for px in buf.as_chunks_mut::<4>().0 {
            px.swap(0, 2); // BGRA -> RGBA
            px[3] = 255;
        }
        Some(Image {
            left,
            top,
            width,
            height,
            rgba: buf,
        })
    }
}

pub fn save_png(img: &Image, path: &std::path::Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(file),
        img.width as u32,
        img.height as u32,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&img.rgba).map_err(|e| e.to_string())
}

/// Fraction of pixels inside `area` (screen coordinates) that differ noticeably.
pub fn diff_fraction(a: &Image, b: &Image, area: Rect) -> f64 {
    if a.width != b.width || a.height != b.height {
        return 1.0;
    }
    let (x0, y0) = ((area.left - a.left).max(0), (area.top - a.top).max(0));
    let (x1, y1) = (
        (area.right - a.left).min(a.width),
        (area.bottom - a.top).min(a.height),
    );
    let (mut changed, mut total) = (0u64, 0u64);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * a.width + x) * 4) as usize;
            let d: i32 = (0..3)
                .map(|k| (a.rgba[i + k] as i32 - b.rgba[i + k] as i32).abs())
                .sum();
            total += 1;
            if d > 24 {
                changed += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        changed as f64 / total as f64
    }
}

// ---------- input ----------

fn mouse(flags: MOUSE_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn move_to(x: i32, y: i32) {
    unsafe {
        let _ = SetCursorPos(x, y);
    }
    sleep_ms(80);
}

pub fn left_click(x: i32, y: i32) {
    move_to(x, y);
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
}

pub fn double_click(x: i32, y: i32) {
    move_to(x, y);
    for _ in 0..2 {
        mouse(MOUSEEVENTF_LEFTDOWN);
        mouse(MOUSEEVENTF_LEFTUP);
        sleep_ms(40);
    }
}

pub fn right_click(x: i32, y: i32) {
    move_to(x, y);
    mouse(MOUSEEVENTF_RIGHTDOWN);
    mouse(MOUSEEVENTF_RIGHTUP);
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    }
}

/// Press a chord such as Win+D.
pub fn chord(keys: &[VIRTUAL_KEY]) {
    let mut seq: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).collect();
    seq.extend(keys.iter().rev().map(|k| key(*k, true)));
    unsafe {
        SendInput(&seq, std::mem::size_of::<INPUT>() as i32);
    }
    sleep_ms(150);
}

pub fn press_escape() {
    chord(&[VK_ESCAPE]);
}

// ---------- windows & processes ----------

pub fn window_pid(x: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(x, Some(&mut pid));
    }
    pid
}

pub fn class_of(x: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(x, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn window_rect(x: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(x, &mut r);
    }
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

pub fn root_of_point(x: i32, y: i32) -> (HWND, HWND) {
    unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        (hit, GetAncestor(hit, GA_ROOT))
    }
}

pub fn find_top(class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowW(class, PCWSTR::null()) }
        .ok()
        .filter(|x| !x.is_invalid())
}

pub fn tray() -> Option<HWND> {
    find_top(w!("Shell_TrayWnd"))
}

pub fn progman() -> Option<HWND> {
    find_top(w!("Progman"))
}

/// The desktop icon list view (SysListView32 inside SHELLDLL_DefView).
pub fn desktop_listview() -> Option<HWND> {
    let shell = Win32Shell;
    let mut hosts: Vec<RawHwnd> = shell.children(None).into_iter().map(|(x, _)| x).collect();
    if let Some(p) = progman() {
        hosts.insert(0, raw(p));
    }
    for host in hosts {
        if let Some((dv, _)) = shell
            .children(Some(host))
            .into_iter()
            .find(|(_, c)| c == CLASS_DEFVIEW)
        {
            if let Some((lv, _)) = shell
                .children(Some(dv))
                .into_iter()
                .find(|(_, c)| c == "SysListView32")
            {
                return Some(h(lv));
            }
        }
    }
    None
}

struct EnumCtx {
    pids: Vec<u32>,
    out: Vec<HWND>,
}

unsafe extern "system" fn enum_cb(x: HWND, l: LPARAM) -> BOOL {
    let ctx = &mut *(l.0 as *mut EnumCtx);
    if ctx.pids.contains(&window_pid(x)) {
        ctx.out.push(x);
    }
    BOOL(1)
}

/// Visible top-level windows owned by any of `pids`.
pub fn top_level_windows_of(pids: &[u32]) -> Vec<HWND> {
    let mut ctx = EnumCtx {
        pids: pids.to_vec(),
        out: vec![],
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut EnumCtx as isize));
    }
    ctx.out
        .into_iter()
        .filter(|x| unsafe { IsWindowVisible(*x).as_bool() })
        .collect()
}

/// Every window owned by `pid` that is parented somewhere inside the shell
/// (children of Progman or of a top-level WorkerW).
pub fn shell_children_of(pid: u32) -> Vec<(HWND, HWND)> {
    let shell = Win32Shell;
    let mut out = vec![];
    for (top, class) in shell.children(None) {
        if class == "Progman" || class == "WorkerW" {
            for (c, _) in shell.children(Some(top)) {
                if window_pid(h(c)) == pid {
                    out.push((h(c), h(top)));
                }
            }
        }
    }
    out
}

pub fn visible(x: HWND) -> bool {
    unsafe { IsWindowVisible(x).as_bool() }
}

pub fn post_close(x: HWND) {
    unsafe {
        let _ = PostMessageW(Some(x), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn visible_context_menu() -> bool {
    find_top(w!("#32768")).is_some_and(visible)
}

/// Every running process (pid, executable name).
pub fn all_processes() -> Vec<(u32, String)> {
    let mut out = vec![];
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                    out.push((
                        e.th32ProcessID,
                        String::from_utf16_lossy(&e.szExeFile[..len]),
                    ));
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    out
}

/// pid plus all descendant process ids (WebView2 runs in child processes).
pub fn process_tree(root: u32) -> Vec<(u32, String)> {
    let mut all: Vec<(u32, u32, String)> = vec![];
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                    all.push((
                        e.th32ProcessID,
                        e.th32ParentProcessID,
                        String::from_utf16_lossy(&e.szExeFile[..len]),
                    ));
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    let mut keep = vec![root];
    let mut changed = true;
    while changed {
        changed = false;
        for (pid, parent, _) in &all {
            if keep.contains(parent) && !keep.contains(pid) {
                keep.push(*pid);
                changed = true;
            }
        }
    }
    all.into_iter()
        .filter(|(p, _, _)| keep.contains(p))
        .map(|(p, _, n)| (p, n))
        .collect()
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// (total CPU time in 100ns units, working set bytes) for one process.
pub fn process_usage(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut e, mut k, mut u) = Default::default();
        let times = GetProcessTimes(hp, &mut c, &mut e, &mut k, &mut u).ok();
        let mut mem = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let memok = K32GetProcessMemoryInfo(hp, &mut mem, mem.cb).as_bool();
        let _ = CloseHandle(hp);
        times?;
        Some((
            ft(k) + ft(u),
            if memok { mem.WorkingSetSize as u64 } else { 0 },
        ))
    }
}

// ---------- UI Automation ----------

/// Screen rectangle of the desktop icon whose label starts with `prefix`.
pub fn desktop_icon_rect(prefix: &str) -> Result<Rect, String> {
    let lv = desktop_listview().ok_or("desktop icon list view not found")?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("UIAutomation: {e}"))?;
        let el = uia.ElementFromHandle(lv).map_err(|e| e.to_string())?;
        let cond = uia.CreateTrueCondition().map_err(|e| e.to_string())?;
        let items = el
            .FindAll(TreeScope_Children, &cond)
            .map_err(|e| e.to_string())?;
        let mut names = vec![];
        for i in 0..items.Length().unwrap_or(0) {
            let it = items.GetElement(i).map_err(|e| e.to_string())?;
            let name = it.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            if name.starts_with(prefix) {
                let r = it.CurrentBoundingRectangle().map_err(|e| e.to_string())?;
                return Ok(Rect {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                });
            }
            names.push(name);
        }
        let _ = uia.as_raw();
        Err(format!("icon '{prefix}' not found; desktop has {names:?}"))
    }
}

/// Start button location on the taskbar, if it can be found.
pub fn start_button_rect() -> Option<Rect> {
    let t = tray()?;
    let shell = Win32Shell;
    // Windows 10 / Server 2022: a "Start" child window.
    if let Some((s, _)) = shell
        .children(Some(raw(t)))
        .into_iter()
        .find(|(_, c)| c == "Start")
    {
        return Some(window_rect(h(s)));
    }
    // Windows 11 / Server 2025: XAML taskbar; Start sits at the left of the
    // centred or left-aligned icon group. Fall back to UIA by AutomationId.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let el = uia.ElementFromHandle(t).ok()?;
        let cond = uia
            .CreatePropertyCondition(
                windows::Win32::UI::Accessibility::UIA_AutomationIdPropertyId,
                &windows::Win32::System::Variant::VARIANT::from(windows::core::BSTR::from(
                    "StartButton",
                )),
            )
            .ok()?;
        let found = el
            .FindFirst(
                windows::Win32::UI::Accessibility::TreeScope_Descendants,
                &cond,
            )
            .ok()?;
        let r = found.CurrentBoundingRectangle().ok()?;
        Some(Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        })
    }
}

pub const VK_WIN: VIRTUAL_KEY = VK_LWIN;
pub const VK_D: VIRTUAL_KEY = VIRTUAL_KEY(b'D' as u16);
pub const VK_M: VIRTUAL_KEY = VIRTUAL_KEY(b'M' as u16);

/// Change the primary display resolution (returns the previous size).
pub type Size = (u32, u32);

pub fn change_resolution() -> Result<(Size, Size), String> {
    unsafe {
        let mut cur = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut cur).as_bool() {
            return Err("cannot read current display mode".into());
        }
        let before = (cur.dmPelsWidth, cur.dmPelsHeight);
        let mut i = 0;
        let mut candidate: Option<DEVMODEW> = None;
        loop {
            let mut m = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_DISPLAY_SETTINGS_MODE(i), &mut m)
                .as_bool()
            {
                break;
            }
            i += 1;
            if m.dmBitsPerPel == cur.dmBitsPerPel
                && m.dmPelsWidth >= 1024
                && m.dmPelsHeight >= 720
                && (m.dmPelsWidth, m.dmPelsHeight) != before
            {
                // Prefer a clearly different size.
                let better = candidate.is_none_or(|c| {
                    (m.dmPelsWidth as i64 - before.0 as i64).abs()
                        > (c.dmPelsWidth as i64 - before.0 as i64).abs()
                });
                if better {
                    candidate = Some(m);
                }
            }
        }
        let mut m = candidate.ok_or("no alternative display mode available")?;
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        let r = ChangeDisplaySettingsExW(PCWSTR::null(), Some(&m), None, CDS_TYPE(0), None);
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("ChangeDisplaySettingsEx returned {}", r.0));
        }
        Ok((before, (m.dmPelsWidth, m.dmPelsHeight)))
    }
}

pub fn restore_resolution() {
    unsafe {
        let _ = ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None);
    }
}

/// Fraction of (almost) pure white pixels in `area`: a webview that has not
/// painted yet shows up as a white rectangle.
pub fn near_white_fraction(img: &Image, area: Rect) -> f64 {
    let (x0, y0) = ((area.left - img.left).max(0), (area.top - img.top).max(0));
    let (x1, y1) = (
        (area.right - img.left).min(img.width),
        (area.bottom - img.top).min(img.height),
    );
    let (mut white, mut total) = (0u64, 0u64);
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let i = ((y * img.width + x) * 4) as usize;
            total += 1;
            if img.rgba[i] > 245 && img.rgba[i + 1] > 245 && img.rgba[i + 2] > 245 {
                white += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        white as f64 / total as f64
    }
}

/// Process ids of every running Living Worlds instance.
pub fn app_pids() -> Vec<u32> {
    all_processes()
        .into_iter()
        .filter(|(_, n)| n.eq_ignore_ascii_case("living-worlds.exe"))
        .map(|(p, _)| p)
        .collect()
}

// ---------- display scaling (DPI) per monitor ----------
//
// Windows' Settings app changes the scale of one display live, without a
// sign-out, through DisplayConfigSetDeviceInfo with an undocumented request
// type (-4, get is -3). The value is an index relative to the recommended
// scale, in the steps below. Used only by this test tool.

use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes,
    QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{LUID, POINTL};

const DPI_STEPS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const GET_DPI_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-3);
const SET_DPI_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-4);

#[repr(C)]
struct DpiGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min: i32,
    cur: i32,
    max: i32,
}

#[repr(C)]
struct DpiSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    cur: i32,
}

/// Active display sources: (GDI device name like `\\.\DISPLAY1`, adapter, source id).
fn display_sources() -> Vec<(String, LUID, u32)> {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
            return vec![];
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            paths.as_mut_ptr(),
            &mut nm,
            modes.as_mut_ptr(),
            None,
        )
        .is_err()
        {
            return vec![];
        }
        paths.truncate(np as usize);
        let mut out = vec![];
        for p in paths {
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            name.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            name.header.adapterId = p.sourceInfo.adapterId;
            name.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut name.header) != 0 {
                continue;
            }
            let len = name
                .viewGdiDeviceName
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(32);
            let dev = String::from_utf16_lossy(&name.viewGdiDeviceName[..len]);
            if !out.iter().any(|(d, _, _): &(String, LUID, u32)| *d == dev) {
                out.push((dev, p.sourceInfo.adapterId, p.sourceInfo.id));
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DpiScale {
    /// Percentages.
    pub current: u32,
    pub recommended: u32,
    pub max: u32,
}

fn dpi_raw(device: &str) -> Option<(LUID, u32, DpiGet)> {
    let (_, adapter, id) = display_sources()
        .into_iter()
        .find(|(d, _, _)| d.eq_ignore_ascii_case(device))?;
    unsafe {
        let mut g = DpiGet {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: GET_DPI_SCALE,
                size: std::mem::size_of::<DpiGet>() as u32,
                adapterId: adapter,
                id,
            },
            min: 0,
            cur: 0,
            max: 0,
        };
        (DisplayConfigGetDeviceInfo(&mut g.header) == 0).then_some((adapter, id, g))
    }
}

pub fn get_dpi_scale(device: &str) -> Option<DpiScale> {
    let (_, _, g) = dpi_raw(device)?;
    let at = |rel: i32| {
        DPI_STEPS
            .get((rel - g.min).max(0) as usize)
            .copied()
            .unwrap_or(100)
    };
    Some(DpiScale {
        current: at(g.cur.clamp(g.min, g.max)),
        recommended: at(0),
        max: at(g.max),
    })
}

/// Set a display's scale; returns the percentage actually requested (clamped to what the display allows).
pub fn set_dpi_scale(device: &str, percent: u32) -> Result<u32, String> {
    let (adapter, id, g) =
        dpi_raw(device).ok_or_else(|| format!("no scale information for {device}"))?;
    let idx = DPI_STEPS.iter().rposition(|s| *s <= percent).unwrap_or(0) as i32;
    let rel = (idx + g.min).clamp(g.min, g.max);
    let applied = DPI_STEPS[(rel - g.min) as usize];
    let s = DpiSet {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: SET_DPI_SCALE,
            size: std::mem::size_of::<DpiSet>() as u32,
            adapterId: adapter,
            id,
        },
        cur: rel,
    };
    let rc = unsafe { DisplayConfigSetDeviceInfo(&s.header) };
    if rc != 0 {
        return Err(format!("DisplayConfigSetDeviceInfo returned {rc}"));
    }
    Ok(applied)
}

// ---------- display modes for any monitor ----------

fn device_w(device: &str) -> Vec<u16> {
    device.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Switch a display to its largest mode (same colour depth). Returns the new size.
pub fn set_largest_mode(device: &str) -> Result<Size, String> {
    let dev = device_w(device);
    unsafe {
        let mut cur = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if !EnumDisplaySettingsW(PCWSTR(dev.as_ptr()), ENUM_CURRENT_SETTINGS, &mut cur).as_bool() {
            return Err(format!("cannot read the mode of {device}"));
        }
        let mut best: Option<DEVMODEW> = None;
        let mut i = 0;
        loop {
            let mut m = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !EnumDisplaySettingsW(PCWSTR(dev.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(i), &mut m)
                .as_bool()
            {
                break;
            }
            i += 1;
            // Stay at or below 1920x1200 so screenshots stay small and every runner can do it.
            if m.dmBitsPerPel == cur.dmBitsPerPel
                && m.dmPelsWidth <= 1920
                && m.dmPelsHeight <= 1200
                && best
                    .is_none_or(|b| m.dmPelsWidth * m.dmPelsHeight > b.dmPelsWidth * b.dmPelsHeight)
            {
                best = Some(m);
            }
        }
        let mut m = best.ok_or("no display modes")?;
        if (m.dmPelsWidth, m.dmPelsHeight) == (cur.dmPelsWidth, cur.dmPelsHeight) {
            return Ok((m.dmPelsWidth, m.dmPelsHeight));
        }
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        let r = ChangeDisplaySettingsExW(PCWSTR(dev.as_ptr()), Some(&m), None, CDS_TYPE(0), None);
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "ChangeDisplaySettingsEx({device}) returned {}",
                r.0
            ));
        }
        Ok((m.dmPelsWidth, m.dmPelsHeight))
    }
}

/// Move a (non-primary) display in the virtual desktop, e.g. to the left of the primary.
pub fn set_display_position(device: &str, x: i32, y: i32) -> Result<(), String> {
    let dev = device_w(device);
    unsafe {
        let mut m = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if !EnumDisplaySettingsW(PCWSTR(dev.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).as_bool() {
            return Err(format!("cannot read the mode of {device}"));
        }
        // Keep the current size: applying from the registry would otherwise
        // restore an older resolution.
        m.dmFields = DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT;
        m.Anonymous1.Anonymous2.dmPosition = POINTL { x, y };
        let r = ChangeDisplaySettingsExW(
            PCWSTR(dev.as_ptr()),
            Some(&m),
            None,
            CDS_UPDATEREGISTRY | CDS_NORESET,
            None,
        );
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "ChangeDisplaySettingsEx({device}, position) returned {}",
                r.0
            ));
        }
        let r = ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None);
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("applying the new layout returned {}", r.0));
        }
        Ok(())
    }
}

// ---------- virtual second monitor ----------

/// Add or remove a virtual monitor with the driver tool the CI workflow
/// installed (path in LW_VDISPLAY). Err when no driver is available.
pub fn virtual_display(enable: bool) -> Result<String, String> {
    let tool = std::env::var("LW_VDISPLAY")
        .map_err(|_| "no virtual display driver installed (LW_VDISPLAY not set)".to_string())?;
    let path = std::path::Path::new(&tool);
    let mut child = std::process::Command::new(path)
        .args(["enableidd", if enable { "1" } else { "0" }])
        .current_dir(path.parent().unwrap_or(std::path::Path::new(".")))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {tool}: {e}"))?;
    let done = wait_until(Duration::from_secs(60), || child.try_wait().ok().flatten());
    if done.is_none() {
        let _ = child.kill();
        return Err("the virtual display tool did not finish within 60 s".into());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()
        + &String::from_utf8_lossy(&out.stderr))
}

/// The secondary taskbar on a monitor, if Windows shows one there.
pub fn secondary_taskbars() -> Vec<HWND> {
    let mut out = vec![];
    let mut after: Option<HWND> = None;
    unsafe {
        while let Ok(hw) = FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null())
        {
            if hw.0.is_null() {
                break;
            }
            out.push(hw);
            after = Some(hw);
        }
    }
    out
}

pub fn is_window(x: HWND) -> bool {
    unsafe { IsWindow(Some(x)).as_bool() }
}

/// The parent window, or None for a top-level window.
pub fn parent_of(x: HWND) -> Option<HWND> {
    unsafe { GetParent(x).ok().filter(|p| !p.is_invalid()) }
}
