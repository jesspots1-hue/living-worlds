# ADR 0001: Own the Windows wallpaper integration in a dedicated Rust crate

Status: accepted (pending Phase 0 validation on Windows)
Date: 2026-11-28

## Context

Living Worlds must render behind the desktop icons while Explorer, the icons and the taskbar keep working. Tauri has no wallpaper mode. The only approach used by shipping products is re-parenting into Explorer's `Progman`/`WorkerW` hierarchy via the undocumented `0x052C` message. Windows 11 24H2 changed that hierarchy (the "raised desktop"), which broke many implementations.

## Decision

- Implement the integration ourselves in `crates/desktop-host`, with no Tauri dependency, exchanging plain `isize` window handles.
- Keep platform-independent logic (layout detection, z-order targets, monitor geometry) behind a `ShellApi` trait so it is unit-testable on any OS.
- Support both the legacy and the raised layout, try both known `0x052C` parameter pairs, and treat an unrecognised tree as an error.
- Run one wallpaper window per monitor, and a watchdog on the main thread that re-attaches after Explorer restarts or monitor changes.
- Interaction happens in a separate window. The wallpaper is display-only.

## Consequences

- We own a small amount of unsafe Win32 code, and its maintenance when Windows changes.
- Third-party plugins are not used for the critical path.
- The renderer must not assume it can receive input or that `devicePixelRatio` is correct.
