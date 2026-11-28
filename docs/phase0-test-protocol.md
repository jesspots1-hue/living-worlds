# Phase 0 Windows test protocol

Takes about 20 minutes per machine. Please record each result in the control panel's "Phase 0 checks" list, then press **Copy test report** and send the copied text back, together with the output of `wallpaper-probe.exe`.

Run it on as many of these as you can: Windows 10 22H2, Windows 11 23H2 or earlier, Windows 11 24H2/25H2, and one setup with two monitors at different scaling (for example 100% + 150%).

## Before you start
1. Note the Windows version: press Win+R, type `winver`.
2. Open a terminal in the folder with the files and run `wallpaper-probe.exe > probe.json`. Keep `probe.json`. It contains window class names, monitor sizes and the Windows build number only.
3. Start `living-worlds.exe`. The control panel opens and a tree icon appears in the tray (it may be inside the ^ overflow).

## Checks
1. **Behind icons**: the forest is visible on every monitor and the desktop icons are drawn on top of it.
2. **Icons work**: single-click selects, double-click opens, drag moves, F2 renames, drag-select rectangle works, and right-clicking empty desktop shows the normal menu.
3. **Taskbar**: Start, search, taskbar buttons, tray and notification centre all work. Auto-hide taskbar (if you use it) still appears.
4. **Animation**: water shimmers and trees sway. The overlay shows FPS near the cap (30 by default). Switch to 60 and 15 in the panel and check the overlay follows.
5. **Interface**: close the panel. It disappears and the desktop is clean. Left-click the tray icon. It comes back.
6. **Survives**:
   - Win+D twice, and minimising all windows: the forest stays.
   - Lock (Win+L) and unlock, then sleep and wake: the forest stays and animates.
   - Restart Explorer (Task Manager → Windows Explorer → Restart). The forest disappears briefly and must come back within about 5 seconds. The panel's "Re-attachments" counter goes up.
   - Change the normal wallpaper in Settings while it runs. Note what happens.
   - Switch virtual desktops (Win+Ctrl+→ and back).
7. **Multiple monitors**: every monitor has its own forest. The yellow corner markers sit exactly in all four corners of each screen, with nothing cut off and no gap. Unplug a monitor or change its arrangement in Display settings. Within a few seconds the forests are re-laid out.
8. **DPI**: at 125%/150% the overlay text and scene are sharp. On a mixed setup, compare the two monitors and note the overlay's "devicePixelRatio", "render resolution" and "world scale" for each.
9. **Startup**: tick "Start with Windows", sign out and back in (or reboot). The forest appears without any action, and the panel does not pop up.
10. **Quit**: tray → "Quit and restore desktop". The normal wallpaper returns. Also try "Detach wallpaper" and "Attach wallpaper" in the panel.

## Also useful
- Task Manager: CPU, GPU and memory of "Living Worlds" plus its "WebView2" processes at 30 FPS, after 5 minutes idle.
- A photo or screenshot of anything that looks wrong. Note that normal screenshots may not capture the wallpaper layer correctly.

## If the wallpaper does not appear
Send `probe.json` and the panel's event log ("Copy test report" includes it). Press "Quit and restore desktop" to put the normal wallpaper back. If the app crashed, changing the wallpaper in Settings restores it.
