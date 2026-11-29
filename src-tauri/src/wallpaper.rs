//! Keeps one wallpaper window per monitor attached behind the desktop icons.
//!
//! All Win32 work lives in the `desktop-host` crate; this module only owns
//! the Tauri windows and the recovery loop. On non-Windows platforms the
//! wallpaper opens as an ordinary preview window so the renderer can be
//! developed anywhere, and the status says so plainly.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg(windows)]
use desktop_host::{
    model::{discover, monitor_signature},
    win32::{self, Attached, Health, Win32Shell},
    MonitorInfo, RawHwnd, ShellLayout,
};

pub const WALLPAPER_PREFIX: &str = "wallpaper-";

#[derive(Debug, Clone, Serialize)]
pub struct WindowStatus {
    pub label: String,
    pub monitor: String,
    pub rect_in_parent: Option<desktop_host::Rect>,
    pub health: String,
    /// Window handles, for the automated desktop test's diagnostics.
    #[cfg(windows)]
    pub hwnd: isize,
    #[cfg(windows)]
    pub parent: isize,
    /// Whether this wallpaper is drawing, and why not (covered, locked).
    #[cfg(windows)]
    pub activity: win32::Activity,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Status {
    pub platform: String,
    pub windows_build: Option<u32>,
    pub windows_ubr: Option<u32>,
    pub layout: Option<String>,
    pub attached: bool,
    pub last_error: Option<String>,
    pub resyncs: u32,
    pub monitors: Vec<desktop_host::MonitorInfo>,
    pub windows: Vec<WindowStatus>,
    /// What each wallpaper page reports about its own rendering (test evidence
    /// for DPI handling: the canvas must match the monitor's physical pixels).
    pub views: Vec<ViewReport>,
    pub log: Vec<String>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ViewReport {
    /// Filled in by the shell from the calling window, not sent by the page.
    #[serde(default)]
    pub label: String,
    pub monitor: Option<String>,
    pub device_pixel_ratio: f64,
    pub css_width: f64,
    pub css_height: f64,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub resolution: f64,
    pub world_scale: f64,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub max_fps: f64,
}

#[derive(Default)]
struct Inner {
    #[cfg(windows)]
    layout: Option<ShellLayout<RawHwnd>>,
    #[cfg(windows)]
    attached: Vec<(String, MonitorInfo, Attached)>,
    signature: String,
    resyncs: u32,
    /// Bumped whenever the wallpaper windows must be recreated (Explorer
    /// destroyed them, or the monitor count changed). Part of each label,
    /// so a fresh window never collides with a dying one.
    generation: u32,
    /// Explorer destroyed our wallpaper windows. Recreating WebView2 windows
    /// in the same process can hang on Windows 11 24H2 (seen in automated
    /// tests), so the app restarts itself instead: a clean process attaches
    /// within a few seconds.
    relaunch_requested: bool,
    last_error: Option<String>,
    log: VecDeque<String>,
    views: Vec<ViewReport>,
    /// Set while the user asked to detach (e.g. during quit).
    suspended: bool,
    /// After a display change Explorer can keep rebuilding its desktop windows
    /// for a few seconds; one more re-attach at this time catches the end state.
    #[cfg(windows)]
    settle_at: Option<std::time::Instant>,
    /// Last activity sent to each wallpaper window, by label.
    #[cfg(windows)]
    activity: std::collections::HashMap<String, win32::Activity>,
}

#[derive(Default)]
pub struct WallpaperManager {
    inner: Mutex<Inner>,
    /// (window, parent) handles of the attached wallpapers, kept apart from
    /// `inner` so the watchdog thread can check them even while the main
    /// thread is busy (seen during scaling changes on the classic layout).
    handles: Mutex<Vec<(isize, isize)>>,
    /// Ticks seen on the main thread, to notice when it stalls.
    ticks: std::sync::atomic::AtomicU64,
}

fn now_hms() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "{:02}:{:02}:{:02} UTC",
        (secs / 3600) % 24,
        (secs / 60) % 60,
        secs % 60
    )
}

