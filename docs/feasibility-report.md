# Living Worlds: technical feasibility report (Phase 0)

Date: 28 November 2026
Status (updated 28 Nov 2026, 16:15 CET): **the proof of concept runs as a real desktop wallpaper on both Windows desktop layouts in automated tests.** These tests drive the real app with real mouse and keyboard input on GitHub's Windows Server 2022 machines (build 20348, classic WorkerW layout) and Windows Server 2025 machines (build 26100, the same shell generation as Windows 11 24H2, raised-desktop layout). See section 10. Not yet covered: several physical monitors, mixed DPI, sign-in autostart, sleep/lock, and real-GPU performance.

## 1. Summary

A Tauri 2 window can be made into a real desktop wallpaper, but not through Tauri itself. It needs a small native layer that re-parents the window into Explorer's desktop window tree, below the icon layer. That technique (the `Progman` / `WorkerW` approach) is what every major live-wallpaper product on Windows uses (Lively Wallpaper, Wallpaper Engine and others). It relies on an **undocumented** Explorer message (`0x052C`), and Windows 11 24H2 changed the window hierarchy it depends on. Both facts make it the project's largest technical risk, so the native layer is built to detect the layout, recover automatically, and fail visibly rather than silently.

Recommendation: **proceed with Tauri 2 + Rust + PixiJS**, with the wallpaper integration isolated in its own Rust crate (`crates/desktop-host`). Do not start Phase 1 until the test protocol passes on at least one Windows 10 machine, one Windows 11 23H2-or-earlier machine and one Windows 11 24H2/25H2 machine, including one multi-monitor, mixed-DPI setup.

## 2. Environment inspected

| Item | Found |
|---|---|
| Build machine | Linux x86_64 cloud container (no Windows, no GPU) |
| Rust | 1.97.0, with `x86_64-pc-windows-msvc` target added for cross-checking |
| Node / npm | 22.23 / 10.9 |
| Windows test device | **None available to the build environment.** The linked device is a Mac. Windows testing has to be done on Jess's Windows PC (or a CI runner for build-only checks). |
| Repository | None yet. The code lives in the project files for now. |

## 3. Stack versions and compatibility (checked 28 Nov 2026)

