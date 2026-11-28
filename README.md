# Living Worlds

A living isometric forest that runs as your Windows desktop wallpaper, with a calm, mostly passive idle game.

**Current state: Phase 0, technical feasibility.** This build proves (or disproves) the native wallpaper integration. The forest is placeholder art. Nothing here has been validated on Windows yet: see [docs/phase0-test-protocol.md](docs/phase0-test-protocol.md).

- [Feasibility report](docs/feasibility-report.md)
- [Repository structure and phased plan](docs/implementation-plan.md)
- [ADR 0001: wallpaper integration](docs/adr/0001-wallpaper-integration.md)

## Layout

| Path | What |
|---|---|
| `crates/desktop-host` | Native Windows integration (Progman/WorkerW, monitors, DPI) and the `wallpaper-probe` tool. No Tauri dependency. |
| `src-tauri` | Thin Tauri 2 shell: windows, tray, commands, re-attach watchdog. |
| `src/wallpaper` | Wallpaper page (PixiJS). |
| `src/panel` | Control panel. |
| `src/shared` | IPC, settings, DPI maths. |

## Develop

Requirements: Node 22+, Rust stable, and on Windows the WebView2 runtime (preinstalled on Windows 11) plus the MSVC build tools.

```sh
npm install
npm test                     # TypeScript unit tests
cargo test -p desktop-host   # native logic tests (any OS)
npm run dev                  # renderer in a browser: http://localhost:5173/wallpaper.html
npx tauri dev                # full app (Windows for the real wallpaper; other OSes open a preview window)
npx tauri build              # Windows installer (NSIS)
```

Build the probe: `cargo build -p desktop-host --release --bin wallpaper-probe`.

## Privacy

The app reads window class names and monitor geometry to find the desktop layer. It does not read window titles or contents, record input, take screenshots or use the network.
