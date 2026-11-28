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

// ---------------------------------------------------------------- buildings

use crate::buildings::PlaceError;

/// A free grass tile (no tree, prop or building) for a footprint of w×h.
fn free_spot(w: &World, cfg: &Config, kind: &str) -> (i32, i32) {
    for row in 0..w.size {
        for col in 0..w.size {
            if w.check_placement(cfg, kind, col, row, None).is_ok() {
                return (col, row);
            }
        }
    }
    panic!("no free spot for {kind}");
}

fn rich(w: &mut World) {
    w.resources = Resources { sunlight: 500.0, water: 500.0, wood: 300.0, essence: 100.0 };
}

#[test]
fn starter_buildings_are_unlocked_and_can_be_placed() {
    let (mut w, cfg) = world(20);
    rich(&mut w);
    let (c, r) = free_spot(&w, &cfg, "birdhouse");
    let wood = w.resources.wood;
    let id = w.place_building(&cfg, "birdhouse", c, r, T0).unwrap();
    assert_eq!(w.resources.wood, wood - 8.0);
    assert_eq!(w.buildings.len(), 1);
    assert_eq!(w.buildings[0].id, id);
    assert!(w.discoveries.iter().any(|d| d.id == "first-building"));
}

#[test]
fn placement_is_validated_with_a_reason() {
    let (mut w, cfg) = world(21);
    rich(&mut w);
    assert_eq!(w.check_placement(&cfg, "bench", -1, 0, None), Err(PlaceError::OutOfBounds));
    assert_eq!(w.check_placement(&cfg, "nope", 1, 1, None), Err(PlaceError::UnknownBuilding));
    let water = (0..w.size * w.size).find(|i| w.tiles[*i as usize] == Tile::Water).unwrap();
    assert_eq!(w.check_placement(&cfg, "bench", water % w.size, water / w.size, None), Err(PlaceError::Water));
    let t = w.trees[0].clone();
    assert!(matches!(w.check_placement(&cfg, "bench", t.col, t.row, None), Err(PlaceError::Occupied { .. })));
    let (c, r) = free_spot(&w, &cfg, "bench");
    w.place_building(&cfg, "bench", c, r, T0).unwrap();
    assert!(matches!(w.check_placement(&cfg, "birdhouse", c, r, None), Err(PlaceError::Occupied { .. })));
    // A 2×2 cabin may not overlap the bench either.
    assert!(w.check_placement(&cfg, "cabin", c - 1, r - 1, None).is_err());
}

#[test]
fn cannot_build_without_resources() {
    let (mut w, cfg) = world(22);
    w.resources = Resources::default();
    let (c, r) = (0..w.size).flat_map(|r| (0..w.size).map(move |c| (c, r)))
        .find(|(c, r)| matches!(w.check_placement(&cfg, "birdhouse", *c, *r, None), Err(PlaceError::CannotAfford { .. })))
        .expect("an empty tile");
    assert_eq!(w.place_building(&cfg, "birdhouse", c, r, T0), Err(PlaceError::CannotAfford { missing: "wood".into() }));
    assert!(w.buildings.is_empty());
}

#[test]
fn locked_buildings_say_what_they_need() {
    let (mut w, cfg) = world(23);
    rich(&mut w);
    let entry = w.catalog(&cfg).into_iter().find(|e| e.kind == "cabin").unwrap();
    assert!(!entry.unlocked);
    assert!(entry.needs.contains("4 buildings"), "{}", entry.needs);
    let (c, r) = free_spot(&w, &cfg, "birdhouse");
    assert!(matches!(w.check_placement(&cfg, "cabin", c, r, None), Err(PlaceError::Locked { .. })));
}

#[test]
fn unlocks_happen_and_are_journaled() {
    let (mut w, cfg) = world(24);
    rich(&mut w);
    for kind in ["birdhouse", "bench", "birdhouse", "bench"] {
        let (c, r) = free_spot(&w, &cfg, kind);
        w.place_building(&cfg, kind, c, r, T0).unwrap();
    }
    assert!(w.unlocked.iter().any(|k| k == "cabin"));
    assert!(w.journal.iter().any(|e| e.kind == "unlock" && e.text.contains("cabin")));
    rich(&mut w);
    let (c, r) = free_spot(&w, &cfg, "cabin");
    w.place_building(&cfg, "cabin", c, r, T0).unwrap();
    // The cabin raises the wood cap.
    w.resources.wood = 10_000.0;
    w.clamp_pub(&cfg);
    assert_eq!(w.resources.wood, cfg.economy.resources.wood.cap + 200.0);
}

