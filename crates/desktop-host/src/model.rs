//! Platform-independent wallpaper placement logic.
//!
//! Background (see docs/adr/0001-wallpaper-integration.md for sources):
//!
//! * **Legacy layout** (Windows 10, Windows 11 up to 23H2). Sending the
//!   undocumented message `0x052C` to `Progman` makes Explorer move the
//!   icon view (`SHELLDLL_DefView`) into a new top-level `WorkerW` and create
//!   a second, empty top-level `WorkerW` directly below it in z-order. That
//!   empty `WorkerW` is where the wallpaper is painted, so we parent into it.
//!
//! * **Raised-desktop layout** (Windows 11 24H2 and later). `Progman` keeps
//!   `SHELLDLL_DefView` as a direct child, and the wallpaper `WorkerW` is
//!   created as a *child of Progman*, z-ordered below DefView. Microsoft's
//!   guidance for this layout is to create a `WS_EX_LAYERED` child of
//!   Progman (alpha 255) placed below DefView and above the WorkerW.

use serde::Serialize;
use std::fmt::Debug;

pub const CLASS_PROGMAN: &str = "Progman";
pub const CLASS_WORKERW: &str = "WorkerW";
pub const CLASS_DEFVIEW: &str = "SHELLDLL_DefView";

/// Undocumented Progman message that makes Explorer create the wallpaper
/// WorkerW. Every live-wallpaper engine relies on it; it is not part of the
/// public Win32 API, which is the main long-term risk of this approach.
pub const MSG_SPAWN_WORKERW: u32 = 0x052C;

/// (wParam, lParam) pairs we try, in order. `(0xD, 1)` is what current
/// wallpaper engines send and is reported to be required on some 24H2
/// builds; `(0, 0)` is the long-standing classic value.
pub const SPAWN_PARAMS: [(usize, isize); 2] = [(0xD, 1), (0, 0)];

/// The read-only view of the shell window tree that discovery needs.
pub trait ShellApi {
    type Handle: Copy + Eq + Debug;

    /// The top-level `Progman` window, or `None` if Explorer's desktop is not
    /// running (for example during login or an Explorer restart).
    fn find_progman(&self) -> Option<Self::Handle>;

    /// Send [`MSG_SPAWN_WORKERW`] to Progman (with a timeout, never blocking
    /// forever on a hung Explorer).
    fn request_workerw(&self, progman: Self::Handle, wparam: usize, lparam: isize);

    /// Direct children of `parent` (or top-level windows when `None`) with
    /// their class names, in z-order from top to bottom.
    fn children(&self, parent: Option<Self::Handle>) -> Vec<(Self::Handle, String)>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ShellLayoutKind {
    /// Windows 10 / Windows 11 before 24H2.
    Legacy,
    /// Windows 11 24H2+ "raised desktop".
    Raised,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellLayout<H> {
    Legacy {
        /// Top-level window that now hosts SHELLDLL_DefView (the icons).
        icons_host: H,
        /// Empty top-level WorkerW directly below it: our parent.
        workerw: H,
    },
    Raised {
        progman: H,
        defview: H,
        workerw: H,
    },
}

impl<H: Copy> ShellLayout<H> {
    pub fn kind(&self) -> ShellLayoutKind {
        match self {
            ShellLayout::Legacy { .. } => ShellLayoutKind::Legacy,
            ShellLayout::Raised { .. } => ShellLayoutKind::Raised,
        }
    }

    /// How a wallpaper window must be parented and z-ordered for this layout.
    pub fn attach_target(&self) -> AttachTarget<H> {
        match *self {
            ShellLayout::Legacy { workerw, .. } => AttachTarget {
                parent: workerw,
                place_below: None,
                keep_below_us: None,
                layered: false,
            },
            ShellLayout::Raised {
                progman,
                defview,
                workerw,
            } => AttachTarget {
                parent: progman,
                place_below: Some(defview),
                keep_below_us: Some(workerw),
                layered: true,
            },
        }
    }
}

/// Where and how to attach a wallpaper window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachTarget<H> {
    /// New parent window.
    pub parent: H,
    /// Sibling our window must sit directly below (the icon view).
    pub place_below: Option<H>,
    /// Sibling that must stay below our window (Explorer's own wallpaper).
    pub keep_below_us: Option<H>,
    /// Whether the window needs `WS_EX_LAYERED` with alpha 255 to be drawn.
    pub layered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DiscoverError {
    /// No Progman window: Explorer is not running or not ready yet.
    NoProgman,
    /// Progman exists but did not create a wallpaper WorkerW we recognise.
    NoWorkerW,
}

impl std::fmt::Display for DiscoverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiscoverError::NoProgman => write!(f, "Explorer desktop (Progman) not found"),
            DiscoverError::NoWorkerW => {
                write!(
                    f,
                    "Explorer did not create a wallpaper WorkerW for any known layout"
                )
            }
        }
    }
}

