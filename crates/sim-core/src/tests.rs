use crate::config::Config;
use crate::world::*;

const T0: i64 = 1_790_000_000_000; // a fixed wall-clock start (UTC ms)
const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
const TZ: i32 = 60; // UTC+1

fn world(seed: u64) -> (World, Config) {
    let cfg = Config::default_config();
    (World::generate(seed, 26, T0, TZ, &cfg), cfg)
}

#[test]
fn generation_is_deterministic_per_seed() {
    let (a, _) = world(1);
    let (b, _) = world(1);
    let (c, _) = world(2);
    assert_eq!(a, b);
    assert_ne!(a.tiles, c.tiles);
    assert!(a.trees.len() > 40, "{} trees", a.trees.len());
    assert!(a.trees.iter().all(|t| a.tile(t.col, t.row) == Some(Tile::Grass)));
}

#[test]
fn same_inputs_give_the_same_world_regardless_of_call_pattern() {
    let (mut one, cfg) = world(5);
    let mut many = one.clone();
    one.advance(T0 + 20 * HOUR, TZ, &cfg);
    let mut t = T0;
    while t < T0 + 20 * HOUR {
        t += 7 * MIN + 13_000; // odd steps with sub-minute remainders
        many.advance(t.min(T0 + 20 * HOUR), TZ, &cfg);
    }
    assert_eq!(one, many);
}

#[test]
fn save_and_load_continue_identically() {
    let (mut a, cfg) = world(9);
    a.advance(T0 + 30 * HOUR, TZ, &cfg);
    let json = serde_json::to_string(&a).unwrap();
    let mut b: World = serde_json::from_str(&json).unwrap();
    assert_eq!(a, b);
    a.advance(T0 + 60 * HOUR, TZ, &cfg);
    b.advance(T0 + 60 * HOUR, TZ, &cfg);
    assert_eq!(a, b);
}

#[test]
fn offline_progress_is_capped() {
    let (mut w, cfg) = world(3);
    let r = w.advance(T0 + 72 * HOUR, TZ, &cfg);
    assert_eq!(r.simulated_minutes, 24 * 60);
    assert_eq!(r.skipped_minutes, 48 * 60);
    assert_eq!(w.last_wall_ms, T0 + 72 * HOUR);
    assert_eq!(w.minutes, 24 * 60);
}

#[test]
fn huge_jump_is_capped_too() {
    let (mut w, cfg) = world(3);
    let r = w.advance(T0 + 365 * 24 * HOUR, TZ, &cfg);
    assert_eq!(r.simulated_minutes, 24 * 60);
    assert_eq!(w.last_wall_ms, T0 + 365 * 24 * HOUR);
}

#[test]
fn small_clock_rollback_waits_without_double_credit() {
    let (mut w, cfg) = world(4);
    w.advance(T0 + 2 * HOUR, TZ, &cfg);
    let before = w.clone();
    let r = w.advance(T0 + 2 * HOUR - 5 * MIN, TZ, &cfg);
    assert_eq!(r.clock_rollback_minutes, 5);
    assert!(!r.rebased);
    assert_eq!(w, before);
    // Once the clock passes the old time again, only the new minutes count.
    let r = w.advance(T0 + 2 * HOUR + 3 * MIN, TZ, &cfg);
    assert_eq!(r.simulated_minutes, 3);
}

#[test]
fn large_clock_rollback_rebases() {
    let (mut w, cfg) = world(4);
    w.advance(T0 + 10 * HOUR, TZ, &cfg);
    let r = w.advance(T0 - 48 * HOUR, TZ, &cfg);
    assert!(r.rebased);
    assert_eq!(w.last_wall_ms, T0 - 48 * HOUR);
    let r = w.advance(T0 - 47 * HOUR, TZ, &cfg);
    assert_eq!(r.simulated_minutes, 60);
}

#[test]
fn sleep_gap_counts_like_being_offline() {
    // A laptop that slept 8 hours: the next advance catches up 8 hours once.
    let (mut w, cfg) = world(6);
    w.advance(T0 + HOUR, TZ, &cfg);
    let r = w.advance(T0 + 9 * HOUR, TZ, &cfg);
    assert_eq!(r.simulated_minutes, 8 * 60);
    let r = w.advance(T0 + 9 * HOUR + 30_000, TZ, &cfg);
    assert_eq!(r.simulated_minutes, 0);
}

#[test]
fn resources_stay_within_bounds() {
    let (mut w, cfg) = world(7);
    for day in 1..=40 {
        w.advance(T0 + day * 24 * HOUR, TZ, &cfg);
        let r = w.resources;
        let c = &cfg.economy.resources;
        for (v, cap) in [(r.sunlight, c.sunlight.cap), (r.water, c.water.cap), (r.wood, c.wood.cap), (r.essence, c.essence.cap)] {
            assert!(v.is_finite() && v >= 0.0 && v <= cap, "{v} vs cap {cap}");
        }
    }
}

#[test]
fn sunlight_is_produced_by_day_only() {
    let (mut w, cfg) = world(8);
    // Start at local midnight so the next hours are night.
    let midnight_utc = (T0 / (24 * HOUR) + 1) * 24 * HOUR - TZ as i64 * MIN;
    w.last_wall_ms = midnight_utc;
    w.resources.sunlight = 0.0;
    w.advance(midnight_utc + 4 * HOUR, TZ, &cfg); // 00:00 → 04:00
    assert_eq!(w.resources.sunlight, 0.0);
    w.advance(midnight_utc + 13 * HOUR, TZ, &cfg); // → 13:00
    assert!(w.resources.sunlight > 0.0);
}

