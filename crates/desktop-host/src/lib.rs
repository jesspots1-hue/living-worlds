//! Native desktop integration for Living Worlds.
//!
//! This crate is the only place that knows about the Windows shell window
//! hierarchy. It has no dependency on Tauri: callers hand it a raw window
//! handle (`RawHwnd`) and it parents that window behind the desktop icons.
//!
//! The crate is split in two:
//! * [`model`] holds the platform-independent logic (which shell layout we
//!   are on, which window to parent to, where each monitor's window goes).
//!   It works against the [`model::ShellApi`] trait, so it is unit-tested on
//!   any OS with a fake window tree.
//! * `win32` (Windows only) implements `ShellApi` with real Win32 calls and
//!   performs the attach / detach.

pub mod model;

#[cfg(windows)]
pub mod win32;

pub use model::{
    discover, AttachTarget, DiscoverError, MonitorInfo, Rect, ShellLayout, ShellLayoutKind,
};

/// A window handle passed across the crate boundary as a plain integer, so
/// the caller's `windows` crate version does not have to match ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub struct RawHwnd(pub isize);
