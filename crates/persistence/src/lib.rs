//! Save storage for Living Worlds.
//!
//! One SQLite database (`world.db`, WAL mode) holds the current world as a
//! JSON document with a checksum. Rolling backups are full copies made with
//! SQLite's online backup API. Loading verifies the database and the checksum
//! and lets the caller validate the document; if anything is wrong it falls
//! back to the newest good backup and keeps the damaged file for inspection.
//!
//! The crate does not know the world's shape: it stores text, a format
//! version and a timestamp.
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DB_FILE: &str = "world.db";
pub const BACKUP_DIR: &str = "backups";

/// Schema migrations, applied in order; `PRAGMA user_version` records progress.
const MIGRATIONS: &[&str] = &[
    // 1: the world document
    "CREATE TABLE world (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        format_version INTEGER NOT NULL,
        saved_at_ms INTEGER NOT NULL,
        checksum TEXT NOT NULL,
        state TEXT NOT NULL
    );",
    // 2: free-form metadata (e.g. first launch, settings later)
    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Primary,
    Backup(PathBuf),
}

#[derive(Debug)]
pub struct Loaded<T> {
    pub value: T,
    pub source: Source,
    pub format_version: u32,
    pub saved_at_ms: i64,
    /// What went wrong on the way, if a fallback was needed.
    pub notes: Vec<String>,
}

pub struct Store {
    dir: PathBuf,
    keep_backups: usize,
}

/// FNV-1a 64-bit, hex: cheap detection of torn or edited documents.
pub fn checksum(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "FULL")?;
    migrate(&c)?;
    Ok(c)
}

