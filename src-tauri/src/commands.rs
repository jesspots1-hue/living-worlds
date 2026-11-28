use crate::wallpaper::{Status, ViewReport, WallpaperManager, WALLPAPER_PREFIX};
use crate::PANEL_LABEL;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

/// Settings the panel pushes to every wallpaper window.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperSettings {
    pub fps: u32,
    pub paused: bool,
    pub show_diagnostics: bool,
    pub reduced_motion: bool,
}

pub fn show_panel(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(PANEL_LABEL) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, PANEL_LABEL, WebviewUrl::App("panel.html".into()))
        .title("Living Worlds")
        .inner_size(520.0, 800.0)
        .min_inner_size(380.0, 480.0)
        .center()
        .build();
    if let Err(e) = built {
        eprintln!("[panel] failed to open: {e}");
    }
}

// Commands that take the wallpaper manager's lock are async so they run on a
// worker thread. A plain command runs on the main thread, and the main thread
// can be inside `tick` (holding the lock) while WebView2 builds a window and
// pumps messages: a page's call dispatched there would deadlock the app.
#[tauri::command]
pub async fn get_status(manager: State<'_, WallpaperManager>) -> Result<Status, String> {
    Ok(manager.status())
}

/// A wallpaper page reports its size, pixel ratio and canvas size.
#[tauri::command]
pub async fn report_view(
    window: tauri::WebviewWindow,
    manager: State<'_, WallpaperManager>,
    mut view: ViewReport,
) -> Result<(), String> {
    view.label = window.label().to_string();
    manager.report_view(view);
    Ok(())
}

/// The monitor this wallpaper window covers now (null when not attached).
#[tauri::command]
pub async fn get_monitor(window: tauri::WebviewWindow, manager: State<'_, WallpaperManager>) -> Result<serde_json::Value, String> {
    Ok(manager.monitor_json(window.label()))
}

/// Whether this wallpaper window should draw (see `WallpaperManager::update_activity`).
#[tauri::command]
pub async fn get_activity(window: tauri::WebviewWindow, manager: State<'_, WallpaperManager>) -> Result<serde_json::Value, String> {
    Ok(manager.activity_json(window.label()))
}

/// The current world, for a window that just opened (later updates arrive as `lw://world`).
#[tauri::command]
pub fn get_world(sim: State<'_, crate::sim::SimHost>) -> serde_json::Value {
    sim.snapshot_json()
}

#[tauri::command]
pub fn get_catalog(sim: State<'_, crate::sim::SimHost>) -> Vec<sim_core::buildings::CatalogEntry> {
    sim.catalog()
}

#[tauri::command]
pub fn check_placement(sim: State<'_, crate::sim::SimHost>, kind: String, col: i32, row: i32, moving: Option<u32>) -> crate::sim::PlacementCheck {
    sim.check_placement(&kind, col, row, moving)
}

#[tauri::command]
pub fn place_building(app: AppHandle, sim: State<'_, crate::sim::SimHost>, kind: String, col: i32, row: i32) -> crate::sim::PlacementCheck {
    sim.place(&app, &kind, col, row)
}

#[tauri::command]
pub fn move_building(app: AppHandle, sim: State<'_, crate::sim::SimHost>, id: u32, col: i32, row: i32) -> crate::sim::PlacementCheck {
    sim.move_building(&app, id, col, row)
}

#[tauri::command]
pub fn remove_building(app: AppHandle, sim: State<'_, crate::sim::SimHost>, id: u32) -> crate::sim::PlacementCheck {
    sim.remove_building(&app, id)
}

#[tauri::command]
pub fn get_sim_status(sim: State<'_, crate::sim::SimHost>) -> crate::sim::SimStatus {
    sim.status()
}

#[tauri::command]
pub fn resync(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || a.state::<WallpaperManager>().resync_now(&a));
}

#[tauri::command]
pub fn set_attached(app: AppHandle, attached: bool) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        let m = a.state::<WallpaperManager>();
        if attached {
            m.resume(&a)
        } else {
            m.suspend(&a)
        }
    });
}

#[tauri::command]
pub fn broadcast_settings(app: AppHandle, settings: WallpaperSettings) -> Result<(), String> {
    for (label, w) in app.webview_windows() {
        if label.starts_with(WALLPAPER_PREFIX) {
            w.emit_to(label.as_str(), "lw://settings", settings.clone())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    // RunEvent::Exit detaches the wallpaper and restores the system one.
    app.exit(0);
}
