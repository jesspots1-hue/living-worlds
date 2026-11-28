//! `wallpaper-probe`: prints what Living Worlds sees of the desktop shell as
//! JSON, so a Windows machine can be diagnosed without running the full app.
//!
//! Usage: `wallpaper-probe [--no-spawn]`
//!   --no-spawn  only inspect; do not send the 0x052C message to Progman.
//!
//! Reads window class names, monitor geometry and the Windows build number.
//! It does not read window titles, files or anything the user typed.

#[cfg(windows)]
fn main() {
    use desktop_host::model::{discover, inspect, ShellApi};
    use desktop_host::win32::{
        ensure_per_monitor_dpi_awareness, monitors, shell_tree, windows_build, Win32Shell,
    };

    ensure_per_monitor_dpi_awareness();

    let no_spawn = std::env::args().any(|a| a == "--no-spawn");
    let shell = Win32Shell;
    let (build, ubr) = windows_build();
    let before = shell_tree();
    let layout = if no_spawn {
        shell
            .find_progman()
            .and_then(|p| inspect(&shell, p))
            .ok_or_else(|| "not found (inspect only)".to_string())
    } else {
        discover(&shell).map_err(|e| e.to_string())
    };
    let report = serde_json::json!({
        "windows_build": build,
        "windows_ubr": ubr,
        "monitors": monitors(),
        "tree_before": before,
        "tree_after": if no_spawn { serde_json::Value::Null } else { serde_json::to_value(shell_tree()).unwrap() },
        "layout": match &layout {
            Ok(l) => serde_json::json!({ "kind": l.kind(), "detail": format!("{l:?}") }),
            Err(e) => serde_json::json!({ "error": e }),
        },
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    if layout.is_err() {
        std::process::exit(2);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("wallpaper-probe only runs on Windows.");
    std::process::exit(1);
}