impl std::error::Error for DiscoverError {}

fn first_of_class<H: Copy>(list: &[(H, String)], class: &str) -> Option<H> {
    list.iter().find(|(_, c)| c == class).map(|(h, _)| *h)
}

/// Inspect the current tree without sending any message.
pub fn inspect<A: ShellApi>(api: &A, progman: A::Handle) -> Option<ShellLayout<A::Handle>> {
    // Raised desktop: DefView and WorkerW are both children of Progman.
    let progman_children = api.children(Some(progman));
    if let (Some(defview), Some(workerw)) = (
        first_of_class(&progman_children, CLASS_DEFVIEW),
        first_of_class(&progman_children, CLASS_WORKERW),
    ) {
        return Some(ShellLayout::Raised {
            progman,
            defview,
            workerw,
        });
    }

    // Legacy: find the top-level window hosting DefView, then the first
    // WorkerW below it in z-order.
    let top = api.children(None);
    for (i, (host, _)) in top.iter().enumerate() {
        if *host == progman {
            // DefView still inside Progman means the split has not happened;
            // a WorkerW below Progman would be unrelated.
            continue;
        }
        let hosts_icons = first_of_class(&api.children(Some(*host)), CLASS_DEFVIEW).is_some();
        if hosts_icons {
            if let Some(workerw) = first_of_class(&top[i + 1..], CLASS_WORKERW) {
                return Some(ShellLayout::Legacy {
                    icons_host: *host,
                    workerw,
                });
            }
        }
    }
    None
}

/// Find (and if needed ask Explorer to create) the wallpaper layer.
pub fn discover<A: ShellApi>(api: &A) -> Result<ShellLayout<A::Handle>, DiscoverError> {
    let progman = api.find_progman().ok_or(DiscoverError::NoProgman)?;
    for (wparam, lparam) in SPAWN_PARAMS {
        api.request_workerw(progman, wparam, lparam);
        if let Some(layout) = inspect(api, progman) {
            return Ok(layout);
        }
    }
    Err(DiscoverError::NoWorkerW)
}

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MonitorInfo {
    /// Device name such as `\\.\DISPLAY1`.
    pub device: String,
    /// Full monitor area in physical screen pixels (can be negative).
    pub rect: Rect,
    /// Area excluding the taskbar.
    pub work: Rect,
    pub primary: bool,
    /// Effective DPI (96 = 100% scaling).
    pub dpi: u32,
}

/// Where a wallpaper window for `monitor` goes inside a parent whose client
/// area starts at `parent_origin` (screen coordinates). Child-window
/// coordinates are relative to the parent, so a monitor left of or above the
/// primary display (negative screen coordinates) still maps to positive
/// offsets.
pub fn child_rect(monitor: Rect, parent_origin: (i32, i32)) -> Rect {
    Rect {
        left: monitor.left - parent_origin.0,
        top: monitor.top - parent_origin.1,
        right: monitor.right - parent_origin.0,
        bottom: monitor.bottom - parent_origin.1,
    }
}

