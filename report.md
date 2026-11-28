## Living Worlds: Phase 0 desktop checks

Windows build 26100 · 1 monitor(s)

| Result | Check | Detail |
|---|---|---|
| ✅ pass | Interactive desktop with Explorer | build 26100.33828 |
| ✅ pass | Wallpaper window is parented behind the desktop icons | window 0x1401de parent Progman 0x100bc rect Rect { left: 0, top: 0, right: 1024, bottom: 768 } OK; app status layout=Raised |
| ✅ pass | Each monitor is covered exactly by one wallpaper window | monitors [Rect { left: 0, top: 0, right: 1024, bottom: 768 }]; windows [Rect { left: 0, top: 0, right: 1024, bottom: 768 }] |
| ✅ pass | Forest is visible on the desktop (screen differs from normal wallpaper) | 98.4% of desktop pixels changed |
| ✅ pass | Wallpaper animates (consecutive frames differ) | 1.314% of pixels changed in 1.2 s |
| ✅ pass | Mouse over an icon hits Explorer's icon view, not the wallpaper | hit SysListView32 (root Progman) |
| ✅ pass | Double-clicking a desktop icon with the real mouse opens it | icon at Rect { left: 0, top: 593, right: 78, bottom: 663 }; marker file created |
| ✅ pass | Right-click on the desktop opens Explorer's context menu | hit SysListView32; menu XamlExplorerHostIslandWindow_WASDK |
| ✅ pass | The whole taskbar still receives the mouse | 9 points across the taskbar all hit Shell_TrayWnd |
| ✅ pass | Clicking Start with the real mouse opens the Start menu | foreground after click: Windows.UI.Core.CoreWindow (SearchHost.exe); the taskbar hit test above is the hard check |
| ✅ pass | The interaction window opens as a normal window and shows its content | opened via second launch (single-instance); content painted=true |
| ✅ pass | Closing the interface returns to the clean wallpaper | panel hidden=true; wallpaper still attached=true |
| ➖ not covered | Tray icon opens the interface | clicking the notification-area icon is not automated; the same code path is exercised via the second launch |
| ✅ pass | Survives Win+D (show desktop) twice |  |
| ❌ FAIL | Re-attaches after Explorer is restarted | re-attached=false, visible=false, app resyncs 1→3; app log: 15:14:34 UTC creating 1 wallpaper window(s), generation 1 / 15:14:40 UTC wallpaper-1-0 attached on \\.\DISPLAY1 at Rect { left: 0, top: 0, right: 1024, bottom: 768 } (96 dpi) / 15:15:02 UTC resync #2: attachment lost (wallpaper-1-0=ParentGone) / 15:15:02 UTC discovery failed: Explorer desktop (Progman) not found; will retry / 15:15:04 UTC resync #3: initial attach / 15:15:04 UTC discovery failed: Explorer desktop (Progman) not found; will retry |
| ❌ FAIL | Follows a display resolution change (window resized and repainted) | 0% of the desktop is blank white; (1024, 768) → (1920, 1080); app log: 15:15:02 UTC resync #2: attachment lost (wallpaper-1-0=ParentGone) / 15:15:02 UTC discovery failed: Explorer desktop (Progman) not found; will retry / 15:15:04 UTC resync #3: initial attach / 15:15:04 UTC discovery failed: Explorer desktop (Progman) not found; will retry |
| ℹ️ info | CPU and memory at 30 FPS (no GPU on this machine) | 0.1% of total CPU over 20s across 8 processes; working set 407 MB |
| ❌ FAIL | Quit exits, removes the wallpaper and the normal wallpaper comes back | exited=false after 40.1s, wallpaper windows left=false, screen changed back=true (compare screenshots) |
| ✅ pass | Started before Explorer is ready, it attaches once Explorer appears | survived without Explorer=true, attached later=true |
| ➖ not covered | Several physical monitors | this machine has one display; the per-monitor logic is unit-tested and the resolution change exercises re-layout |
| ➖ not covered | 125%/150% and mixed scaling | display scaling cannot be changed without signing out on this machine; DPI maths is unit-tested |
| ➖ not covered | Starts automatically after signing in | needs a real sign-out/sign-in; the 'started before Explorer' check covers the attach logic |
| ➖ not covered | Sleep/wake and lock/unlock | a CI machine cannot sleep or lock its session |
| ➖ not covered | Smoothness and power use on real hardware | this machine renders without a GPU |