#[test]
fn move_and_remove() {
    let (mut w, cfg) = world(25);
    rich(&mut w);
    let (c, r) = free_spot(&w, &cfg, "bench");
    let id = w.place_building(&cfg, "bench", c, r, T0).unwrap();
    // Moving onto its own spot is allowed (it does not block itself).
    w.move_building(&cfg, id, c, r, T0).unwrap();
    let wood = w.resources.wood;
    let (c2, r2) = free_spot(&w, &cfg, "bench");
    w.move_building(&cfg, id, c2, r2, T0).unwrap();
    assert_eq!(w.resources.wood, wood, "moving is free");
    assert_eq!((w.buildings[0].col, w.buildings[0].row), (c2, r2));
    let refund = w.remove_building(&cfg, id, T0).unwrap();
    assert_eq!(refund.wood, 3.0);
    assert_eq!(w.resources.wood, wood + 3.0);
    assert!(w.buildings.is_empty());
    assert_eq!(w.remove_building(&cfg, id, T0), Err(PlaceError::NoSuchBuilding));
}

#[test]
fn well_and_shrine_produce_every_hour() {
    let (mut w, cfg) = world(26);
    rich(&mut w);
    w.unlocked.push("well".into());
    let (c, r) = free_spot(&w, &cfg, "well");
    w.place_building(&cfg, "well", c, r, T0).unwrap();
    let mut no_rain = cfg.clone();
    no_rain.economy.rain_chance_per_day = 0.0;
    no_rain.economy.water_per_water_tile_hour = 0.0;
    no_rain.economy.growth_water_per_hour = 0.0;
    w.resources.water = 0.0;
    w.advance(T0 + 3 * HOUR, TZ, &no_rain);
    assert!((w.resources.water - 6.0).abs() < 1e-6, "water {}", w.resources.water);
}

#[test]
fn nursery_plants_and_beehive_spreads_flowers() {
    let (mut w, cfg) = world(27);
    rich(&mut w);
    w.unlocked.extend(["nursery".to_string(), "beehive".to_string()]);
    let (c, r) = free_spot(&w, &cfg, "nursery");
    w.place_building(&cfg, "nursery", c, r, T0).unwrap();
    let (c2, r2) = free_spot(&w, &cfg, "beehive");
    w.place_building(&cfg, "beehive", c2, r2, T0).unwrap();
    let trees = w.trees.len();
    let flowers = w.count_props(PropKind::Flowers);
    for day in 1..=5 {
        rich(&mut w);
        w.advance(T0 + day * 24 * HOUR, TZ, &cfg);
    }
    assert!(w.trees.len() > trees);
    assert!(w.count_props(PropKind::Flowers) > flowers);
}

#[test]
fn discoveries_happen_over_time() {
    let (mut w, cfg) = world(28);
    for day in 1..=10 {
        w.advance(T0 + day * 24 * HOUR, TZ, &cfg);
    }
    let ids: Vec<&str> = w.discoveries.iter().map(|d| d.id.as_str()).collect();
    assert!(ids.contains(&"fireflies"), "{ids:?}");
    assert!(ids.contains(&"deer"), "{ids:?}");
    // Each discovery is recorded once.
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
}

#[test]
fn saves_from_before_buildings_still_load() {
    let (w, _) = world(29);
    let mut v = serde_json::to_value(&w).unwrap();
    let o = v.as_object_mut().unwrap();
    o.remove("buildings");
    o.remove("discoveries");
    o.remove("unlocked");
    let old: World = serde_json::from_value(v).unwrap();
    assert!(old.buildings.is_empty());
}

fn run_days(w: &mut World, cfg: &Config, days: i64) {
    let mut t = w.last_wall_ms;
    let end = t + days * 24 * HOUR;
    while t < end {
        t = (t + HOUR).min(end);
        w.advance(t, TZ, cfg);
    }
}

#[test]
fn progression_is_paced_not_handed_out_on_day_one() {
    for seed in [1, 7, 42] {
        let (mut w, cfg) = world(seed);
        run_days(&mut w, &cfg, 1);
        let found: Vec<&str> = w.discoveries.iter().map(|d| d.id.as_str()).collect();
        assert!(!found.contains(&"full-forest"), "seed {seed}: full forest on day one");
        assert!(!found.contains(&"first-building"));
        assert!(found.len() <= 4, "seed {seed}: too many discoveries on day one: {found:?}");
        let cat = w.catalog(&cfg);
        let unlocked = cat.iter().filter(|c| c.unlocked).count();
        assert!(unlocked < cat.len(), "seed {seed}: everything unlocked on day one");
        assert!(!cat.iter().find(|c| c.kind == "cabin").unwrap().unlocked);
    }
}

#[test]
fn branches_give_enough_wood_to_build_within_days() {
    let (mut w, cfg) = world(7);
    let start = w.resources.wood;
    run_days(&mut w, &cfg, 3);
    assert!(w.resources.wood >= start + 15.0, "wood {} after 3 days", w.resources.wood);
    // ...but not so fast that the cabin is affordable in the first days.
    assert!(w.resources.wood < 80.0);
}
