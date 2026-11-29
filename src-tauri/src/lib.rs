//! Living Worlds desktop shell (Phase 0 proof of concept).
//!
//! Responsibilities here are deliberately small: create the windows, run the
//! wallpaper recovery loop, expose a few commands to the control panel and
//! own the tray icon. Native desktop work lives in `desktop-host`; rendering
//! and game logic live in the TypeScript front end.

mod commands;
mod sim;
mod tray;
mod wallpaper;

use std::time::Duration;
use tauri::{Manager, RunEvent, WindowEvent};
use wallpaper::WallpaperManager;

pub const PANEL_LABEL: &str = "panel";
const WATCHDOG_INTERVAL: Duration = Duration::from_secs(2);

pub fn run() {
    let app = tauri::Builder::default()
        // Two copies would fight over the desktop layer.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // `living-worlds.exe --quit` asks the running instance to detach
            // and exit (used by the uninstaller and automated tests).
            if args.iter().any(|a| a == "--quit") {
                app.exit(0);
            } else {
                commands::show_panel(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .manage(WallpaperManager::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::report_view,
            commands::get_activity,
            commands::get_monitor,
            commands::get_world,
            commands::get_sim_status,
            commands::get_catalog,
            commands::check_placement,
            commands::place_building,
            commands::move_building,
            commands::remove_building,
            commands::resync,
            commands::set_attached,
            commands::broadcast_settings,
            commands::quit,
        ])
        .setup(|app| {
            if std::env::args().any(|a| a == "--quit") {
                // Nothing was running to quit.
                std::process::exit(0);
            }
            tray::create(app.handle())?;

            // The world simulation: one world for all windows, saved to SQLite.
            app.manage(sim::SimHost::start(app.handle()));
            let sim_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(sim::STEP);
                sim_handle.state::<sim::SimHost>().step(&sim_handle);
            });

            // Attach immediately, then keep checking. The loop is what makes
            // the wallpaper survive Explorer restarts, monitor changes and a
            // login where Explorer is not ready yet.
            app.state::<WallpaperManager>().tick(app.handle());
            let handle = app.handle().clone();
            let (mut last_ticks, mut stalled) = (0u64, 0u32);
            std::thread::spawn(move || loop {
                std::thread::sleep(WATCHDOG_INTERVAL);
                handle.state::<WallpaperManager>().background_check(&mut last_ticks, &mut stalled);
                let h = handle.clone();
                // Win32 parenting must happen on the window's own thread.
                let _ = handle.run_on_main_thread(move || {
                    h.state::<WallpaperManager>().tick(&h);
                });
            });

            if !std::env::args().any(|a| a == "--autostart") {
                commands::show_panel(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the panel hides it; the wallpaper keeps running.
            if window.label() == PANEL_LABEL {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to build Living Worlds");

    app.run(|handle, event| match event {
        // Keep running in the tray when no normal window is visible.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => {
            if let Some(sim) = handle.try_state::<sim::SimHost>() {
                sim.save(false);
            }
            handle.state::<WallpaperManager>().suspend(handle)
        }
        _ => {}
    });
}
