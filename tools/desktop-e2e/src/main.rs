//! `desktop-e2e`: automated Phase 0 checks on a real, signed-in Windows
//! desktop (for example a GitHub Actions Windows runner).
//!
//! Usage: `desktop-e2e <path-to-living-worlds.exe> <output-dir>`
//!
//! It drives the real app with real mouse and keyboard input and records a
//! JSON report plus screenshots. Checks that automation cannot prove (real
//! multiple monitors, mixed DPI, sign-in autostart, subjective look) are
//! reported as "not_covered" instead of being skipped silently.

#[cfg(windows)]
mod win;

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Pass,
    Fail,
    Info,
    NotCovered,
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub title: &'static str,
    pub outcome: Outcome,
    pub detail: String,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub environment: serde_json::Value,
    pub checks: Vec<Check>,
    pub screenshots: Vec<String>,
}

impl Report {
    pub fn add(
        &mut self,
        id: &'static str,
        title: &'static str,
        outcome: Outcome,
        detail: impl Into<String>,
    ) {
        let detail = detail.into();
        println!("[{:?}] {id}: {title} — {detail}", outcome);
        self.checks.push(Check {
            id,
            title,
            outcome,
            detail,
        });
    }
    pub fn check(
        &mut self,
        id: &'static str,
        title: &'static str,
        ok: bool,
        detail: impl Into<String>,
    ) {
        self.add(
            id,
            title,
            if ok { Outcome::Pass } else { Outcome::Fail },
            detail,
        );
    }
    pub fn failed(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.outcome == Outcome::Fail)
            .count()
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("desktop-e2e only runs on Windows.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: desktop-e2e <living-worlds.exe> <output-dir>");
        std::process::exit(64);
    }
    let exe = std::path::PathBuf::from(&args[1]);
    let out = std::path::PathBuf::from(&args[2]);
    std::fs::create_dir_all(&out).expect("output dir");
    let report = run::all(&exe, &out);
    let json = serde_json::to_string_pretty(&report).unwrap();
    std::fs::write(out.join("report.json"), &json).unwrap();
    let md = run::markdown(&report);
    std::fs::write(out.join("report.md"), &md).unwrap();
    if let Ok(summary) = std::env::var("GITHUB_STEP_SUMMARY") {
        let _ = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)
            .and_then(|mut f| std::io::Write::write_all(&mut f, md.as_bytes()));
    }
    let failed = report.failed();
    println!("\n{failed} check(s) failed");
    std::process::exit(if failed == 0 { 0 } else { 1 });
}