fn migrate(c: &Connection) -> rusqlite::Result<()> {
    let current: usize = c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = c.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

fn read_doc(path: &Path) -> Result<(u32, i64, String), String> {
    if !path.exists() {
        return Err("no save file".into());
    }
    let c = open(path).map_err(|e| format!("cannot open: {e}"))?;
    let check: String = c
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| format!("integrity check failed: {e}"))?;
    if check != "ok" {
        return Err(format!("integrity check: {check}"));
    }
    let row: Option<(u32, i64, String, String)> = c
        .query_row("SELECT format_version, saved_at_ms, checksum, state FROM world WHERE id = 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional()
        .map_err(|e| format!("cannot read the world: {e}"))?;
    let (v, at, sum, state) = row.ok_or("the save holds no world")?;
    if checksum(&state) != sum {
        return Err("checksum mismatch: the saved world is damaged".into());
    }
    Ok((v, at, state))
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into(), keep_backups: 5 }
    }

    pub fn with_backups(mut self, keep: usize) -> Self {
        self.keep_backups = keep.max(1);
        self
    }

    pub fn db_path(&self) -> PathBuf {
        self.dir.join(DB_FILE)
    }

    fn backup_dir(&self) -> PathBuf {
        self.dir.join(BACKUP_DIR)
    }

    /// Write the world document atomically (one transaction).
    pub fn save(&self, format_version: u32, saved_at_ms: i64, state: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let c = open(&self.db_path()).map_err(|e| e.to_string())?;
        c.execute(
            "INSERT INTO world (id, format_version, saved_at_ms, checksum, state) VALUES (1, ?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET format_version = ?1, saved_at_ms = ?2, checksum = ?3, state = ?4",
            params![format_version, saved_at_ms, checksum(state), state],
        )
        .map_err(|e| e.to_string())?;
        // Fold the WAL back into the main file so a copy of world.db alone is complete.
        let _ = c.pragma_update(None, "wal_checkpoint", "TRUNCATE");
        Ok(())
    }

    /// Backups, newest first.
    pub fn backups(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(self.backup_dir())
            .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "db")).collect())
            .unwrap_or_default();
        v.sort();
        v.reverse();
        v
    }

    /// Copy the current save into backups/world-<ms>.db and drop the oldest beyond the limit.
    pub fn backup(&self, now_ms: i64) -> Result<PathBuf, String> {
        let src = self.db_path();
        read_doc(&src)?; // never back up a damaged save
        std::fs::create_dir_all(self.backup_dir()).map_err(|e| e.to_string())?;
        let dest = self.backup_dir().join(format!("world-{now_ms:015}.db"));
        let from = open(&src).map_err(|e| e.to_string())?;
        let mut to = Connection::open(&dest).map_err(|e| e.to_string())?;
        {
            let b = rusqlite::backup::Backup::new(&from, &mut to).map_err(|e| e.to_string())?;
            b.run_to_completion(64, Duration::from_millis(0), None).map_err(|e| e.to_string())?;
        }
        drop(to);
        for old in self.backups().into_iter().skip(self.keep_backups) {
            let _ = std::fs::remove_file(old);
        }
        Ok(dest)
    }

    /// Load the world, validating it with `parse`. Falls back to the newest
    /// good backup. Ok(None) means there is nothing to load (first launch, or
    /// everything is damaged: see the notes in the error-free path via `load_report`).
    pub fn load<T>(&self, mut parse: impl FnMut(u32, &str) -> Result<T, String>) -> (Option<Loaded<T>>, Vec<String>) {
        let mut notes = vec![];
        let primary = self.db_path();
        let first_launch = !primary.exists() && self.backups().is_empty();
        if first_launch {
            return (None, notes);
        }
        match read_doc(&primary).and_then(|(v, at, s)| parse(v, &s).map(|t| (v, at, t))) {
            Ok((v, at, value)) => {
                return (Some(Loaded { value, source: Source::Primary, format_version: v, saved_at_ms: at, notes: notes.clone() }), notes)
            }
            Err(e) => {
                notes.push(format!("current save unusable: {e}"));
                if primary.exists() {
                    let kept = self.dir.join(format!("{DB_FILE}.damaged"));
                    let _ = std::fs::remove_file(&kept);
                    for ext in ["", "-wal", "-shm"] {
                        let p = PathBuf::from(format!("{}{ext}", primary.display()));
                        let k = PathBuf::from(format!("{}{ext}", kept.display()));
                        if p.exists() {
                            let _ = std::fs::rename(&p, &k);
                        }
                    }
                    notes.push(format!("kept the damaged file as {}", kept.display()));
                }
            }
        }
        for b in self.backups() {
            match read_doc(&b).and_then(|(v, at, s)| parse(v, &s).map(|t| (v, at, t))) {
                Ok((v, at, value)) => {
                    // Restore it as the current save.
                    let _ = std::fs::copy(&b, &primary);
                    notes.push(format!("restored from backup {}", b.display()));
                    return (
                        Some(Loaded { value, source: Source::Backup(b), format_version: v, saved_at_ms: at, notes: notes.clone() }),
                        notes,
                    );
                }
                Err(e) => notes.push(format!("backup {} unusable: {e}", b.display())),
            }
        }
        (None, notes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp() -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("lw-persist-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn ok(_: u32, s: &str) -> Result<String, String> {
        if s.starts_with('{') { Ok(s.to_string()) } else { Err("not a world".into()) }
    }

    #[test]
    fn first_launch_has_nothing() {
        let s = Store::new(temp());
        let (l, notes) = s.load(ok);
        assert!(l.is_none());
        assert!(notes.is_empty());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let s = Store::new(temp());
        s.save(1, 1000, r#"{"a":1}"#).unwrap();
        s.save(1, 2000, r#"{"a":2}"#).unwrap();
        let (l, _) = s.load(ok);
        let l = l.unwrap();
        assert_eq!(l.value, r#"{"a":2}"#);
        assert_eq!(l.saved_at_ms, 2000);
        assert_eq!(l.source, Source::Primary);
    }

    #[test]
    fn migrations_are_idempotent() {
        let dir = temp();
        let s = Store::new(&dir);
        s.save(1, 1, "{}").unwrap();
        let c = open(&s.db_path()).unwrap();
        migrate(&c).unwrap();
        let v: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
    }

    #[test]
    fn backups_rotate() {
        let s = Store::new(temp()).with_backups(3);
        s.save(1, 1, "{}").unwrap();
        for t in 0..6 {
            s.backup(1000 + t).unwrap();
        }
        let b = s.backups();
        assert_eq!(b.len(), 3);
        assert!(b[0].to_string_lossy().contains("000000000001005"));
    }

    #[test]
    fn a_damaged_save_falls_back_to_the_newest_good_backup() {
        let dir = temp();
        let s = Store::new(&dir);
        s.save(1, 1, r#"{"day":1}"#).unwrap();
        s.backup(10).unwrap();
        s.save(1, 2, r#"{"day":2}"#).unwrap();
        s.backup(20).unwrap();
        s.save(1, 3, r#"{"day":3}"#).unwrap();
        // Overwrite the middle of the file with garbage.
        let path = s.db_path();
        let mut bytes = std::fs::read(&path).unwrap();
        let n = bytes.len();
        for b in &mut bytes[n / 4..n - 8] {
            *b = 0xAB;
        }
        std::fs::write(&path, bytes).unwrap();
        let (l, notes) = s.load(ok);
        let l = l.expect("fell back");
        assert_eq!(l.value, r#"{"day":2}"#);
        assert!(matches!(l.source, Source::Backup(_)));
        assert!(notes.iter().any(|n| n.contains("unusable")), "{notes:?}");
        assert!(dir.join("world.db.damaged").exists());
        // The restored backup is the current save again.
        let (again, _) = s.load(ok);
        assert_eq!(again.unwrap().source, Source::Primary);
    }

    #[test]
    fn an_edited_document_is_detected_by_its_checksum() {
        let s = Store::new(temp());
        s.save(1, 1, r#"{"ok":true}"#).unwrap();
        s.backup(5).unwrap();
        let c = Connection::open(s.db_path()).unwrap();
        c.execute("UPDATE world SET state = '{\"ok\":false}'", []).unwrap();
        drop(c);
        let (l, notes) = s.load(ok);
        assert_eq!(l.unwrap().value, r#"{"ok":true}"#);
        assert!(notes[0].contains("checksum"), "{notes:?}");
    }

    #[test]
    fn a_document_the_game_rejects_also_falls_back() {
        let s = Store::new(temp());
        s.save(1, 1, r#"{"good":1}"#).unwrap();
        s.backup(5).unwrap();
        s.save(1, 2, "garbage").unwrap();
        let (l, _) = s.load(ok);
        assert_eq!(l.unwrap().value, r#"{"good":1}"#);
    }

    #[test]
    fn everything_damaged_gives_none_with_notes() {
        let s = Store::new(temp());
        s.save(1, 1, "garbage").unwrap();
        let (l, notes) = s.load(ok);
        assert!(l.is_none());
        assert!(!notes.is_empty());
    }
}