/// Stable fingerprint of the monitor configuration, used to notice monitor
/// plug/unplug, resolution, arrangement and DPI changes.
pub fn monitor_signature(monitors: &[MonitorInfo]) -> String {
    let mut parts: Vec<String> = monitors
        .iter()
        .map(|m| {
            format!(
                "{}:{},{},{},{}@{}{}",
                m.device,
                m.rect.left,
                m.rect.top,
                m.rect.right,
                m.rect.bottom,
                m.dpi,
                if m.primary { "*" } else { "" }
            )
        })
        .collect();
    parts.sort();
    parts.join("|")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A fake shell: a window tree that changes when 0x052C is "sent".
    struct FakeShell {
        progman: Option<u32>,
        tree: RefCell<HashMap<Option<u32>, Vec<(u32, String)>>>,
        on_spawn: RefCell<
            Vec<(
                (usize, isize),
                Box<dyn Fn(&mut HashMap<Option<u32>, Vec<(u32, String)>>)>,
            )>,
        >,
        sent: RefCell<Vec<(usize, isize)>>,
    }

    fn w(h: u32, c: &str) -> (u32, String) {
        (h, c.to_string())
    }

    impl FakeShell {
        fn new(progman: Option<u32>, tree: Vec<(Option<u32>, Vec<(u32, String)>)>) -> Self {
            FakeShell {
                progman,
                tree: RefCell::new(tree.into_iter().collect()),
                on_spawn: RefCell::new(vec![]),
                sent: RefCell::new(vec![]),
            }
        }
        fn when_sent(
            self,
            params: (usize, isize),
            f: impl Fn(&mut HashMap<Option<u32>, Vec<(u32, String)>>) + 'static,
        ) -> Self {
            self.on_spawn.borrow_mut().push((params, Box::new(f)));
            self
        }
    }

    impl ShellApi for FakeShell {
        type Handle = u32;
        fn find_progman(&self) -> Option<u32> {
            self.progman
        }
        fn request_workerw(&self, _p: u32, wparam: usize, lparam: isize) {
            self.sent.borrow_mut().push((wparam, lparam));
            for (params, f) in self.on_spawn.borrow().iter() {
                if *params == (wparam, lparam) {
                    f(&mut self.tree.borrow_mut());
                }
            }
        }
        fn children(&self, parent: Option<u32>) -> Vec<(u32, String)> {
            self.tree.borrow().get(&parent).cloned().unwrap_or_default()
        }
    }

    const PROGMAN: u32 = 1;
    const DEFVIEW: u32 = 2;

    #[test]
    fn no_explorer_is_reported() {
        let shell = FakeShell::new(None, vec![]);
        assert_eq!(discover(&shell), Err(DiscoverError::NoProgman));
    }

    #[test]
    fn legacy_layout_picks_workerw_below_icon_host() {
        // Before: Progman hosts DefView. After 0x052C: DefView moves to
        // WorkerW 10, empty WorkerW 11 is created below it.
        let shell = FakeShell::new(
            Some(PROGMAN),
            vec![
                (
                    None,
                    vec![
                        w(50, "Shell_TrayWnd"),
                        w(9, "WorkerW"),
                        w(PROGMAN, CLASS_PROGMAN),
                    ],
                ),
                (Some(PROGMAN), vec![w(DEFVIEW, CLASS_DEFVIEW)]),
            ],
        )
        .when_sent((0xD, 1), |t| {
            t.insert(
                None,
                vec![
                    w(50, "Shell_TrayWnd"),
                    w(9, "WorkerW"), // unrelated WorkerW above the icon host
                    w(10, "WorkerW"),
                    w(11, "WorkerW"),
                    w(PROGMAN, CLASS_PROGMAN),
                ],
            );
            t.insert(Some(PROGMAN), vec![]);
            t.insert(Some(10), vec![w(DEFVIEW, CLASS_DEFVIEW)]);
        });
        let layout = discover(&shell).unwrap();
        assert_eq!(
            layout,
            ShellLayout::Legacy {
                icons_host: 10,
                workerw: 11
            }
        );
        let t = layout.attach_target();
        assert_eq!(t.parent, 11);
        assert!(!t.layered);
    }

    #[test]
    fn raised_layout_on_24h2() {
        let shell = FakeShell::new(
            Some(PROGMAN),
            vec![
                (
                    None,
                    vec![w(50, "Shell_TrayWnd"), w(PROGMAN, CLASS_PROGMAN)],
                ),
                (Some(PROGMAN), vec![w(DEFVIEW, CLASS_DEFVIEW)]),
            ],
        )
        .when_sent((0xD, 1), |t| {
            t.insert(
                Some(PROGMAN),
                vec![w(DEFVIEW, CLASS_DEFVIEW), w(20, CLASS_WORKERW)],
            );
        });
        let layout = discover(&shell).unwrap();
        assert_eq!(layout.kind(), ShellLayoutKind::Raised);
        let t = layout.attach_target();
        assert_eq!(t.parent, PROGMAN);
        assert_eq!(t.place_below, Some(DEFVIEW));
        assert_eq!(t.keep_below_us, Some(20));
        assert!(t.layered);
    }

    #[test]
    fn falls_back_to_classic_params() {
        let shell = FakeShell::new(
            Some(PROGMAN),
            vec![
                (None, vec![w(PROGMAN, CLASS_PROGMAN)]),
                (Some(PROGMAN), vec![w(DEFVIEW, CLASS_DEFVIEW)]),
            ],
        )
        .when_sent((0, 0), |t| {
            t.insert(
                Some(PROGMAN),
                vec![w(DEFVIEW, CLASS_DEFVIEW), w(20, CLASS_WORKERW)],
            );
        });
        assert!(discover(&shell).is_ok());
        assert_eq!(*shell.sent.borrow(), vec![(0xD, 1), (0, 0)]);
    }

    #[test]
    fn already_spawned_layout_is_found_without_changes() {
        // Second app start: the split already exists.
        let shell = FakeShell::new(
            Some(PROGMAN),
            vec![
                (
                    None,
                    vec![
                        w(10, "WorkerW"),
                        w(11, "WorkerW"),
                        w(PROGMAN, CLASS_PROGMAN),
                    ],
                ),
                (Some(10), vec![w(DEFVIEW, CLASS_DEFVIEW)]),
            ],
        );
        assert_eq!(
            discover(&shell).unwrap(),
            ShellLayout::Legacy {
                icons_host: 10,
                workerw: 11
            }
        );
    }

    #[test]
    fn unknown_layout_is_an_error_not_a_guess() {
        let shell = FakeShell::new(
            Some(PROGMAN),
            vec![
                (None, vec![w(PROGMAN, CLASS_PROGMAN), w(30, "WorkerW")]),
                (Some(PROGMAN), vec![w(DEFVIEW, CLASS_DEFVIEW)]),
            ],
        );
        assert_eq!(discover(&shell), Err(DiscoverError::NoWorkerW));
    }

    #[test]
    fn child_rect_handles_negative_monitor_origins() {
        // Secondary monitor left of the primary; parent spans the virtual
        // screen starting at (-1920, -200).
        let left = Rect {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };
        let primary = Rect {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        let origin = (-1920, -200);
        assert_eq!(
            child_rect(left, origin),
            Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080
            }
        );
        assert_eq!(
            child_rect(primary, origin),
            Rect {
                left: 1920,
                top: 200,
                right: 4480,
                bottom: 1640
            }
        );
    }

    #[test]
    fn signature_detects_dpi_change_but_not_order() {
        let a = MonitorInfo {
            device: "D1".into(),
            rect: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            primary: true,
            dpi: 96,
        };
        let mut b = a.clone();
        b.device = "D2".into();
        b.primary = false;
        let s1 = monitor_signature(&[a.clone(), b.clone()]);
        assert_eq!(s1, monitor_signature(&[b.clone(), a.clone()]));
        let mut a2 = a;
        a2.dpi = 144;
        assert_ne!(s1, monitor_signature(&[a2, b]));
    }
}