impl Inner {
    fn note(&mut self, msg: impl Into<String>) {
        let line = format!("{} {}", now_hms(), msg.into());
        eprintln!("[wallpaper] {line}");
        self.log.push_back(line);
        while self.log.len() > 60 {
            self.log.pop_front();
        }
        // Keep the test hook current even if a later step stalls.
        write_status_file(self);
    }
}

fn wallpaper_url(index: usize, monitor_json: &str) -> WebviewUrl {
    // The page reads its monitor (including the real DPI) from the query, so
    // it can render at the correct scale even if the webview's own
    // devicePixelRatio is inherited from Explorer's window.
    let q: String = monitor_json
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    WebviewUrl::App(format!("wallpaper.html?index={index}&monitor={q}").into())
}

fn ensure_window(
    app: &AppHandle,
    label: &str,
    index: usize,
    monitor_json: &str,
    preview: bool,
) -> tauri::Result<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(label) {
        return Ok(w);
    }
    let b = WebviewWindowBuilder::new(app, label, wallpaper_url(index, monitor_json))
        .title("Living Worlds wallpaper")
        .visible(preview)
        .focused(false);
    let b = if preview {
        b.inner_size(1280.0, 720.0)
    } else {
        b.decorations(false)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
    };
    b.build()
}

impl WallpaperManager {
    pub fn status(&self) -> Status {
        status_of(&self.inner.lock().unwrap())
    }

    /// Called from the watchdog thread, not the main thread: show any
    /// attached wallpaper that got hidden, without waiting for the main
    /// thread (asynchronous, so it cannot block on a busy window).
    pub fn background_check(&self, last_ticks: &mut u64, stalled_for: &mut u32) {
        let now = self.ticks.load(std::sync::atomic::Ordering::Relaxed);
        if now == *last_ticks {
            *stalled_for += 1;
        } else {
            *stalled_for = 0;
            *last_ticks = now;
        }
        #[cfg(windows)]
        {
            let handles = self.handles.lock().unwrap().clone();
            let mut shown = 0;
            for (h, p) in handles {
                if win32::show_if_hidden(RawHwnd(h), RawHwnd(p)) {
                    shown += 1;
                }
            }
            if shown > 0 || *stalled_for == 3 {
                if let Ok(mut inner) = self.inner.try_lock() {
                    if shown > 0 {
                        inner.note(format!("watchdog thread showed {shown} hidden wallpaper window(s)"));
                    }
                    if *stalled_for == 3 {
                        inner.note("main thread has not run the watchdog for 6 s".to_string());
                    }
                    write_status_file(&inner);
                }
            }
        }
    }

    /// The monitor a wallpaper window is attached to now (pages ask on every
    /// resize; a pushed lw://monitor event can arrive before the page listens).
    pub fn monitor_json(&self, label: &str) -> serde_json::Value {
        #[cfg(windows)]
        {
            let inner = self.inner.lock().unwrap();
            inner
                .attached
                .iter()
                .find(|(l, _, _)| l == label)
                .and_then(|(_, m, _)| serde_json::to_value(m).ok())
                .unwrap_or(serde_json::Value::Null)
        }
        #[cfg(not(windows))]
        {
            let _ = label;
            serde_json::Value::Null
        }
    }

    /// The activity last decided for a wallpaper window (a page asks once it has loaded).
    pub fn activity_json(&self, label: &str) -> serde_json::Value {
        #[cfg(windows)]
        {
            let inner = self.inner.lock().unwrap();
            serde_json::to_value(inner.activity.get(label).cloned().unwrap_or_default()).unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            let _ = label;
            serde_json::json!({ "coveredBy": null, "locked": false, "onBattery": false })
        }
    }

    /// Store what a wallpaper page reports about its rendering.
    pub fn report_view(&self, view: ViewReport) {
        let mut inner = self.inner.lock().unwrap();
        inner.views.retain(|v| v.label != view.label);
        inner.views.push(view);
        // Drop reports of windows that no longer exist.
        #[cfg(windows)]
        {
            let live: Vec<String> = inner.attached.iter().map(|(l, _, _)| l.clone()).collect();
            if !live.is_empty() {
                inner.views.retain(|v| live.contains(&v.label));
            }
        }
        write_status_file(&inner);
    }

