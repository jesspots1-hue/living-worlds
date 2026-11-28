# Living Worlds: repository structure and phased implementation plan

## Repository structure

```
living-worlds/
├── Cargo.toml                  Rust workspace
├── package.json, vite.config.ts, tsconfig.json
├── wallpaper.html, panel.html  Vite entry pages
├── crates/
│   ├── desktop-host/           Native Windows integration ONLY (Progman/WorkerW, monitors, DPI)
│   │   ├── src/model.rs        Platform-independent logic + unit tests
│   │   ├── src/win32.rs        Win32 calls (cfg(windows))
│   │   └── src/bin/probe.rs    wallpaper-probe diagnostic tool
│   ├── sim-core/               (Phase 2) deterministic simulation, economy, offline progress, in Rust
│   └── persistence/            (Phase 2) SQLite (rusqlite), migrations, backups
├── src-tauri/                  Thin Tauri shell: windows, tray, commands, recovery loop
├── src/                        TypeScript front end
│   ├── shared/                 IPC wrapper, settings, monitor/DPI maths
│   ├── wallpaper/              Wallpaper page (renderer entry)
│   ├── panel/                  Control panel / game interface
│   ├── render/                 (Phase 1) PixiJS renderer: iso projection, depth sort, atlases, lighting
│   ├── world/                  (Phase 1–3) world object model, view-side state
│   ├── ui/                     (Phase 3) build menu, journal, inspector
│   └── assets/                 (Phase 1) manifest, loaders, atlas metadata
├── config/                     (Phase 2) economy.json, species.json, buildings.json (data, not code)
├── assets/                     (Phase 1) source art, licences, style guide
└── docs/                       Reports, ADRs, test protocols
```

### Where the simulation lives

The brief prefers TypeScript for game logic. The recommendation is to put the **authoritative simulation and persistence in Rust** (`sim-core`, `persistence`) and keep **rendering, animation and UI in TypeScript**. Reasons:

- One wallpaper webview runs per monitor, plus the interface window. A single Rust-side world avoids N copies of the simulation disagreeing.
- The simulation keeps running (hourly ticks, saving) even when rendering is paused or the webviews are throttled.
- SQLite access, backups and crash-safe writes belong on the native side anyway.
- Deterministic tick logic is easy to test in Rust, and economy parameters still live in JSON config files.

If a TypeScript simulation is strongly preferred, the alternative is to run it in the interface window's process and broadcast state. That is workable but weaker on the points above. **This is a decision for Jess before Phase 2.**

## Phases

Each phase ends with a runnable build, passing tests and a short written result. Windows behaviour is only marked done after a test on Windows.

### Phase 0: technical feasibility (in progress)
- [x] Native `desktop-host` crate: legacy + 24H2 layout detection, attach/detach, z-order, health checks, monitor/DPI enumeration, probe tool. Unit tests for the logic.
- [x] Tauri shell: one wallpaper window per monitor, watchdog re-attach, tray, control panel, autostart toggle, single instance, restore on quit.
- [x] Placeholder animated scene with FPS cap, pause, reduced motion and a diagnostics overlay.
- [x] Feasibility report, ADR, Windows test protocol.
- [x] Automated desktop tests on Windows Server 2022 (classic layout) and 2025 (24H2 layout) on every push: all checks pass.
- [ ] Still needs a real PC: several monitors, mixed DPI, autostart after sign-in, sleep/lock, real-GPU performance.
- [ ] Measure idle CPU, GPU and memory at 30 and 60 FPS and record them.
- Exit criterion: all ten protocol checks pass on the three Windows versions.

### Phase 1: rendering prototype
- Asset style guide first (palette, light direction top-left, iso 2:1, tile 64×32 at 100%, scale rules, shadow rules), then a small asset set.
- Art pipeline: individual sprites → texture atlases (TexturePacker-style JSON) → PixiJS `Spritesheet`. Placeholder art clearly marked in the manifest.
- Renderer: chunked static ground (cached to render textures), sprite objects with depth sorting by (row+col, layer), water shader or animated tiles, wind sway via vertex offset or sprite skew, day/night lighting via colour matrix plus light overlays.
- Interactive world view in the interface window (zoom, limited pan), reusing the renderer.
- Performance budget: ≤ 2% CPU and ≤ 120 MB total at 30 FPS on a mid-range laptop. To be confirmed by measurement.

### Phase 2: living world
- `sim-core`: fixed-step deterministic ticks (real-time behaviours stay in the renderer; hourly and daily ticks run in the simulation), seeded RNG per world, offline catch-up capped at 24 h (configurable), and clamping of negative or huge time jumps. Uses a monotonic clock while running and wall clock between runs.
- Trees: species config, four growth stages with gradual visual interpolation.
- Resources: Sunlight, Water, Wood, Essence, with parameters in `config/economy.json`.
- Animals: lightweight state machines (idle, wander, seek, flee), spawn rules from the ecosystem state.
- `persistence`: SQLite schema + migrations, WAL mode, autosave, rolling backups, corruption detection and fallback to the last good backup.
- Tests: economy and offline progression (including clock rollback, sleep/hibernate gaps and the cap) are unit-tested.

### Phase 3: game mechanics
Buildings (eight types, from config), placement with preview, validation and explicit confirm or cancel, move and remove, unlocks, discoveries, journal.

### Phase 4: desktop integration hardening
Full game on the wallpaper layer. Pause when the desktop is fully covered, the display is off, the session is locked or the machine is on battery (reduced mode). Monitor selection. Coexistence with other wallpaper engines. Resilience soak test (24 h, sleep cycles, Explorer restarts). Profiling.

### Phase 5: polish and release
NSIS installer (per-user), first-launch experience, settings, backup and restore UI, crash handler that restores the desktop, code signing, release packaging, documentation.

## Open decisions for Jess
1. Rust-side simulation (recommended) or TypeScript simulation.
2. Repository: a GitHub repository is needed for version control checkpoints and a Windows CI build.
3. Art: commission or license an asset set, or produce one in-house to the style guide (Phase 1 needs this decision).
