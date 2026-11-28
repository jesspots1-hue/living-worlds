//! The world state and its rules. Everything here is deterministic: the same
//! saved state plus the same sequence of `advance` calls gives the same world.
//!
//! Time: one simulation tick is one real minute. Ticks are stamped with the
//! wall-clock minute they represent, so day/night, hourly and daily rules line
//! up with the player's local time, also during offline catch-up.
use crate::buildings::{Building, Discovery};
use crate::config::{Config, Species as SpeciesRule};
use crate::rng::{hash01, Rng};
use serde::{Deserialize, Serialize};

pub const STATE_VERSION: u32 = 1;
const MINUTE_MS: i64 = 60_000;
const JOURNAL_LEN: usize = 200;
const MAX_LOGS: usize = 6;
const SPROUT_COST: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tile {
    Grass,
    Water,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Species {
    Oak,
    Pine,
    Birch,
}

impl Species {
    pub const ALL: [Species; 3] = [Species::Oak, Species::Pine, Species::Birch];
    pub fn key(self) -> &'static str {
        match self {
            Species::Oak => "oak",
            Species::Pine => "pine",
            Species::Birch => "birch",
        }
    }
    pub fn name(self) -> &'static str {
        self.key()
    }
}

pub const STAGES: [&str; 4] = ["sapling", "young", "mature", "ancient"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tree {
    pub id: u32,
    pub species: Species,
    pub col: i32,
    pub row: i32,
    /// Offset inside the tile, in 1x screen pixels (decoration only).
    pub dx: f32,
    pub dy: f32,
    /// 0..3: the integer part is the stage, the fraction is progress to the next.
    pub growth: f64,
    pub age_hours: f64,
}

impl Tree {
    pub fn stage(&self) -> usize {
        (self.growth.floor() as usize).min(3)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropKind {
    Rock,
    Bush,
    Flowers,
    Mushrooms,
    Reeds,
    Log,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prop {
    pub kind: PropKind,
    pub variant: u8,
    pub col: i32,
    pub row: i32,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimalKind {
    Rabbit,
    Deer,
    Fox,
    Bird,
}

impl AnimalKind {
    pub const ALL: [AnimalKind; 4] = [AnimalKind::Rabbit, AnimalKind::Deer, AnimalKind::Fox, AnimalKind::Bird];
    pub fn key(self) -> &'static str {
        match self {
            AnimalKind::Rabbit => "rabbit",
            AnimalKind::Deer => "deer",
            AnimalKind::Fox => "fox",
            AnimalKind::Bird => "bird",
        }
    }
    fn nocturnal(self) -> bool {
        self == AnimalKind::Fox
    }
    fn drinks(self) -> bool {
        self != AnimalKind::Bird
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Activity {
    Idle { minutes: u32 },
    Wander,
    SeekWater,
    Drink { minutes: u32 },
    Flee,
    Sleep,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Animal {
    pub id: u32,
    pub kind: AnimalKind,
    /// Position and target in tile coordinates (col, row), fractional.
    pub x: f64,
    pub y: f64,
    pub tx: f64,
    pub ty: f64,
    pub activity: Activity,
    /// 0 = just drank, 1 = very thirsty.
    pub thirst: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Resources {
    pub sunlight: f64,
    pub water: f64,
    pub wood: f64,
    pub essence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub wall_ms: i64,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub version: u32,
    pub seed: u64,
    pub size: i32,
    pub tiles: Vec<Tile>,
    pub trees: Vec<Tree>,
    pub props: Vec<Prop>,
    pub animals: Vec<Animal>,
    pub resources: Resources,
    pub rng: Rng,
    pub next_id: u32,
    /// Minutes simulated since the world was created.
    pub minutes: u64,
    /// Wall-clock time (UTC ms) the world has been simulated up to.
    pub last_wall_ms: i64,
    /// Local time offset in minutes used for the last tick.
    pub tz_offset_min: i32,
    pub journal: Vec<Event>,
    // Added in Phase 3; `default` lets older saves load unchanged.
    #[serde(default)]
    pub buildings: Vec<Building>,
    #[serde(default)]
    pub discoveries: Vec<Discovery>,
    /// Trees that became ancient while the world ran (not the ones it started with).
    #[serde(default)]
    pub ancient_grown: u32,
    /// Building kinds the player has unlocked (they stay unlocked).
    #[serde(default)]
    pub unlocked: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvanceReport {
    pub simulated_minutes: u64,
    /// Time beyond the offline cap that was not simulated.
    pub skipped_minutes: u64,
    /// The clock went backwards by this many minutes.
    pub clock_rollback_minutes: u64,
    /// A large rollback: the world accepted the new clock as its time base.
    pub rebased: bool,
}

/// 0 at night .. 1 at full day, from the local minute of the day.
pub fn daylight(minute_of_day: i64) -> f64 {
    let h = minute_of_day as f64 / 60.0;
    let smooth = |a: f64, b: f64, x: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    smooth(5.5, 8.0, h) * (1.0 - smooth(18.0, 20.5, h))
}

fn local_minute_of_day(wall_ms: i64, tz_offset_min: i32) -> i64 {
    (wall_ms.div_euclid(MINUTE_MS) + tz_offset_min as i64).rem_euclid(1440)
}

impl World {
    /// A new world: a diorama with a stream and a forest that is denser at the edges.
    pub fn generate(seed: u64, size: i32, now_ms: i64, tz_offset_min: i32, cfg: &Config) -> World {
        let mut rng = Rng::new(seed);
        let phase = rng.next_f64() * std::f64::consts::TAU;
        let mut tiles = Vec::with_capacity((size * size) as usize);
        for row in 0..size {
            for col in 0..size {
                let center = size as f64 * 0.42 + (col as f64 * 0.13 + phase).sin() * 2.6 + col as f64 * 0.08;
                let c = center.floor() as i32;
                tiles.push(if row == c || row == c + 1 { Tile::Water } else { Tile::Grass });
            }
        }
        let r = &cfg.economy.resources;
        let mut w = World {
            version: STATE_VERSION,
            seed,
            size,
            tiles,
            trees: vec![],
            props: vec![],
            animals: vec![],
            resources: Resources {
                sunlight: r.sunlight.start,
                water: r.water.start,
                wood: r.wood.start,
                essence: r.essence.start,
            },
            rng,
            next_id: 1,
            minutes: 0,
            last_wall_ms: now_ms,
            tz_offset_min,
            journal: vec![],
            buildings: vec![],
            discoveries: vec![],
            ancient_grown: 0,
            unlocked: vec![],
        };
        let mid = (size - 1) as f64 / 2.0;
        for row in 0..size {
            for col in 0..size {
                if w.tile(col, row) != Some(Tile::Grass) {
                    continue;
                }
                let h = |k: u64| hash01(col as i64, row as i64, seed.wrapping_mul(31).wrapping_add(k));
                let dx = ((h(1) - 0.5) * 16.0) as f32;
                let dy = ((h(2) - 0.5) * 8.0) as f32;
                let edge = (col as f64 - mid).abs().max((row as f64 - mid).abs()) / mid;
                let near_water = w.near_water(col, row);
                let tree_chance = if near_water { 0.02 } else { 0.06 + edge * edge * 0.42 };
                let roll = h(3);
                if roll < tree_chance {
                    let s = h(4);
                    let species = if s < 0.45 { Species::Oak } else if s < 0.75 { Species::Pine } else { Species::Birch };
                    let g = h(5);
                    let stage = if g < 0.12 { 0 } else if g < 0.35 { 1 } else if g < 0.88 { 2 } else { 3 };
                    let growth = stage as f64 + if stage < 3 { h(6) * 0.9 } else { 0.0 };
                    let id = w.take_id();
                    w.trees.push(Tree { id, species, col, row, dx, dy, growth, age_hours: growth * 100.0 });
                } else if near_water && roll < 0.35 {
                    w.props.push(Prop { kind: PropKind::Reeds, variant: 0, col, row, dx: dx * 0.5, dy: dy * 0.5 });
                } else if roll < tree_chance + 0.1 {
                    let p = h(6);
                    let v = h(7);
                    let (kind, variant) = if p < 0.3 {
                        (PropKind::Flowers, (v * 3.0) as u8)
                    } else if p < 0.55 {
                        (PropKind::Bush, (v * 2.0) as u8)
                    } else if p < 0.72 {
                        (PropKind::Rock, (v * 3.0) as u8)
                    } else if p < 0.84 {
                        (PropKind::Mushrooms, 0)
                    } else if p < 0.9 && edge < 0.8 {
                        (PropKind::Log, 0)
                    } else {
                        continue;
                    };
                    w.props.push(Prop { kind, variant, col, row, dx, dy });
                }
            }
        }
        // A first visitor or two, so the world is alive from the start.
        w.arrivals(now_ms, cfg);
        w.log(now_ms, "created", "A new forest took root.");
        w.check_progress(cfg, now_ms);
        w
    }

    pub fn tile(&self, col: i32, row: i32) -> Option<Tile> {
        if col < 0 || row < 0 || col >= self.size || row >= self.size {
            return None;
        }
        self.tiles.get((row * self.size + col) as usize).copied()
    }

    fn near_water(&self, col: i32, row: i32) -> bool {
        (-1..=1).any(|dc| (-1..=1).any(|dr| self.tile(col + dc, row + dr) == Some(Tile::Water)))
    }

    pub(crate) fn take_id_pub(&mut self) -> u32 {
        self.take_id()
    }
    pub(crate) fn log_pub(&mut self, wall_ms: i64, kind: &str, text: impl Into<String>) {
        self.log(wall_ms, kind, text)
    }
    pub(crate) fn clamp_pub(&mut self, cfg: &Config) {
        self.resources = clamp_resources(self.resources, cfg, self.wood_bonus(cfg));
    }
    pub(crate) fn trim_journal_pub(&mut self) {
        if self.journal.len() > JOURNAL_LEN {
            let extra = self.journal.len() - JOURNAL_LEN;
            self.journal.drain(..extra);
        }
    }
    fn wood_bonus(&self, cfg: &Config) -> f64 {
        self.count_effect(cfg, |e| e.wood_capacity)
    }
    pub(crate) fn plant(&mut self, species: Species, col: i32, row: i32, wall_ms: i64) {
        let dx = self.rng.range(-8.0, 8.0) as f32;
        let dy = self.rng.range(-4.0, 4.0) as f32;
        let id = self.take_id();
        self.trees.push(Tree { id, species, col, row, dx, dy, growth: 0.0, age_hours: 0.0 });
        self.log(wall_ms, "sprout", format!("A young {} sprouted.", species.name()));
    }

    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn log(&mut self, wall_ms: i64, kind: &str, text: impl Into<String>) {
        self.journal.push(Event { wall_ms, kind: kind.into(), text: text.into() });
        if self.journal.len() > JOURNAL_LEN {
            let extra = self.journal.len() - JOURNAL_LEN;
            self.journal.drain(..extra);
        }
    }

    pub fn tree_at(&self, col: i32, row: i32) -> bool {
        self.trees.iter().any(|t| t.col == col && t.row == row)
    }

    pub fn count_props(&self, kind: PropKind) -> usize {
        self.props.iter().filter(|p| p.kind == kind).count()
    }

    pub fn count_animals(&self, kind: AnimalKind) -> usize {
        self.animals.iter().filter(|a| a.kind == kind).count()
    }

    fn grass_tiles(&self) -> usize {
        self.tiles.iter().filter(|t| **t == Tile::Grass).count()
    }

    fn water_tiles(&self) -> usize {
        self.tiles.iter().filter(|t| **t == Tile::Water).count()
    }

    // ------------------------------------------------------------ time

    /// Bring the world up to `now_ms` (UTC). Handles offline catch-up (capped),
    /// clock rollbacks and huge jumps. Safe to call as often as you like.
    pub fn advance(&mut self, now_ms: i64, tz_offset_min: i32, cfg: &Config) -> AdvanceReport {
        let mut report = AdvanceReport::default();
        self.tz_offset_min = tz_offset_min;
        if now_ms < self.last_wall_ms {
            let back = ((self.last_wall_ms - now_ms) / MINUTE_MS) as u64;
            report.clock_rollback_minutes = back;
            if back as i64 > cfg.economy.small_clock_rollback_minutes {
                // The clock was really changed (or the save came from the future):
                // accept the new time base rather than freezing the world.
                self.last_wall_ms = now_ms;
                report.rebased = true;
                self.log(now_ms, "clock", format!("The clock went back {back} minutes; the forest follows the new time."));
            }
            return report;
        }
        let gap = ((now_ms - self.last_wall_ms) / MINUTE_MS) as u64;
        if gap == 0 {
            return report;
        }
        let cap = (cfg.economy.offline_cap_hours * 60.0).max(0.0) as u64;
        let simulate = gap.min(cap);
        let skipped = gap - simulate;
        // Simulate the most recent minutes, so time of day matches what really happened.
        let start = self.last_wall_ms + skipped as i64 * MINUTE_MS;
        for i in 1..=simulate as i64 {
            self.tick(start + i * MINUTE_MS, cfg);
        }
        self.last_wall_ms += gap as i64 * MINUTE_MS;
        report.simulated_minutes = simulate;
        report.skipped_minutes = skipped;
        report
    }

    /// One minute, stamped with the wall-clock time at its end.
    fn tick(&mut self, wall_ms: i64, cfg: &Config) {
        self.minutes += 1;
        let minute_of_day = local_minute_of_day(wall_ms, self.tz_offset_min);
        let light = daylight(minute_of_day);
        self.step_animals(light, cfg);
        if minute_of_day % 60 == 0 {
            self.hourly(light, cfg);
            if light < 0.1 {
                self.discover("fireflies", wall_ms);
            }
            self.check_progress(cfg, wall_ms);
        }
        if minute_of_day == 0 {
            self.daily(wall_ms, cfg);
            self.building_days(cfg, wall_ms);
        }
    }

    // ------------------------------------------------------------ economy

    fn canopy(&self, cfg: &Config, t: &Tree) -> f64 {
        let rule = &cfg.species[t.species.key()];
        let s = t.stage();
        let frac = t.growth - s as f64;
        let a = rule.canopy[s];
        let b = rule.canopy[(s + 1).min(3)];
        a + (b - a) * frac
    }

    fn hourly(&mut self, light: f64, cfg: &Config) {
        let e = &cfg.economy;
        let canopy: f64 = self.trees.iter().map(|t| self.canopy(cfg, t)).sum();
        let mut res = self.resources;
        res.sunlight += canopy * e.sunlight_per_canopy_hour * light;
        res.water += self.water_tiles() as f64 * e.water_per_water_tile_hour;
        // Trees grow by using sunlight and water; when short, they share what there is.
        let mut ancient = 0usize;
        for t in self.trees.iter_mut() {
            t.age_hours += 1.0;
            if t.growth >= 3.0 {
                ancient += 1;
                continue;
            }
            let rule: &SpeciesRule = &cfg.species[t.species.key()];
            let need_sun = e.growth_sunlight_per_hour * rule.sun_need;
            let need_water = e.growth_water_per_hour * rule.water_need;
            let f = (res.sunlight / need_sun).min(res.water / need_water).clamp(0.0, 1.0);
            res.sunlight -= need_sun * f;
            res.water -= need_water * f;
            let before = t.stage();
            t.growth = (t.growth + f / rule.growth_hours[before]).min(3.0);
            if t.growth >= 3.0 {
                self.ancient_grown += 1;
            }
        }
        res.essence += ancient as f64 * e.essence_per_ancient_tree_hour;
        res.water += self.count_effect(cfg, |x| x.water_per_hour);
        res.essence += self.count_effect(cfg, |x| x.essence_per_hour);
        let bonus = self.wood_bonus(cfg);
        self.resources = clamp_resources(res, cfg, bonus);
    }

    fn daily(&mut self, wall_ms: i64, cfg: &Config) {
        let e = cfg.economy.clone();
        if self.rng.chance(e.rain_chance_per_day) {
            self.resources.water += e.rain_water;
            self.clamp_pub(cfg);
            self.log(wall_ms, "rain", "It rained in the night. The stream is full.");
        }
        // Fallen branches from grown trees: the steady source of wood.
        let grown = self.trees.iter().filter(|t| t.stage() >= 2).count();
        if grown > 0 && e.wood_per_tree_day > 0.0 {
            self.resources.wood += grown as f64 * e.wood_per_tree_day;
            self.clamp_pub(cfg);
        }
        // Seeding: mature and ancient trees may drop a sapling nearby.
        let mut ids: Vec<u32> = self.trees.iter().filter(|t| t.stage() >= 2).map(|t| t.id).collect();
        ids.sort_unstable();
        let cap = (self.grass_tiles() as f64 * e.tree_density_cap) as usize;
        for id in ids {
            if self.trees.len() >= cap {
                break;
            }
            let Some(parent) = self.trees.iter().find(|t| t.id == id).cloned() else { continue };
            let rule = &cfg.species[parent.species.key()];
            if !self.rng.chance(rule.seed_chance_per_day) {
                continue;
            }
            // A new sapling needs a little sunlight and water to take root.
            if self.resources.sunlight < SPROUT_COST || self.resources.water < SPROUT_COST {
                continue;
            }
            let col = parent.col + self.rng.below(5) as i32 - 2;
            let row = parent.row + self.rng.below(5) as i32 - 2;
            if self.tile(col, row) != Some(Tile::Grass) || self.tree_at(col, row) || self.building_covering(cfg, col, row, None).is_some() {
                continue;
            }
            // Too much shade: a sapling needs a gap in the canopy.
            let neighbours = self
                .trees
                .iter()
                .filter(|t| (t.col - col).abs() <= 1 && (t.row - row).abs() <= 1 && t.stage() >= 2)
                .count();
            if neighbours >= 2 {
                continue;
            }
            if self.props.iter().any(|p| p.col == col && p.row == row && matches!(p.kind, PropKind::Rock | PropKind::Log)) {
                continue;
            }
            self.plant(parent.species, col, row, wall_ms);
            self.resources.sunlight -= SPROUT_COST;
            self.resources.water -= SPROUT_COST;
        }
        // Old trees eventually fall and leave wood and a log behind.
        let mut fallen = vec![];
        for t in &self.trees {
            let rule = &cfg.species[t.species.key()];
            if t.growth >= 3.0 && t.age_hours / 24.0 > rule.lifespan_days {
                fallen.push(t.id);
            }
        }
        for id in fallen {
            if !self.rng.chance(0.2) {
                continue;
            }
            if let Some(i) = self.trees.iter().position(|t| t.id == id) {
                let t = self.trees.remove(i);
                self.resources.wood += e.wood_per_fallen_tree;
                self.clamp_pub(cfg);
                self.props.push(Prop { kind: PropKind::Log, variant: 0, col: t.col, row: t.row, dx: t.dx, dy: t.dy });
                while self.count_props(PropKind::Log) > MAX_LOGS {
                    if let Some(j) = self.props.iter().position(|p| p.kind == PropKind::Log) {
                        self.props.remove(j);
                    }
                }
                self.log(wall_ms, "fell", format!("An ancient {} fell. Its wood is yours.", t.species.name()));
            }
        }
        self.departures(wall_ms, cfg);
        self.arrivals(wall_ms, cfg);
    }

    // ------------------------------------------------------------ animals

    fn habitat_ok(&self, kind: AnimalKind, cfg: &Config) -> bool {
        let rule = &cfg.economy.animals[kind.key()];
        let trees = self.trees.iter().filter(|t| t.stage() >= 1).count() as u32;
        let flowers = self.count_props(PropKind::Flowers) as u32;
        let rabbits = self.count_animals(AnimalKind::Rabbit) as u32;
        trees >= rule.needs_trees && flowers >= rule.needs_flowers && rabbits >= rule.needs_rabbits
    }

    fn arrivals(&mut self, wall_ms: i64, cfg: &Config) {
        for kind in AnimalKind::ALL {
            let rule = &cfg.economy.animals[kind.key()];
            let extra = if kind == AnimalKind::Bird { self.count_effect(cfg, |e| e.bird_capacity as f64) as u32 } else { 0 };
            if self.count_animals(kind) as u32 >= rule.max + extra || !self.habitat_ok(kind, cfg) {
                continue;
            }
            // Arrive at a random grass tile on the world's edge.
            for _ in 0..20 {
                let along = self.rng.below(self.size as u32) as i32;
                let (col, row) = match self.rng.below(4) {
                    0 => (along, 0),
                    1 => (along, self.size - 1),
                    2 => (0, along),
                    _ => (self.size - 1, along),
                };
                if self.tile(col, row) == Some(Tile::Grass) {
                    let id = self.take_id();
                    self.animals.push(Animal {
                        id,
                        kind,
                        x: col as f64,
                        y: row as f64,
                        tx: col as f64,
                        ty: row as f64,
                        activity: Activity::Idle { minutes: 1 },
                        thirst: 0.2,
                    });
                    let text = match kind {
                        AnimalKind::Rabbit => "A rabbit hopped into the clearing.",
                        AnimalKind::Deer => "A deer stepped out of the trees.",
                        AnimalKind::Fox => "A fox has started to visit at dusk.",
                        AnimalKind::Bird => "Birds have started nesting in the old trees.",
                    };
                    self.log(wall_ms, "arrival", text);
                    break;
                }
            }
        }
    }

    fn departures(&mut self, wall_ms: i64, cfg: &Config) {
        for kind in AnimalKind::ALL {
            if self.count_animals(kind) > 0 && !self.habitat_ok(kind, cfg) {
                if let Some(i) = self.animals.iter().position(|a| a.kind == kind) {
                    self.animals.remove(i);
                    self.log(wall_ms, "departure", format!("A {} left the forest.", kind.key()));
                }
            }
        }
    }

    fn random_grass_near(&mut self, x: f64, y: f64, radius: i32) -> (f64, f64) {
        for _ in 0..12 {
            let col = x.round() as i32 + self.rng.below((radius * 2 + 1) as u32) as i32 - radius;
            let row = y.round() as i32 + self.rng.below((radius * 2 + 1) as u32) as i32 - radius;
            if self.tile(col, row) == Some(Tile::Grass) {
                return (col as f64 + self.rng.range(-0.3, 0.3), row as f64 + self.rng.range(-0.3, 0.3));
            }
        }
        (x, y)
    }

    fn nearest_shore(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let mut best: Option<(f64, f64, f64)> = None;
        for row in 0..self.size {
            for col in 0..self.size {
                if self.tile(col, row) == Some(Tile::Grass) && self.near_water(col, row) {
                    let d = (col as f64 - x).powi(2) + (row as f64 - y).powi(2);
                    if best.is_none_or(|b| d < b.2) {
                        best = Some((col as f64, row as f64, d));
                    }
                }
            }
        }
        best.map(|b| (b.0, b.1))
    }

    fn step_animals(&mut self, light: f64, cfg: &Config) {
        let foxes: Vec<(f64, f64)> =
            self.animals.iter().filter(|a| a.kind == AnimalKind::Fox).map(|a| (a.x, a.y)).collect();
        let max = (self.size - 1) as f64;
        for i in 0..self.animals.len() {
            let mut a = self.animals[i].clone();
            let rule = &cfg.economy.animals[a.kind.key()];
            let asleep_time = if a.kind.nocturnal() { light > 0.6 } else { light < 0.15 };
            if a.kind.drinks() {
                a.thirst = (a.thirst + 1.0 / 600.0).min(1.0);
            }
            let fox_near = a.kind == AnimalKind::Rabbit
                && foxes.iter().any(|(fx, fy)| (fx - a.x).hypot(fy - a.y) < 3.0);
            let mut speed = rule.speed;
            a.activity = match a.activity {
                _ if fox_near => {
                    let (fx, fy) = foxes
                        .iter()
                        .copied()
                        .min_by(|p, q| ((p.0 - a.x).hypot(p.1 - a.y)).total_cmp(&(q.0 - a.x).hypot(q.1 - a.y)))
                        .unwrap_or((a.x, a.y));
                    let (dx, dy) = (a.x - fx, a.y - fy);
                    let len = dx.hypot(dy).max(0.1);
                    a.tx = (a.x + dx / len * 5.0).clamp(0.0, max);
                    a.ty = (a.y + dy / len * 5.0).clamp(0.0, max);
                    speed *= 1.6;
                    Activity::Flee
                }
                Activity::Sleep if asleep_time => Activity::Sleep,
                Activity::Sleep => Activity::Idle { minutes: 3 },
                _ if asleep_time && !matches!(a.activity, Activity::Drink { .. }) => {
                    a.tx = a.x;
                    a.ty = a.y;
                    Activity::Sleep
                }
                Activity::Drink { minutes } if minutes > 1 => Activity::Drink { minutes: minutes - 1 },
                Activity::Drink { .. } => {
                    a.thirst = 0.0;
                    Activity::Idle { minutes: 10 }
                }
                Activity::Idle { minutes } if minutes > 1 => Activity::Idle { minutes: minutes - 1 },
                Activity::Idle { .. } => {
                    if a.kind.drinks() && a.thirst > 0.7 {
                        if let Some((sx, sy)) = self.nearest_shore(a.x, a.y) {
                            a.tx = sx;
                            a.ty = sy;
                        }
                        Activity::SeekWater
                    } else if self.rng.chance(0.7) {
                        let radius = if a.kind == AnimalKind::Bird { 10 } else { 4 };
                        let (tx, ty) = self.random_grass_near(a.x, a.y, radius);
                        a.tx = tx;
                        a.ty = ty;
                        Activity::Wander
                    } else {
                        Activity::Idle { minutes: 5 + self.rng.below(25) }
                    }
                }
                other => other,
            };
            // Move towards the target.
            let (dx, dy) = (a.tx - a.x, a.ty - a.y);
            let dist = dx.hypot(dy);
            if dist > 1e-9 {
                let step = speed.min(dist);
                a.x = (a.x + dx / dist * step).clamp(0.0, max);
                a.y = (a.y + dy / dist * step).clamp(0.0, max);
            }
            if dist <= speed {
                a.activity = match a.activity {
                    Activity::Wander => Activity::Idle { minutes: 5 + self.rng.below(25) },
                    Activity::SeekWater => Activity::Drink { minutes: 5 },
                    Activity::Flee => Activity::Idle { minutes: 10 },
                    other => other,
                };
            }
            self.animals[i] = a;
        }
    }
}

fn clamp_resources(r: Resources, cfg: &Config, wood_bonus: f64) -> Resources {
    let c = &cfg.economy.resources;
    let f = |v: f64, cap: f64| if v.is_finite() { v.clamp(0.0, cap) } else { 0.0 };
    Resources {
        sunlight: f(r.sunlight, c.sunlight.cap),
        water: f(r.water, c.water.cap),
        wood: f(r.wood, c.wood.cap + wood_bonus),
        essence: f(r.essence, c.essence.cap),
    }
}

// ---------------------------------------------------------------- snapshot

/// What the renderer and the interface need: no RNG state, no internals.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot<'a> {
    pub size: i32,
    pub seed: u64,
    pub tiles: &'a [Tile],
    pub trees: Vec<TreeView>,
    pub props: &'a [Prop],
    pub animals: &'a [Animal],
    pub resources: Resources,
    pub minute_of_day: i64,
    pub daylight: f64,
    pub wall_ms: i64,
    pub journal: &'a [Event],
    pub buildings: &'a [Building],
    pub discoveries: &'a [Discovery],
    /// How many discoveries exist, so the journal can show progress.
    pub discoveries_total: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeView {
    pub id: u32,
    pub species: Species,
    pub stage: &'static str,
    pub growth: f64,
    pub col: i32,
    pub row: i32,
    pub dx: f32,
    pub dy: f32,
}

impl World {
    pub fn snapshot(&self) -> Snapshot<'_> {
        let m = local_minute_of_day(self.last_wall_ms, self.tz_offset_min);
        Snapshot {
            size: self.size,
            seed: self.seed,
            tiles: &self.tiles,
            trees: self
                .trees
                .iter()
                .map(|t| TreeView {
                    id: t.id,
                    species: t.species,
                    stage: STAGES[t.stage()],
                    growth: t.growth,
                    col: t.col,
                    row: t.row,
                    dx: t.dx,
                    dy: t.dy,
                })
                .collect(),
            props: &self.props,
            animals: &self.animals,
            resources: self.resources,
            minute_of_day: m,
            daylight: daylight(m),
            wall_ms: self.last_wall_ms,
            journal: &self.journal[self.journal.len().saturating_sub(60)..],
            buildings: &self.buildings,
            discoveries: &self.discoveries,
            discoveries_total: crate::buildings::DISCOVERIES.len(),
        }
    }
}