| Component | Version chosen | Notes |
|---|---|---|
| Tauri | 2.12.x (crate), CLI 2.12.6, `@tauri-apps/api` 2.13 | Tauri 3 is in alpha (3.0.0-alpha.6). Stay on 2.x stable; reassess at 3.0 stable. |
| `windows` crate | 0.62 | Same version Tauri 2.12 uses, so only one copy is compiled. |
| PixiJS | 8.23 | WebGL (WebGPU optional) in WebView2. Works under Vite 8 with no extra config. |
| Vite / Vitest | 8.4 / 5.1 | |
| TypeScript | 7.0 (native compiler) | Strict mode, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`. |
| WebView2 | Evergreen runtime | Preinstalled on Windows 11 and current Windows 10. The installer uses the bootstrapper if it is missing. |
| SQLite | Not used in Phase 0 | Planned via `rusqlite` in the Rust core (see section 7). |

Compatibility checks performed: the Rust workspace builds and passes clippy with zero warnings for `x86_64-pc-windows-msvc` (type-check only, no link). The front end type-checks, builds with Vite and renders in headless Chromium. A complete Windows x64 test build (`living-worlds.exe`, `WebView2Loader.dll`, `wallpaper-probe.exe`) was cross-compiled with the MinGW toolchain. It links, but has never been launched. Release builds should use the MSVC toolchain on a Windows CI runner (workflow included). The Microsoft CRT download that MSVC cross-compiling needs is blocked in this environment.

## 4. How the wallpaper integration works

Sources: Microsoft's guidance as quoted by the Lively Wallpaper maintainers ([lively#2074](https://github.com/lively-community/lively/issues/2074)), the 2026 write-ups on the 24H2 change ([Astra Desk, dev.to](https://dev.to/abdelhamid_qaiss_16bb6fd9/how-i-put-a-video-wallpaper-behind-the-windows-11-desktop-icons-and-what-changed-in-24h2-56j0), [codenamew, dev.to](https://dev.to/codenamew/how-does-a-live-wallpaper-draw-behind-your-desktop-icons-on-windows-1193)) and fixes in open-source wallpaper apps ([VibingWrapper#7](https://github.com/youllook/VibingWrapper/pull/7), [beautiful-wallpaper#83](https://github.com/C0uki/beautiful-wallpaper/pull/83)). `0x052C` is not in Microsoft's public documentation. The SetParent, SetWindowPos and layered-window rules used are documented Win32 behaviour.

**Legacy layout (Windows 10, Windows 11 up to 23H2).** Sending `0x052C` to the `Progman` window makes Explorer move the icon view (`SHELLDLL_DefView`) into a new top-level `WorkerW` and create a second, empty `WorkerW` directly below it. That empty `WorkerW` is where the wallpaper is painted. Our window becomes its child.

**Raised-desktop layout (Windows 11 24H2+).** `SHELLDLL_DefView` stays a child of `Progman`, and the wallpaper `WorkerW` is created as another child of `Progman` below it. Microsoft's guidance for this layout is to add your own `WS_EX_LAYERED` child of `Progman` (alpha 255), z-ordered below DefView and above the WorkerW. The old "find the next top-level WorkerW" search picks an unrelated window here, which is why many wallpaper apps broke on 24H2.

**What `desktop-host` does:**

1. Find `Progman`. If it is missing (Explorer still starting or restarting), report it and retry every 2 seconds.
2. Send `0x052C` with `(0xD, 1)`, then inspect. If nothing matches, send `(0, 0)` and inspect again. Sources disagree on which parameters 24H2 needs, so both are tried.
3. Detect the layout: if `Progman` has both a DefView and a WorkerW child, it is the raised layout. Otherwise, find the top-level window hosting DefView and take the first `WorkerW` below it. An unrecognised tree is an error, not a guess.
4. Attach: clear `WS_POPUP` and set `WS_CHILD` *before* `SetParent` (as the SetParent docs require), hide the window from the taskbar and Alt+Tab, add `WS_EX_LAYERED` (alpha 255) for the raised layout, place it directly below DefView, and push Explorer's WorkerW to the bottom.
5. Every 2 seconds, check that the parent still exists, that we still have the right parent, that the z-order is right, and that the monitor set (positions, resolutions, DPI) has not changed. If anything is off, detach, rediscover and reattach. When nothing changed, this is a handful of cheap handle checks.
6. On quit or detach, restore the window styles and ask Explorer to repaint the user's normal wallpaper.

The discovery logic is written against a small `ShellApi` trait, so it is unit-tested on any OS with simulated window trees (legacy, 24H2, already-split, fallback parameters, unknown layout). The tests prove the algorithm. They do not prove that Explorer behaves the way the sources describe.

## 5. Proof-of-concept scope versus the brief

| Brief requirement | How the PoC addresses it | Verified here? |
|---|---|---|
| 1. Renders behind desktop icons | Native attach as above | **No: needs Windows** |
| 2. Icons remain clickable | The window sits below `SHELLDLL_DefView`, which keeps receiving input | **No: needs Windows** |
| 3. Taskbar remains functional | The window is a child of the desktop, never topmost, has no taskbar button | **No: needs Windows** |
| 4. Wallpaper animates | PixiJS scene with a frame cap (15/30/60), pause and reduced motion | Renders and animates in headless Chromium. **Not yet inside WebView2 on the desktop.** |
| 5. Separate interaction interface | Tray icon opens a normal control-panel window. Closing it hides it. | Panel UI renders in a browser. **The tray needs Windows.** |
| 6. Survives desktop interactions | Watchdog: Explorer restart, Win+D, monitor changes, login race | Logic unit-tested. **Behaviour needs Windows.** |
| 7. Multiple monitors | One wallpaper window per monitor, placed in the parent's coordinate space, so negative coordinates are handled | Coordinate maths unit-tested. **Needs a real multi-monitor setup.** |
| DPI scaling | The renderer measures its real pixel ratio and sizes the world by the monitor's own DPI. The overlay shows both values. | Maths unit-tested. **Needs 125/150%/mixed-DPI testing.** |
| Startup behaviour | Autostart toggle (registry Run key via the Tauri plugin). Starts quietly in the tray with `--autostart` and retries until Explorer is ready. | **Needs Windows.** |

The scene is **placeholder art**, procedurally drawn and labelled as such on screen. It exists to prove animation, isometric layout and depth ordering, not the art direction.

## 6. Risks

| # | Risk | Likelihood / impact | Mitigation |
|---|---|---|---|
| R1 | `0x052C` is undocumented. A Windows update could change or remove it (24H2 already changed the hierarchy). | Medium / critical | Layout detection with an explicit error state. A probe tool (`wallpaper-probe.exe`) dumps the shell tree for diagnosis. Track Lively Wallpaper's issue tracker as an early-warning signal. Fallback below. |
| R2 | Mouse and keyboard input never reach the wallpaper, because the icon layer sits on top by design. | Certain / design | Accept it: the wallpaper is display-only and all interaction goes through the separate interface (see section 8). Do not install global mouse hooks: they would conflict with the privacy promises. |
| R3 | Input-queue coupling: a child of an Explorer window shares input processing with Explorer's thread, so a hung UI thread in our process can make the desktop unresponsive. | Medium / high | Keep the Tauri main thread free: simulation in a worker or the Rust core, no blocking work on the main thread, and message timeouts (`SMTO_ABORTIFHUNG`). Measure in Phase 4. |
| R4 | Tao or Tauri may re-apply window styles on its own events and undo `WS_CHILD`. | Low–medium / high | Never call Tauri's size or position APIs on an attached window, and only use the native layer. The watchdog would notice and re-attach. Verify on Windows. |
| R5 | Mixed-DPI: a child window inherits the DPI context of Explorer's top-level window, so WebView2 may report the wrong `devicePixelRatio` on secondary monitors. | Medium / medium | Render 1:1 to physical pixels using the measured ratio, and size the world from the monitor's own DPI. The overlay shows both values for testing. |
| R6 | WebView2 throttling: the page may be treated as hidden or occluded and drop to low FPS. | Low–medium / high | The overlay reports FPS and `visibilityState`. If needed, adjust WebView2 options or move the renderer to a native surface (fallback F2). |
| R7 | A crash leaves the last frame painted on the desktop until the wallpaper is refreshed. | Medium / low | Restore on normal quit. On next start, re-attach. Add a crash handler in Phase 5. |
| R8 | Explorer restart orphans the window. | Certain during restarts / medium | The watchdog sees the parent disappear and re-attaches within about 2 seconds. Explicitly in the test protocol. |
| R9 | Coexisting with other wallpaper engines (Wallpaper Engine, Lively) running at the same time. | Medium / medium | Detect and warn in Phase 4. Out of scope for the PoC. |
| R10 | Battery and GPU cost of a permanently rendering WebView. | Medium / medium | 30 FPS default cap, pause and reduced motion already present. Phase 4 adds pausing when the desktop is covered, on battery or when the display is off. Profile with real numbers. |
| R11 | No Windows machine is available to the build environment, so verification depends on manual test runs. | Certain / medium | A written test protocol, a built-in checklist and "copy report" in the panel, and a Windows CI job for build and unit tests once a repository exists. |

## 7. Alternatives considered

- **F1. Ordinary bottom-most borderless window** (`always_on_bottom`), as offered by `tauri-plugin-desktop-underlay`. It is simpler and fully documented, but it covers the desktop icons, or disappears on Win+D. That fails the core requirement. It is kept only as a diagnostic fallback, not as a product mode.
- **F2. Native renderer instead of WebView2** (Rust + wgpu drawing directly into the wallpaper window). Lower memory and more predictable frame pacing, but it gives up PixiJS, the web UI toolkit and fast art iteration. Reconsider only if Phase 0/4 measurements show WebView2 is too heavy (for example above about 150 MB or several % CPU at 30 FPS on a mid-range laptop).
- **F3. Existing Tauri plugins** (`tauri-plugin-wallpaper` 4.1, `tauri-plugin-desktop-underlay` 0.2.1). Neither documents 24H2 support or its mechanism, and the wallpaper attach is the one part of the product that must be fully understood and controlled, so we own it in a small crate instead.
- **F4. Electron.** No advantage over Tauri for this problem (the same native parenting is needed) and a much larger memory footprint.

Decision recorded in [adr/0001-wallpaper-integration.md](adr/0001-wallpaper-integration.md).

## 8. Interaction model consequence

Because the wallpaper cannot receive clicks, "inspect an animal" and "place a building" happen in the **game interface window**, not on the desktop itself. That window should render the *same* world (same renderer, same state) in an interactive view with zoom and pan. Opening it feels like "lifting the diorama off the desktop", and closing it returns to the clean wallpaper. The interface opens from the tray icon or an optional global hotkey (opt-in, using a registered hotkey rather than a keyboard hook). This fits the 80% passive / 20% interactive philosophy.

## 9. What remains to prove Phase 0

Run [phase0-test-protocol.md](phase0-test-protocol.md) on Windows 10, Windows 11 pre-24H2 and Windows 11 24H2/25H2, including a multi-monitor mixed-DPI setup, and send back the "Copy test report" output and the `wallpaper-probe` JSON. Phase 0 is complete only when those pass.

## 10. Automated Windows desktop results

The `desktop-e2e` tool (`tools/desktop-e2e`) runs on every push, twice per layout. The last run (`77fb388`) passed every check in all four jobs. Each run publishes its report and screenshots to the `e2e-results/windows-2022` and `e2e-results/windows-2025` branches.

| Check | Server 2022 (classic) | Server 2025 (24H2 layout) |
|---|---|---|
| Window parented behind the icons, correct z-order | pass (WorkerW) | pass (layered child of Progman) |
| Covers the monitor exactly | pass | pass |
| Forest visible / animating (~29.5 FPS at a 30 FPS cap) | pass | pass |
| Mouse over an icon hits Explorer, not the wallpaper | pass | pass |
| Real double-click opens a desktop icon | pass | pass |
| Right-click desktop menu | pass (classic menu) | pass (Windows 11 menu) |
| Taskbar receives the mouse along its whole length. A real click opens the Start menu (screenshot). | pass | pass |
| Interface window opens and closes, wallpaper stays | pass | pass |
| Win+D twice | pass | pass |
| Explorer killed and restarted: wallpaper comes back (the app restarts itself, within ~10 s) | pass | pass |
| Resolution 1024×768 → 1920×1080 and back | pass | pass |
| Started before Explorer exists: attaches when it appears | pass | pass |
| Quit restores the normal wallpaper | pass | pass |

Bugs the automation found and that are now fixed: PixiJS was blocked by the app's content security policy (fixed with `pixi.js/unsafe-eval`). Explorer restarts destroy the wallpaper windows together with Explorer's own windows. Recreating the WebView2 windows in the same process hung in 2 of 4 runs on the 24H2 layout, so the app now restarts itself cleanly in that case (a new copy waits for the old one to exit). That passed 4 of 4 runs.

Not provable on these machines: several physical monitors, 125/150%/mixed DPI, autostart after a real sign-in, sleep/lock, and performance with a real GPU. The runners render in software (CPU), so their CPU (12–98%) and memory (450–600 MB) figures are an upper bound, not a measurement of real hardware. Memory still needs attention in Phase 4: one WebView2 instance per monitor is the main cost.
