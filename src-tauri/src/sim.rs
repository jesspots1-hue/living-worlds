//! Runs the world simulation (sim-core) in the shell process: one world for
//! all windows, kept going even when rendering is paused, saved to SQLite.
//!
//! - On start: load the save (or a backup, or create a new world), then catch
//!   up the time the app was closed (capped, see config/economy.json).
//! - Every few seconds: advance to the wall clock; when a minute passed,
//!   broadcast a snapshot (`lw://world`) to every window.
//! - Every 5 minutes and on exit: save. Once a day: rolling backup.
use persistence::{Source, Store};
use serde::Serialize;
use sim_core::{AdvanceReport, Config, World, STATE_VERSION};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const WORLD_SIZE: i32 = 26;
const SAVE_EVERY: Duration = Duration::from_secs(5 * 60);
const BACKUP_EVERY_MS: i64 = 24 * 3600 * 1000;
pub const STEP: Duration = Duration::from_secs(5);

pub struct SimHost {
    inner: Mutex<Inner>,
}

struct Inner {
    world: World,
    cfg: Config,
    store: Store,
    last_save: Instant,
    last_backup_ms: i64,
    last_broadcast_minute: u64,
    pub load_notes: Vec<String>,
    pub last_advance: AdvanceReport,
}

pub use sim_core::buildings::PlacementCheck;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimStatus {
    pub data_dir: String,
    pub seed: u64,
    pub buildings: usize,
    pub saved_at_ms: i64,
    pub minutes: u64,
    pub trees: usize,
    pub animals: usize,
    pub load_notes: Vec<String>,
    pub last_advance: AdvanceReport,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn tz_offset_min() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

fn data_dir(app: &AppHandle) -> PathBuf {
    if let Ok(d) = std::env::var("LW_DATA_DIR") {
        return PathBuf::from(d);
    }
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("living-worlds"))
}

fn parse_world(version: u32, json: &str) -> Result<World, String> {
    if version > STATE_VERSION {
        return Err(format!("save format {version} is newer than this app ({STATE_VERSION})"));
    }
    let w: World = serde_json::from_str(json).map_err(|e| format!("cannot read the world: {e}"))?;
    if w.size <= 0 || w.tiles.len() != (w.size * w.size) as usize {
        return Err("the world's tile map is inconsistent".into());
    }
    Ok(w)
}