#[test]
fn saplings_grow_up_when_fed() {
    let (mut w, cfg) = world(10);
    w.trees.retain(|t| t.growth < 1.0);
    let id = w.trees[0].id;
    w.trees.iter_mut().for_each(|t| t.growth = 0.0);
    let rule = &cfg.species[w.trees[0].species.key()];
    let hours = rule.growth_hours[0];
    // Plenty of resources every hour.
    let mut t = T0;
    while t < T0 + ((hours + 2.0) * HOUR as f64) as i64 {
        t += HOUR;
        w.resources.sunlight = 400.0;
        w.resources.water = 400.0;
        w.advance(t, TZ, &cfg);
    }
    let tree = w.trees.iter().find(|t| t.id == id).unwrap();
    assert!(tree.stage() >= 1, "growth {}", tree.growth);
}

#[test]
fn starving_trees_do_not_grow() {
    let (mut w, cfg) = world(11);
    let before: Vec<f64> = w.trees.iter().map(|t| t.growth).collect();
    let mut cfg2 = cfg.clone();
    cfg2.economy.sunlight_per_canopy_hour = 0.0;
    cfg2.economy.water_per_water_tile_hour = 0.0;
    cfg2.economy.rain_chance_per_day = 0.0;
    w.resources = Resources::default();
    w.advance(T0 + 20 * HOUR, TZ, &cfg2);
    let after: Vec<f64> = w.trees.iter().map(|t| t.growth).collect();
    assert_eq!(before.len(), after.len());
    assert_eq!(before, after);
}

#[test]
fn the_forest_spreads_but_respects_water_and_density() {
    let (mut w, cfg) = world(12);
    let start = w.trees.len();
    for day in 1..=30 {
        w.resources.sunlight = 400.0;
        w.resources.water = 400.0;
        w.advance(T0 + day * 24 * HOUR, TZ, &cfg);
    }
    assert!(w.trees.len() > start, "no saplings in 30 days");
    let grass = w.tiles.iter().filter(|t| **t == Tile::Grass).count() as f64;
    assert!(w.trees.len() as f64 <= grass * cfg.economy.tree_density_cap + 1.0);
    for t in &w.trees {
        assert_eq!(w.tile(t.col, t.row), Some(Tile::Grass));
    }
    let mut tiles: Vec<(i32, i32)> = w.trees.iter().map(|t| (t.col, t.row)).collect();
    tiles.sort_unstable();
    let n = tiles.len();
    tiles.dedup();
    assert_eq!(tiles.len(), n, "two trees on one tile");
    assert!(w.journal.iter().any(|e| e.kind == "sprout"));
}

#[test]
fn animals_arrive_stay_in_bounds_and_drink() {
    let (mut w, cfg) = world(13);
    let mut drank = false;
    for hour in 1..=72 {
        w.advance(T0 + hour * HOUR, TZ, &cfg);
        for a in &w.animals {
            assert!(a.x >= 0.0 && a.y >= 0.0 && a.x <= (w.size - 1) as f64 && a.y <= (w.size - 1) as f64);
            if matches!(a.activity, Activity::Drink { .. }) {
                drank = true;
            }
        }
    }
    assert!(w.count_animals(AnimalKind::Rabbit) > 0);
    assert!(w.count_animals(AnimalKind::Deer) > 0);
    assert!(drank, "no animal drank in three days");
}

#[test]
fn rabbits_flee_from_a_fox() {
    let (mut w, cfg) = world(14);
    w.animals.clear();
    w.animals.push(Animal { id: 1, kind: AnimalKind::Rabbit, x: 10.0, y: 10.0, tx: 10.0, ty: 10.0, activity: Activity::Idle { minutes: 30 }, thirst: 0.0 });
    w.animals.push(Animal { id: 2, kind: AnimalKind::Fox, x: 11.0, y: 10.0, tx: 11.0, ty: 10.0, activity: Activity::Idle { minutes: 30 }, thirst: 0.0 });
    // Midday so nobody sleeps.
    let noon = (T0 / (24 * HOUR) + 1) * 24 * HOUR + 12 * HOUR - TZ as i64 * MIN;
    w.last_wall_ms = noon;
    w.advance(noon + MIN, TZ, &cfg);
    let rabbit = &w.animals[0];
    assert_eq!(rabbit.activity, Activity::Flee);
    assert!(rabbit.x < 10.0, "moved towards the fox: {}", rabbit.x);
}

#[test]
fn a_month_simulates_quickly() {
    let (mut w, cfg) = world(15);
    let start = std::time::Instant::now();
    for day in 1..=30 {
        w.advance(T0 + day * 24 * HOUR, TZ, &cfg);
    }
    let ms = start.elapsed().as_millis();
    // 43,200 ticks; generous bound for debug builds on slow CI machines.
    assert!(ms < 5000, "{ms} ms");
}

#[test]
fn snapshot_serialises_for_the_renderer() {
    let (w, _) = world(16);
    let json = serde_json::to_value(w.snapshot()).unwrap();
    assert_eq!(json["size"], 26);
    assert!(json["trees"][0]["stage"].is_string());
    assert!(json["tiles"][0].is_string());
    assert!(json["daylight"].is_number());
}