    /// Detach everything and stop the recovery loop from re-attaching.
    pub fn suspend(&self, app: &AppHandle) {
        self.handles.lock().unwrap().clear();
        let mut inner = self.inner.lock().unwrap();
        inner.suspended = true;
        #[cfg(windows)]
        {
            for (label, _, a) in inner.attached.drain(..) {
                win32::detach(&a);
                if let Some(w) = app.get_webview_window(&label) {
                    let _ = w.hide();
                }
            }
            win32::refresh_system_wallpaper();
        }
        #[cfg(not(windows))]
        let _ = app;
        inner.note("wallpaper detached; desktop restored");
    }

    pub fn resume(&self, app: &AppHandle) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.suspended = false;
            inner.signature.clear(); // force a full resync
        }
        self.tick(app);
    }

    /// Force a full detach + rediscover + attach.
    pub fn resync_now(&self, app: &AppHandle) {
        self.inner.lock().unwrap().signature.clear();
        self.tick(app);
    }

    /// Called on the main thread at startup and every couple of seconds.
    /// Cheap when nothing changed: a few window-handle checks.
    pub fn tick(&self, app: &AppHandle) {
        self.ticks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut inner = self.inner.lock().unwrap();
        if inner.suspended {
            return;
        }
        #[cfg(windows)]
        {
            let monitors = win32::monitors();
            let sig = monitor_signature(&monitors);
            // Only while the monitor setup is unchanged: otherwise the resync
            // below re-attaches everything to the new monitors.
            let mut fixed = vec![];
            if sig == inner.signature {
                for (label, m, a) in inner.attached.iter_mut() {
                    if win32::enforce_rect(a, m.rect) {
                        fixed.push(label.clone());
                    }
                }
            }
            for label in fixed {
                inner.note(format!("{label} was resized or hidden by someone else; put back on its monitor"));
            }
            self.update_activity(app, &mut inner);
            let healthy = !inner.attached.is_empty()
                && inner.layout.is_some_and(|l| {
                    inner
                        .attached
                        .iter()
                        .all(|(_, _, a)| win32::health(a, &l) == Health::Ok)
                });
            // Explorer can rebuild its desktop windows (seen on the classic
            // layout after a scaling change) and draw the wallpaper in a new
            // WorkerW while ours still exists: then we are attached, healthy,
            // and invisible. Compare with a fresh look at the shell.
            // (inspect only reads; discover would also poke Progman every tick.)
            let fresh_parent = desktop_host::model::ShellApi::find_progman(&Win32Shell)
                .and_then(|p| desktop_host::model::inspect(&Win32Shell, p))
                .map(|l| l.attach_target().parent);
            let moved = fresh_parent.is_some_and(|p| inner.attached.iter().any(|(_, _, a)| a.parent != p));
            let settle = inner.settle_at.is_some_and(|t| std::time::Instant::now() >= t);
            if healthy && !moved && !settle && sig == inner.signature {
                return;
            }
            inner.settle_at = None;
            let reason = if settle && sig == inner.signature {
                "checking again after a display change".to_string()
            } else if moved && sig == inner.signature {
                "Explorer moved the desktop to another window".to_string()
            } else if inner.signature.is_empty() {
                "initial attach".to_string()
            } else if sig != inner.signature {
                "monitor configuration changed".to_string()
            } else {
                let states: Vec<String> = inner
                    .layout
                    .map(|l| {
                        inner
                            .attached
                            .iter()
                            .map(|(lb, _, a)| format!("{lb}={:?}", win32::health(a, &l)))
                            .collect()
                    })
                    .unwrap_or_default();
                format!("attachment lost ({})", states.join(", "))
            };
            let display_change = reason == "monitor configuration changed";
            self.resync(app, &mut inner, monitors, sig, &reason);
            if display_change {
                inner.settle_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(6));
            }
            *self.handles.lock().unwrap() = inner.attached.iter().map(|(_, _, a)| (a.hwnd.0, a.parent.0)).collect();
            write_status_file(&inner);
            if inner.relaunch_requested {
                inner.suspended = true; // no more ticks in this process
                drop(inner);
                relaunch(app);
            }
        }
        #[cfg(not(windows))]
        {
            if inner.signature.is_empty() {
                inner.signature = "preview".into();
                match ensure_window(app, &format!("{WALLPAPER_PREFIX}0"), 0, "{}", true) {
                    Ok(_) => inner.note(format!(
                        "{} is not Windows: opened the wallpaper as a normal preview window",
                        std::env::consts::OS
                    )),
                    Err(e) => inner.last_error = Some(e.to_string()),
                }
            }
        }
    }

    /// Tell each wallpaper window whether it can be seen: covered by a
    /// maximized or fullscreen window, or the session locked, it stops
    /// drawing; on battery it draws at a lower frame rate.
    #[cfg(windows)]
    fn update_activity(&self, app: &AppHandle, inner: &mut Inner) {
        let locked = win32::session_locked();
        let battery = win32::on_battery();
        let pid = std::process::id();
        let mut changes = vec![];
        for (label, m, _) in &inner.attached {
            let a = win32::Activity {
                covered_by: if locked { None } else { win32::covering_window(m.work, pid) },
                locked,
                on_battery: battery,
            };
            if inner.activity.get(label) != Some(&a) {
                changes.push((label.clone(), a));
            }
        }
        for (label, a) in changes {
            if let Some(w) = app.get_webview_window(&label) {
                let _ = tauri::Emitter::emit_to(&w, label.as_str(), "lw://activity", a.clone());
            }
            inner.note(format!(
                "{label}: {}",
                match (&a.covered_by, a.locked) {
                    (_, true) => "session locked, paused".to_string(),
                    (Some(by), _) => format!("covered by {by}, paused"),
                    (None, _) if a.on_battery => "visible, on battery (lower frame rate)".to_string(),
                    _ => "visible, drawing".to_string(),
                }
            ));
            inner.activity.insert(label, a);
            write_status_file(inner);
        }
    }

    #[cfg(windows)]
    fn resync(
        &self,
        app: &AppHandle,
        inner: &mut Inner,
        monitors: Vec<MonitorInfo>,
        sig: String,
        reason: &str,
    ) {
        inner.resyncs += 1;
        inner.note(format!("resync #{}: {reason}", inner.resyncs));

        for (_, _, a) in inner.attached.drain(..) {
            win32::detach(&a);
        }

        let layout = match discover(&Win32Shell) {
            Ok(l) => l,
            Err(e) => {
                // Typical during login or while Explorer restarts. Leave the
                // signature empty so the next tick retries.
                inner.layout = None;
                inner.signature.clear();
                inner.last_error = Some(e.to_string());
                inner.note(format!("discovery failed: {e}; will retry"));
                return;
            }
        };
        inner.layout = Some(layout);
        inner.note(format!("shell layout: {:?}", layout.kind()));

        // Recreate the windows when Explorer destroyed them (it takes child
        // windows down with it when it restarts) or the monitor count changed.
        let mut alive = 0usize;
        for (label, w) in app.webview_windows() {
            if !label.starts_with(WALLPAPER_PREFIX) {
                continue;
            }
            let ok = w
                .hwnd()
                .map(|h| win32::is_window(RawHwnd(h.0 as isize)))
                .unwrap_or(false);
            let current_gen =
                label.starts_with(&format!("{WALLPAPER_PREFIX}{}-", inner.generation));
            if !ok {
                inner.note(format!(
                    "{label} was destroyed together with Explorer's windows; restarting the app"
                ));
                inner.relaunch_requested = true;
                return;
            }
            if current_gen {
                alive += 1;
            } else {
                inner.note(format!("closing {label} (older generation)"));
                let _ = w.destroy();
            }
        }
        if alive != monitors.len() {
            for (label, w) in app.webview_windows() {
                if label.starts_with(WALLPAPER_PREFIX) {
                    let _ = w.destroy();
                }
            }
            inner.generation += 1;
            inner.note(format!(
                "creating {} wallpaper window(s), generation {}",
                monitors.len(),
                inner.generation
            ));
        }

        let mut errors = Vec::new();
        for (i, m) in monitors.iter().enumerate() {
            let label = format!("{WALLPAPER_PREFIX}{}-{i}", inner.generation);
            let mjson = serde_json::to_string(m).unwrap_or_default();
            if app.get_webview_window(&label).is_none() {
                inner.note(format!("building {label}"));
            }
            let window = match ensure_window(app, &label, i, &mjson, false) {
                Ok(w) => w,
                Err(e) => {
                    errors.push(format!("{label}: create failed: {e}"));
                    continue;
                }
            };
            // Tell an already-loaded page about its (possibly new) monitor.
            let _ = tauri::Emitter::emit_to(&window, label.as_str(), "lw://monitor", m.clone());
            let hwnd = match window.hwnd() {
                Ok(h) => RawHwnd(h.0 as isize),
                Err(e) => {
                    errors.push(format!("{label}: no HWND: {e}"));
                    continue;
                }
            };
            match win32::attach(hwnd, layout.attach_target(), m.rect) {
                Ok(a) => {
                    inner.note(format!(
                        "{label} attached on {} at {:?} ({} dpi)",
                        m.device, a.rect_in_parent, m.dpi
                    ));
                    inner.attached.push((label, m.clone(), a));
                }
                Err(e) => errors.push(format!("{label}: {e}")),
            }
        }

        inner.signature = sig;
        inner.last_error = if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        };
        for e in errors {
            inner.note(e);
        }
    }
}