impl SimHost {
    pub fn start(app: &AppHandle) -> SimHost {
        let cfg = Config::default_config();
        let dir = data_dir(app);
        let store = Store::new(&dir);
        let (loaded, mut notes) = store.load(parse_world);
        let now = now_ms();
        let tz = tz_offset_min();
        let mut world = match loaded {
            Some(l) => {
                if let Source::Backup(p) = &l.source {
                    notes.push(format!("loaded from backup {}", p.display()));
                }
                l.value
            }
            None => {
                let seed = (now as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                notes.push("created a new world".into());
                World::generate(seed, WORLD_SIZE, now, tz, &cfg)
            }
        };
        let report = world.advance(now, tz, &cfg);
        if report.simulated_minutes > 0 {
            notes.push(format!(
                "caught up {} minutes while closed{}",
                report.simulated_minutes,
                if report.skipped_minutes > 0 { format!(" ({} more beyond the cap)", report.skipped_minutes) } else { String::new() }
            ));
        }
        let host = SimHost {
            inner: Mutex::new(Inner {
                world,
                cfg,
                store,
                last_save: Instant::now(),
                last_backup_ms: 0,
                last_broadcast_minute: u64::MAX,
                load_notes: notes,
                last_advance: report,
            }),
        };
        host.save(true);
        host
    }

    /// Advance to the wall clock; broadcast and save when due. Called every few seconds.
    pub fn step(&self, app: &AppHandle) {
        let mut inner = self.inner.lock().unwrap();
        let cfg = inner.cfg.clone();
        let report = inner.world.advance(now_ms(), tz_offset_min(), &cfg);
        if report != AdvanceReport::default() {
            inner.last_advance = report;
        }
        if inner.world.minutes != inner.last_broadcast_minute {
            inner.last_broadcast_minute = inner.world.minutes;
            if let Ok(json) = serde_json::to_value(inner.world.snapshot()) {
                let _ = app.emit("lw://world", json);
            }
        }
        let due = inner.last_save.elapsed() >= SAVE_EVERY;
        drop(inner);
        if due {
            self.save(false);
        }
    }

    /// Save now; with `backup`, also make a rolling backup if the last is a day old.
    pub fn save(&self, backup: bool) {
        let mut inner = self.inner.lock().unwrap();
        let json = match serde_json::to_string(&inner.world) {
            Ok(j) => j,
            Err(e) => {
                eprintln!("[sim] cannot serialise the world: {e}");
                return;
            }
        };
        let now = now_ms();
        if let Err(e) = inner.store.save(STATE_VERSION, now, &json) {
            eprintln!("[sim] save failed: {e}");
            inner.load_notes.push(format!("save failed: {e}"));
        }
        inner.last_save = Instant::now();
        // A small readable summary next to the database, for the automated
        // desktop test (did the world survive a restart?) and for support.
        if let Some(dir) = inner.store.db_path().parent() {
            let dir = dir.to_path_buf();
            drop(inner);
            let st = self.status();
            if let Ok(j) = serde_json::to_string_pretty(&st) {
                let _ = std::fs::write(dir.join("sim-status.json"), j);
            }
            inner = self.inner.lock().unwrap();
        }
        let newest = inner.store.backups().first().and_then(|p| {
            p.file_stem()?.to_str()?.strip_prefix("world-")?.parse::<i64>().ok()
        });
        inner.last_backup_ms = newest.unwrap_or(inner.last_backup_ms);
        if backup && now - inner.last_backup_ms >= BACKUP_EVERY_MS {
            match inner.store.backup(now) {
                Ok(_) => inner.last_backup_ms = now,
                Err(e) => eprintln!("[sim] backup failed: {e}"),
            }
        }
    }

    /// Run a player action, then save and broadcast at once.
    fn act<T>(&self, app: &AppHandle, f: impl FnOnce(&mut World, &Config, i64) -> T) -> T {
        let out = {
            let mut inner = self.inner.lock().unwrap();
            let cfg = inner.cfg.clone();
            let now = now_ms();
            // Catch up first so the action happens "now" in world time.
            inner.world.advance(now, tz_offset_min(), &cfg);
            f(&mut inner.world, &cfg, now)
        };
        self.save(false);
        if let Ok(json) = serde_json::to_value(self.inner.lock().unwrap().world.snapshot()) {
            let _ = app.emit("lw://world", json);
        }
        out
    }

    pub fn catalog(&self) -> Vec<sim_core::buildings::CatalogEntry> {
        let inner = self.inner.lock().unwrap();
        inner.world.catalog(&inner.cfg)
    }

    pub fn check_placement(&self, kind: &str, col: i32, row: i32, moving: Option<u32>) -> PlacementCheck {
        let inner = self.inner.lock().unwrap();
        PlacementCheck::from(inner.world.check_placement(&inner.cfg, kind, col, row, moving))
    }

    pub fn place(&self, app: &AppHandle, kind: &str, col: i32, row: i32) -> PlacementCheck {
        self.act(app, |w, cfg, now| PlacementCheck::from(w.place_building(cfg, kind, col, row, now).map(|_| ())))
    }

    pub fn move_building(&self, app: &AppHandle, id: u32, col: i32, row: i32) -> PlacementCheck {
        self.act(app, |w, cfg, now| PlacementCheck::from(w.move_building(cfg, id, col, row, now)))
    }

    pub fn remove_building(&self, app: &AppHandle, id: u32) -> PlacementCheck {
        self.act(app, |w, cfg, now| PlacementCheck::from(w.remove_building(cfg, id, now).map(|_| ())))
    }

    pub fn snapshot_json(&self) -> serde_json::Value {
        let inner = self.inner.lock().unwrap();
        serde_json::to_value(inner.world.snapshot()).unwrap_or_default()
    }

    pub fn status(&self) -> SimStatus {
        let inner = self.inner.lock().unwrap();
        SimStatus {
            data_dir: inner.store.db_path().display().to_string(),
            seed: inner.world.seed,
            buildings: inner.world.buildings.len(),
            saved_at_ms: now_ms(),
            minutes: inner.world.minutes,
            trees: inner.world.trees.len(),
            animals: inner.world.animals.len(),
            load_notes: inner.load_notes.clone(),
            last_advance: inner.last_advance,
        }
    }
}
