## Living Worlds: Phase 0 desktop checks

Windows build 26100 · 1 monitor(s)

| Result | Check | Detail |
|---|---|---|
| ✅ pass | Interactive desktop with Explorer | build 26100.33828 |
| ✅ pass | Wallpaper window is parented behind the desktop icons | window 0x500c2 parent Progman 0x100e0 rect Rect { left: 0, top: 0, right: 1024, bottom: 768 } OK; app status layout=Raised |
| ✅ pass | Each monitor is covered exactly by one wallpaper window | monitors [Rect { left: 0, top: 0, right: 1024, bottom: 768 }]; windows [Rect { left: 0, top: 0, right: 1024, bottom: 768 }] |
| ✅ pass | Forest is visible on the desktop (screen differs from normal wallpaper) | 81.0% of desktop pixels changed |
| ✅ pass | Wallpaper animates (frames 3 s apart differ) | 4.272% of pixels changed in 3 s |
| ✅ pass | Mouse over an icon hits Explorer's icon view, not the wallpaper | hit SysListView32 (root Progman) |
| ✅ pass | Double-clicking a desktop icon with the real mouse opens it | icon at Rect { left: 0, top: 593, right: 78, bottom: 663 }; marker file created |
| ✅ pass | Right-click on the desktop opens Explorer's context menu | hit SysListView32; menu XamlExplorerHostIslandWindow_WASDK |
| ✅ pass | The whole taskbar still receives the mouse | 9 points across the taskbar all hit Shell_TrayWnd |
| ✅ pass | Clicking Start with the real mouse opens the Start menu | foreground after click: Windows.UI.Core.CoreWindow (SearchHost.exe); the taskbar hit test above is the hard check |
| ✅ pass | The interaction window opens as a normal window and shows its content | opened via second launch (single-instance); content painted=true |
| ✅ pass | Closing the interface returns to the clean wallpaper | panel hidden=true; wallpaper still attached=true |
| ➖ not covered | Tray icon opens the interface | clicking the notification-area icon is not automated; the same code path is exercised via the second launch |
| ✅ pass | Survives Win+D (show desktop) twice |  |
| ✅ pass | Re-attaches after Explorer is restarted | re-attached=true, app restarted itself=true, visible=true, app resyncs 1→1; app log: 13:21:09 UTC resync #1: initial attach / 13:21:09 UTC shell layout: Raised / 13:21:09 UTC creating 1 wallpaper window(s), generation 1 / 13:21:09 UTC building wallpaper-1-0 / 13:21:09 UTC wallpaper-1-0 attached on \\.\DISPLAY1 at Rect { left: 0, top: 0, right: 1024, bottom: 768 } (96 dpi) / 13:21:11 UTC wallpaper-1-0: visible, drawing |
| ✅ pass | Follows a display resolution change (window resized and repainted) | 2% of the desktop is blank white; (1024, 768) → (1920, 1080); app log: 13:21:11 UTC wallpaper-1-0: visible, drawing / 13:21:13 UTC resync #2: monitor configuration changed / 13:21:13 UTC shell layout: Raised / 13:21:13 UTC wallpaper-1-0 attached on \\.\DISPLAY1 at Rect { left: 0, top: 0, right: 1920, bottom: 1080 } (96 dpi) |
| ✅ pass | Follows a display scaling change (to 150%) while running: window still covers the screen and renders sharp, 1:1 to physical pixels | 100% → 150% (Windows reports 150%, recommended 100%) at 1920x1080; \\.\DISPLAY1 1920x1080 at (0,0) 144 dpi: window covers=true, canvas 1920x1080, css 1280x720 at devicePixelRatio 1.50, renderer resolution 1.50, world scale 1.00; 5% blank white; app log: 13:21:27 UTC resync #5: monitor configuration changed / 13:21:27 UTC shell layout: Raised / 13:21:27 UTC wallpaper-1-0 attached on \\.\DISPLAY1 at Rect { left: 0, top: 0, right: 1920, bottom: 1080 } (144 dpi) |
| ✅ pass | Follows the scaling back to 100% | \\.\DISPLAY1 1920x1080 at (0,0) 96 dpi: window covers=true, canvas 1920x1080, css 1920x1080 at devicePixelRatio 1.00, renderer resolution 1.00, world scale 1.50 |
| ✅ pass | A monitor plugged in while running gets its own wallpaper window, rendered sharp | second display \\.\DISPLAY2 at Some((1920, 1200)); \\.\DISPLAY1 1024x768 at (0,0) 96 dpi: window covers=true, canvas 1024x768, css 1024x768 at devicePixelRatio 1.00, renderer resolution 1.00, world scale 1.00; \\.\DISPLAY2 1920x1200 at (1024,0) 96 dpi: window covers=true, canvas 1920x1200, css 1920x1200 at devicePixelRatio 1.00, renderer resolution 1.00, world scale 1.00; app log: 13:21:47 UTC shell layout: Raised / 13:21:48 UTC wallpaper-2-0 attached on \\.\DISPLAY1 at Rect { left: 0, top: 0, right: 1024, bottom: 768 } (96 dpi) / 13:21:48 UTC wallpaper-2-1 attached on \\.\DISPLAY2 at Rect { left: 1024, top: 0, right: 2944, bottom: 1200 } (96 dpi) |
| ✅ pass | The forest is drawn and animates on the second monitor | 5.285% of its pixels changed in 3 s, 0% blank white |
| ✅ pass | The second monitor's taskbar stays on top and receives the mouse | taskbar Rect { left: 1024, top: 1152, right: 2944, bottom: 1200 }, mouse hits MSTaskListWClass |
| ✅ pass | Second monitor to the left (negative coordinates): both still covered exactly | moved=true; \\.\DISPLAY1 1024x768 at (0,0) 96 dpi: window covers=true, canvas 1024x768, css 1024x768 at devicePixelRatio 1.00, renderer resolution 1.00, world scale 1.00; \\.\DISPLAY2 1920x1200 at (-1920,0) 96 dpi: window covers=true, canvas 1920x1200, css 1920x1200 at devicePixelRatio 1.00, renderer resolution 1.00, world scale 1.00 |
| ✅ pass | Mixed scaling (primary 100%, second monitor 150%): each window covers its monitor and renders sharp | primary 100%, second 150%; \\.\DISPLAY1 1024x768 at (0,0) 96 dpi: window covers=true, canvas 1024x768, css 683x512 at devicePixelRatio 1.50, renderer resolution 1.50, world scale 0.67; \\.\DISPLAY2 1920x1200 at (-1920,0) 144 dpi: window covers=true, canvas 1920x1200, css 1280x800 at devicePixelRatio 1.50, renderer resolution 1.50, world scale 1.00 |
| ✅ pass | Unplugging the monitor removes its wallpaper; the primary stays covered | removed=true; \\.\DISPLAY1 1024x768 at (0,0) 96 dpi: window covers=true, canvas 1024x768, css 1024x768 at devicePixelRatio 1.00, renderer resolution 1.00, world scale 1.00; app log: 13:22:42 UTC building wallpaper-3-0 / 13:22:43 UTC wallpaper-3-0 attached on \\.\DISPLAY1 at Rect { left: 0, top: 0, right: 1024, bottom: 768 } (96 dpi) / 13:22:44 UTC wallpaper-3-0: visible, drawing |
| ℹ️ info | CPU and memory at 30 FPS (no GPU on this machine) | 19.6% of total CPU over 20s across 7 processes; working set 441 MB |
| ✅ pass | A maximized window over the wallpaper stops its drawing | notepad pid Some(9416); covered by ["Notepad"]; pages running [false]; CPU 18.3% before, 0.2% while covered |
| ✅ pass | When that window closes, the wallpaper draws again | pages running [true]; 3.969% of pixels changed in 3 s |
| ✅ pass | Quit exits, removes the wallpaper and the normal wallpaper comes back | exited=true after 0.3s, wallpaper windows left=false, screen changed back=true (compare screenshots) |
| ✅ pass | The forest simulation runs in the app and saves to disk | {"animals":3,"buildings":0,"dataDir":"C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\lw-e2e-data\\world.db","lastAdvance":{"clockRollbackMinutes":0,"rebased":false,"simulatedMinutes":1,"skippedMinutes":0},"loadNotes":[],"minutes":2,"savedAtMs":1795958609652,"seed":15704149421944130574,"trees":159} |
| ✅ pass | Started before Explorer is ready, it attaches once Explorer appears | survived without Explorer=true, attached later=true |
| ✅ pass | After quitting and starting again, the same world is loaded from disk | seed before Some(15704149421944130574), after Some(15704149421944130574); load notes after restart: [] |
| ➖ not covered | Several physical monitors and GPUs | tested with a virtual second display (see the monitor-* checks); real cables, docks and several GPUs are not covered |
| ➖ not covered | Starts automatically after signing in | needs a real sign-out/sign-in; the 'started before Explorer' check covers the attach logic |
| ➖ not covered | Sleep/wake and lock/unlock | a CI machine cannot sleep or lock its session; pausing while locked uses the same path as 'covered-pauses' |
| ➖ not covered | Lower frame rate on battery | a CI machine has no battery; the page caps the frame rate at 15 when the shell reports battery power |
| ➖ not covered | Smoothness and power use on real hardware | this machine renders without a GPU |