#[cfg(windows)]
mod run {
    use super::win::*;
    use super::{Outcome, Report};
    use desktop_host::model::{inspect, ShellApi};
    use desktop_host::win32::{monitors, shell_tree, windows_build, Win32Shell};
    use desktop_host::{Rect, ShellLayout};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command};
    use std::time::Duration;
    use windows::Win32::Foundation::HWND;

    const ICON_PREFIX: &str = "LW-Test-Icon";

    struct Ctx {
        exe: PathBuf,
        out: PathBuf,
        status_file: PathBuf,
        marker: PathBuf,
        shot_no: u32,
    }

    impl Ctx {
        fn shot(&mut self, r: &mut Report, name: &str) -> Option<Image> {
            let img = capture_screen()?;
            self.shot_no += 1;
            let file = format!("{:02}-{name}.png", self.shot_no);
            if save_png(&img, &self.out.join(&file)).is_ok() {
                r.screenshots.push(file);
            }
            Some(img)
        }

        fn launch(&self, extra: &[&str]) -> std::io::Result<Child> {
            Command::new(&self.exe)
                .args(extra)
                .env("LW_STATUS_FILE", &self.status_file)
                .spawn()
        }

        fn log_tail(&self, n: usize) -> String {
            self.app_status()
                .and_then(|s| s["log"].as_array().cloned())
                .map(|l| {
                    l.iter()
                        .rev()
                        .take(n)
                        .rev()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect::<Vec<_>>()
                        .join(" / ")
                })
                .unwrap_or_default()
        }

        fn app_status(&self) -> Option<serde_json::Value> {
            std::fs::read_to_string(&self.status_file)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
        }
    }

    fn primary() -> Rect {
        monitors()
            .into_iter()
            .find(|m| m.primary)
            .map(|m| m.rect)
            .unwrap_or(Rect {
                left: 0,
                top: 0,
                right: 1024,
                bottom: 768,
            })
    }

    /// Primary monitor area minus the taskbar strip.
    fn wallpaper_area() -> Rect {
        monitors()
            .into_iter()
            .find(|m| m.primary)
            .map(|m| m.work)
            .unwrap_or_else(primary)
    }

    /// Our wallpaper windows and whether each sits correctly in the shell.
    fn attachment(pid: u32) -> (usize, Vec<String>) {
        let shell = Win32Shell;
        let Some(p) = shell.find_progman() else {
            return (0, vec!["no Progman".into()]);
        };
        let layout = inspect(&shell, p);
        let mut ok = 0;
        let mut notes = vec![];
        for (child, parent) in shell_children_of(pid) {
            if !visible(child) {
                continue;
            }
            let good = match layout {
                Some(ShellLayout::Raised {
                    progman,
                    defview,
                    workerw,
                }) => {
                    let order: Vec<_> = shell
                        .children(Some(progman))
                        .into_iter()
                        .map(|(x, _)| x)
                        .collect();
                    let pos = |x| order.iter().position(|o| *o == x);
                    raw(parent) == progman
                        && matches!((pos(defview), pos(raw(child)), pos(workerw)), (Some(d), Some(me), Some(w)) if d < me && me < w)
                }
                Some(ShellLayout::Legacy { workerw, .. }) => raw(parent) == workerw,
                None => false,
            };
            notes.push(format!(
                "window {:#x} parent {} {:#x} rect {:?} {}",
                child.0 as isize,
                class_of(parent),
                parent.0 as isize,
                window_rect(child),
                if good { "OK" } else { "WRONG PLACE" }
            ));
            if good {
                ok += 1;
            }
        }
        (ok, notes)
    }

    fn wait_attached(pid: u32, secs: u64) -> Option<usize> {
        wait_until(Duration::from_secs(secs), || {
            let (n, _) = attachment(pid);
            (n >= monitors().len() && n > 0).then_some(n)
        })
    }

    fn create_test_icon(marker: &Path) -> Result<PathBuf, String> {
        let profile = std::env::var("USERPROFILE").map_err(|e| e.to_string())?;
        let desktop = Path::new(&profile).join("Desktop");
        std::fs::create_dir_all(&desktop).map_err(|e| e.to_string())?;
        let path = desktop.join(format!("{ICON_PREFIX}.cmd"));
        let script = format!("@echo opened> \"{}\"\r\n@exit\r\n", marker.display());
        std::fs::write(&path, script).map_err(|e| e.to_string())?;
        Ok(path)
    }

    fn restart_explorer() {
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "explorer.exe"])
            .status();
        sleep_ms(4000);
        if progman().is_none() {
            let _ = Command::new("explorer.exe").spawn();
        }
    }

    pub fn all(exe: &Path, out: &Path) -> Report {
        let mut r = Report::default();
        let tmp = std::env::temp_dir();
        let mut c = Ctx {
            exe: exe.to_path_buf(),
            out: out.to_path_buf(),
            status_file: tmp.join("lw-e2e-status.json"),
            marker: tmp.join("lw-e2e-icon-opened.txt"),
            shot_no: 0,
        };
        let _ = std::fs::remove_file(&c.status_file);
        let _ = std::fs::remove_file(&c.marker);

        let (build, ubr) = windows_build();
        r.environment = serde_json::json!({
            "windows_build": build,
            "windows_ubr": ubr,
            "monitors": monitors(),
            "shell_tree_before": shell_tree(),
            "explorer_running": progman().is_some(),
            "taskbar_present": tray().is_some(),
        });

        // ---- preconditions: is this a usable interactive desktop? ----
        if progman().is_none() || tray().is_none() {
            r.add("environment", "Interactive desktop with Explorer", Outcome::Fail,
                "Explorer desktop or taskbar not found in this session: the runner has no usable desktop");
            return r;
        }
        r.add(
            "environment",
            "Interactive desktop with Explorer",
            Outcome::Pass,
            format!("build {build}.{ubr}"),
        );

        // Minimise the runner's console and any dialogs so the desktop is visible.
        chord(&[VK_WIN, VK_M]);
        sleep_ms(1500);
        let icon = create_test_icon(&c.marker);
        sleep_ms(2500); // let Explorer pick up the new file
        let baseline = c.shot(&mut r, "baseline-desktop");

        // ---- 1. attach behind the icons ----
        let mut app = match c.launch(&["--autostart"]) {
            Ok(a) => a,
            Err(e) => {
                r.add("launch", "App starts", Outcome::Fail, e.to_string());
                return r;
            }
        };
        let mut pid = app.id();
        let attached = wait_attached(pid, 30);
        sleep_ms(3000); // first frames
        let (_, notes) = attachment(pid);
        r.check(
            "behind-icons",
            "Wallpaper window is parented behind the desktop icons",
            attached.is_some(),
            format!(
                "{}; app status layout={}",
                notes.join("; "),
                c.app_status()
                    .and_then(|s| s["layout"].as_str().map(String::from))
                    .unwrap_or_else(|| "?".into())
            ),
        );
        r.environment["shell_tree_after"] = serde_json::to_value(shell_tree()).unwrap_or_default();
        r.environment["app_status"] = c.app_status().unwrap_or_default();
        if attached.is_none() {
            c.shot(&mut r, "attach-failed");
            let _ = app.kill();
            return r;
        }

        // Each window exactly covers its monitor.
        let mons = monitors();
        let rects: Vec<Rect> = shell_children_of(pid)
            .into_iter()
            .filter(|(x, _)| visible(*x))
            .map(|(x, _)| window_rect(x))
            .collect();
        let covered = mons.iter().all(|m| rects.contains(&m.rect));
        r.check(
            "covers-monitor",
            "Each monitor is covered exactly by one wallpaper window",
            covered,
            format!(
                "monitors {:?}; windows {:?}",
                mons.iter().map(|m| m.rect).collect::<Vec<_>>(),
                rects
            ),
        );

        // ---- 2. visible on screen ----
        let area = wallpaper_area();
        let frame1 = c.shot(&mut r, "wallpaper-attached");
        if let (Some(b), Some(f)) = (&baseline, &frame1) {
            let d = diff_fraction(b, f, area);
            r.check(
                "visible",
                "Forest is visible on the desktop (screen differs from normal wallpaper)",
                d > 0.3,
                format!("{:.1}% of desktop pixels changed", d * 100.0),
            );
        }

        // ---- 3. animates ----
        sleep_ms(1200);
        let frame2 = capture_screen();
        if let (Some(a), Some(b)) = (&frame1, &frame2) {
            let d = diff_fraction(a, b, area);
            r.check(
                "animates",
                "Wallpaper animates (consecutive frames differ)",
                d > 0.0005,
                format!("{:.3}% of pixels changed in 1.2 s", d * 100.0),
            );
        }

        // ---- 4. icons stay on top and clickable ----
        match (&icon, desktop_icon_rect(ICON_PREFIX)) {
            (Ok(_), Ok(ir)) => {
                let (cx, cy) = ((ir.left + ir.right) / 2, (ir.top + ir.bottom) / 2);
                let (hit, root) = root_of_point(cx, cy);
                r.check(
                    "icon-hit-test",
                    "Mouse over an icon hits Explorer's icon view, not the wallpaper",
                    window_pid(hit) != pid && class_of(hit) == "SysListView32",
                    format!("hit {} (root {})", class_of(hit), class_of(root)),
                );
                chord(&[VK_WIN, VK_D]); // make sure the desktop has focus
                sleep_ms(800);
                double_click(cx, cy);
                let opened = wait_until(Duration::from_secs(8), || c.marker.exists().then_some(()))
                    .is_some();
                r.check(
                    "icon-click",
                    "Double-clicking a desktop icon with the real mouse opens it",
                    opened,
                    format!(
                        "icon at {ir:?}; marker file {}",
                        if opened { "created" } else { "NOT created" }
                    ),
                );
                // Single click selects, drag moves: drag the icon 150 px down.
                left_click(cx, cy);
                sleep_ms(300);
            }
            (Err(e), _) => r.add(
                "icon-click",
                "Desktop icon clickable",
                Outcome::Fail,
                format!("could not create test icon: {e}"),
            ),
            (_, Err(e)) => r.add("icon-click", "Desktop icon clickable", Outcome::Fail, e),
        }

        // Right-click on empty desktop shows Explorer's context menu (a
        // classic #32768 menu, or a XAML popup on Windows 11 / Server 2025).
        let empty = (area.right - 120, area.top + (area.bottom - area.top) / 3);
        let (hit, _) = root_of_point(empty.0, empty.1);
        let explorer_pid = tray().map(window_pid).unwrap_or(0);
        let before: Vec<HWND> = top_level_windows_of(&[explorer_pid]);
        right_click(empty.0, empty.1);
        let menu = wait_until(Duration::from_secs(4), || {
            if visible_context_menu() {
                return Some("#32768".to_string());
            }
            top_level_windows_of(&[explorer_pid])
                .into_iter()
                .find(|x| !before.contains(x))
                .map(class_of)
        });
        c.shot(&mut r, "desktop-context-menu");
        press_escape();
        r.check(
            "context-menu",
            "Right-click on the desktop opens Explorer's context menu",
            menu.is_some() && window_pid(hit) != pid,
            format!(
                "hit {}; menu {}",
                class_of(hit),
                menu.unwrap_or_else(|| "not shown".into())
            ),
        );

        // ---- 5. taskbar ----
        let t = tray().map(window_rect);
        if let Some(tr) = t {
            let pts: Vec<(i32, i32)> = (1..10)
                .map(|i| {
                    (
                        tr.left + (tr.right - tr.left) * i / 10,
                        (tr.top + tr.bottom) / 2,
                    )
                })
                .collect();
            let bad: Vec<String> = pts
                .iter()
                .filter_map(|(x, y)| {
                    let (hit, root) = root_of_point(*x, *y);
                    (window_pid(hit) == pid || class_of(root) != "Shell_TrayWnd")
                        .then(|| format!("({x},{y})→{}", class_of(root)))
                })
                .collect();
            r.check(
                "taskbar-hit-test",
                "The whole taskbar still receives the mouse",
                bad.is_empty(),
                if bad.is_empty() {
                    "9 points across the taskbar all hit Shell_TrayWnd".into()
                } else {
                    bad.join(", ")
                },
            );
            if let Some(sb) = start_button_rect() {
                left_click((sb.left + sb.right) / 2, (sb.top + sb.bottom) / 2);
                sleep_ms(2500);
                let names: Vec<(u32, String)> = all_processes();
                let fg = foreground();
                let fg_proc = names
                    .iter()
                    .find(|(p, _)| *p == window_pid(fg))
                    .map(|(_, n)| n.clone())
                    .unwrap_or_default();
                c.shot(&mut r, "start-menu");
                press_escape();
                let opened = [
                    "StartMenuExperienceHost.exe",
                    "SearchHost.exe",
                    "SearchApp.exe",
                    "ShellExperienceHost.exe",
                ]
                .iter()
                .any(|n| fg_proc.eq_ignore_ascii_case(n));
                r.add("start-click", "Clicking Start with the real mouse opens the Start menu",
                    if opened { Outcome::Pass } else { Outcome::Info },
                    format!("foreground after click: {} ({fg_proc}); the taskbar hit test above is the hard check", class_of(fg)));
            } else {
                r.add(
                    "start-click",
                    "Clicking Start opens the Start menu",
                    Outcome::Info,
                    "Start button not located on this taskbar",
                );
            }
        }

        // ---- 6. separate interface window ----
        let _ = c.launch(&[]); // second instance -> asks the running one to show the panel
        let panel = wait_until(Duration::from_secs(10), || {
            top_level_windows_of(&[pid])
                .into_iter()
                .find(|x| window_rect(*x).right - window_rect(*x).left > 200)
        });
        sleep_ms(5000); // let the panel webview load and paint (an unpainted webview is ~100% white; the panel itself has white cards)
        let shot = c.shot(&mut r, "panel-open");
        let painted = match (panel, &shot) {
            (Some(p), Some(img)) => near_white_fraction(img, window_rect(p)) < 0.9,
            _ => false,
        };
        r.check(
            "panel-opens",
            "The interaction window opens as a normal window and shows its content",
            panel.is_some() && painted,
            format!("opened via second launch (single-instance); content painted={painted}"),
        );
        if let Some(p) = panel {
            post_close(p);
            let hidden =
                wait_until(Duration::from_secs(5), || (!visible(p)).then_some(())).is_some();
            let still = attachment(pid).0 > 0;
            r.check(
                "panel-closes",
                "Closing the interface returns to the clean wallpaper",
                hidden && still,
                format!("panel hidden={hidden}; wallpaper still attached={still}"),
            );
        }
        r.add("tray", "Tray icon opens the interface", Outcome::NotCovered,
            "clicking the notification-area icon is not automated; the same code path is exercised via the second launch");

        // ---- 7. survives desktop interactions ----
        chord(&[VK_WIN, VK_D]);
        sleep_ms(1500);
        chord(&[VK_WIN, VK_D]);
        sleep_ms(1500);
        let after_wind = attachment(pid).0 > 0;
        r.check(
            "win-d",
            "Survives Win+D (show desktop) twice",
            after_wind,
            "",
        );

        let resyncs_before = c
            .app_status()
            .and_then(|s| s["resyncs"].as_u64())
            .unwrap_or(0);
        restart_explorer();
        // The app may restart itself to recover (new process id): follow it.
        let old_pid = pid;
        let back = wait_until(Duration::from_secs(45), || {
            for p in app_pids() {
                let (n, _) = attachment(p);
                if n >= monitors().len() && n > 0 {
                    return Some(p);
                }
            }
            None
        });
        if let Some(p) = back {
            pid = p;
        }
        let relaunched = pid != old_pid;
        sleep_ms(2500);
        let shot = c.shot(&mut r, "after-explorer-restart");
        let resyncs_after = c
            .app_status()
            .and_then(|s| s["resyncs"].as_u64())
            .unwrap_or(0);
        let visible_again = match (&baseline, &shot) {
            (Some(b), Some(s)) => diff_fraction(b, s, wallpaper_area()) > 0.3,
            _ => false,
        };
        r.check("explorer-restart", "Re-attaches after Explorer is restarted", back.is_some() && visible_again,
            format!("re-attached={}, app restarted itself={relaunched}, visible={visible_again}, app resyncs {resyncs_before}→{resyncs_after}; app log: {}", back.is_some(), c.log_tail(6)));

        // Resolution change as a stand-in for monitor configuration changes.
        match change_resolution() {
            Ok((from, to)) => {
                let ok = wait_until(Duration::from_secs(20), || {
                    let m = primary();
                    let rects: Vec<Rect> = shell_children_of(pid)
                        .into_iter()
                        .filter(|(x, _)| visible(*x))
                        .map(|(x, _)| window_rect(x))
                        .collect();
                    (rects.contains(&m) && (m.right - m.left) as u32 == to.0).then_some(())
                })
                .is_some();
                sleep_ms(4000);
                let shot = c.shot(&mut r, "after-resolution-change");
                let blank = shot
                    .as_ref()
                    .map(|s| near_white_fraction(s, wallpaper_area()))
                    .unwrap_or(1.0);
                r.check(
                    "resolution-change",
                    "Follows a display resolution change (window resized and repainted)",
                    ok && blank < 0.2,
                    format!("{:.0}% of the desktop is blank white; ", blank * 100.0)
                        + &format!("{from:?} → {to:?}; app log: {}", c.log_tail(4)),
                );
                restore_resolution();
                let _ = wait_until(Duration::from_secs(20), || {
                    let m = primary();
                    shell_children_of(pid)
                        .into_iter()
                        .any(|(x, _)| window_rect(x) == m)
                        .then_some(())
                });
            }
            Err(e) => r.add(
                "resolution-change",
                "Follows a display resolution change",
                Outcome::Info,
                format!("not possible here: {e}"),
            ),
        }

        // ---- 8. resource use (software rendering on a runner: an upper bound) ----
        let pids: Vec<u32> = process_tree(pid).into_iter().map(|(p, _)| p).collect();
        let sample = |pids: &[u32]| {
            pids.iter()
                .filter_map(|p| process_usage(*p))
                .fold((0u64, 0u64), |a, b| (a.0 + b.0, a.1 + b.1))
        };
        let (cpu0, _) = sample(&pids);
        let secs = 20;
        sleep_ms(secs * 1000);
        let (cpu1, mem) = sample(&pids);
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1) as f64;
        let cpu_pct = (cpu1.saturating_sub(cpu0)) as f64 / (secs as f64 * 1e7) * 100.0 / cores;
        r.add(
            "resources",
            "CPU and memory at 30 FPS (no GPU on this machine)",
            Outcome::Info,
            format!(
                "{cpu_pct:.1}% of total CPU over {secs}s across {} processes; working set {:.0} MB",
                pids.len(),
                mem as f64 / 1048576.0
            ),
        );

        // ---- 9. quit restores the desktop ----
        let _ = c.launch(&["--quit"]);
        let quit_start = std::time::Instant::now();
        let exited = wait_until(Duration::from_secs(40), || {
            let _ = app.try_wait();
            app_pids().is_empty().then_some(())
        })
        .is_some();
        let quit_secs = quit_start.elapsed().as_secs_f32();
        sleep_ms(2500);
        let after = c.shot(&mut r, "after-quit");
        let forest_gone = match (&frame1, &after) {
            (Some(f), Some(a)) => diff_fraction(f, a, wallpaper_area()) > 0.3,
            _ => false,
        };
        let no_windows = shell_children_of(pid).is_empty();
        r.check("quit-restores", "Quit exits, removes the wallpaper and the normal wallpaper comes back", exited && forest_gone && no_windows,
            format!("exited={exited} after {quit_secs:.1}s, wallpaper windows left={}, screen changed back={forest_gone} (compare screenshots)", !no_windows));
        if !exited {
            let _ = app.kill();
            let _ = Command::new("taskkill")
                .args(["/F", "/IM", "living-worlds.exe"])
                .status();
        }

        // ---- 10. start before Explorer is ready (sign-in race) ----
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "explorer.exe"])
            .status();
        sleep_ms(1000);
        let _ = std::fs::remove_file(&c.status_file);
        match c.launch(&["--autostart"]) {
            Ok(mut app2) => {
                sleep_ms(4000);
                let alive = app2.try_wait().ok().flatten().is_none();
                if progman().is_none() {
                    let _ = Command::new("explorer.exe").spawn();
                }
                let ok = wait_attached(app2.id(), 45).is_some();
                c.shot(&mut r, "late-explorer");
                r.check(
                    "startup-race",
                    "Started before Explorer is ready, it attaches once Explorer appears",
                    alive && ok,
                    format!("survived without Explorer={alive}, attached later={ok}"),
                );
                let _ = c.launch(&["--quit"]);
                if wait_until(Duration::from_secs(15), || {
                    app2.try_wait().ok().flatten().map(|_| ())
                })
                .is_none()
                {
                    let _ = app2.kill();
                }
            }
            Err(e) => r.add(
                "startup-race",
                "Starts before Explorer is ready",
                Outcome::Fail,
                e.to_string(),
            ),
        }
        if progman().is_none() {
            let _ = Command::new("explorer.exe").spawn();
        }

        // ---- what this machine cannot prove ----
        r.add("multi-monitor", "Several physical monitors", Outcome::NotCovered,
            if mons.len() > 1 { "more than one display present: see covers-monitor" } else { "this machine has one display; the per-monitor logic is unit-tested and the resolution change exercises re-layout" });
        r.add("mixed-dpi", "125%/150% and mixed scaling", Outcome::NotCovered,
            "display scaling cannot be changed without signing out on this machine; DPI maths is unit-tested");
        r.add("autostart-signin", "Starts automatically after signing in", Outcome::NotCovered,
            "needs a real sign-out/sign-in; the 'started before Explorer' check covers the attach logic");
        r.add(
            "sleep-lock",
            "Sleep/wake and lock/unlock",
            Outcome::NotCovered,
            "a CI machine cannot sleep or lock its session",
        );
        r.add(
            "real-gpu",
            "Smoothness and power use on real hardware",
            Outcome::NotCovered,
            "this machine renders without a GPU",
        );

        if let Ok(p) = &icon {
            let _ = std::fs::remove_file(p);
        }
        let _ = HWND::default();
        r
    }

    pub fn markdown(r: &Report) -> String {
        let mut s = String::from("## Living Worlds: Phase 0 desktop checks\n\n");
        s += &format!(
            "Windows build {} · {} monitor(s)\n\n| Result | Check | Detail |\n|---|---|---|\n",
            r.environment["windows_build"],
            r.environment["monitors"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0)
        );
        for c in &r.checks {
            let icon = match c.outcome {
                Outcome::Pass => "✅ pass",
                Outcome::Fail => "❌ FAIL",
                Outcome::Info => "ℹ️ info",
                Outcome::NotCovered => "➖ not covered",
            };
            s += &format!(
                "| {icon} | {} | {} |\n",
                c.title,
                c.detail.replace('|', "/")
            );
        }
        s
    }
}
