# Known limitations (after phases 0 to 4)

Everything below was either not tested on real hardware or is known to fail sometimes.
The automated Windows tests run on GitHub's virtual Windows machines (windows-2022 with
the older WorkerW desktop layout, windows-2025 with the Windows 11 24H2 layout), each twice
per change. Those machines have no GPU, no real monitors and no battery.

## Known to fail sometimes

- **Scaling change on the older desktop layout (Windows 10, Windows 11 before 24H2).**
  When the display scaling (DPI) changes while the app runs, the wallpaper sometimes stays
  hidden or wrongly sized until the next re-attach. Explorer moves the desktop to another
  window in that moment. The watchdog re-attaches after 6 s, which fixes it in most runs, but
  in about half of the test runs on windows-2022 one of the checks "dpi-change" or
  "monitor-unplug" still fails. On the 24H2 layout these checks pass every time.
  Workaround: restart the app after changing scaling.
- **Panel window paint on the older layout.** In one test run the panel window did not
  paint its first frame in time ("panel-opens"). It is the same run as above and is likely
  the same cause.
- **Desktop icon click on the older layout.** In one test run a double-click on a desktop
  icon did not reach the icon ("icon-click"). In all other runs it does. The cause is not
  known yet; it may be the test's simulated click rather than the app.

## Not tested on real hardware

- Real multiple monitors (tested with a virtual second monitor only) and real GPUs.
- Performance with a real GPU. Without a GPU (software rendering on the test machines) the
  wallpaper uses 50 to 99% of the total CPU while visible, and 0% while covered by a window.
- Starting automatically after sign-in (autostart is not built yet).
- Sleep, hibernate and the lock screen on a real machine (lock detection is built, but only
  the unlocked case is tested).
- Battery saving (the 15 fps cap on battery is built; the test machines have no battery).
- Keeping the forest after restarting the app on a real machine (save and reload are tested
  inside the test run; a full PC restart is not).

## Distribution

- The Windows build is **not code-signed**. Windows SmartScreen shows a warning on first
  start: click "Meer info" and then "Toch uitvoeren".
- The app needs Microsoft Edge WebView2. It ships with Windows 10 (recent updates) and
  Windows 11. The installer downloads it if it is missing; the portable exe does not.