fn status_of(inner: &Inner) -> Status {
    #[allow(unused_mut)]
    let mut s = Status {
        platform: std::env::consts::OS.to_string(),
        resyncs: inner.resyncs,
        last_error: inner.last_error.clone(),
        log: inner.log.iter().cloned().collect(),
        views: inner.views.clone(),
        ..Default::default()
    };
    #[cfg(windows)]
    {
        let (b, u) = win32::windows_build();
        s.windows_build = Some(b);
        s.windows_ubr = Some(u);
        s.monitors = win32::monitors();
        s.layout = inner.layout.map(|l| format!("{:?}", l.kind()));
        s.attached = !inner.attached.is_empty();
        s.windows = inner
            .attached
            .iter()
            .map(|(label, m, a)| WindowStatus {
                label: label.clone(),
                monitor: m.device.clone(),
                rect_in_parent: Some(a.rect_in_parent),
                health: inner
                    .layout
                    .map(|l| format!("{:?}", win32::health(a, &l)))
                    .unwrap_or_else(|| "NoLayout".into()),
                activity: inner.activity.get(label).cloned().unwrap_or_default(),
                hwnd: a.hwnd.0,
                parent: a.parent.0,
            })
            .collect();
    }
    s
}

/// Test hook: when LW_STATUS_FILE is set, write the status as JSON after
/// every resync so automated desktop tests can see what the app decided.
#[cfg_attr(not(windows), allow(dead_code))]
fn write_status_file(inner: &Inner) {
    if let Ok(path) = std::env::var("LW_STATUS_FILE") {
        if let Ok(json) = serde_json::to_string_pretty(&status_of(inner)) {
            let _ = std::fs::write(path, json);
        }
    }
}

/// Start a fresh copy of the app (which waits for this one to exit) and exit.
#[cfg(windows)]
fn relaunch(app: &AppHandle) {
    let me = std::process::id().to_string();
    match std::env::current_exe() {
        Ok(exe) => {
            let spawned = std::process::Command::new(exe)
                .args(["--autostart", "--after", &me])
                .spawn();
            if let Err(e) = spawned {
                eprintln!("[wallpaper] relaunch failed: {e}");
                return;
            }
            app.exit(0);
        }
        Err(e) => eprintln!("[wallpaper] relaunch failed: {e}"),
    }
}
