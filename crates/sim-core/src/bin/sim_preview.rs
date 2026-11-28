//! `sim-preview [seed] [days] [hour]`: generate a world, simulate it for some
//! days (as if the app ran the whole time) and print the renderer snapshot as
//! JSON. Used for browser previews and screenshots of a grown world.
use sim_core::{Config, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let days: i64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    let hour: i64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(12);
    let cfg = Config::default_config();
    let day_ms = 24 * 3600 * 1000;
    let start = 1_790_000_000_000i64 / day_ms * day_ms; // a UTC midnight
    let mut w = World::generate(seed, 26, start, 0, &cfg);
    let mut t = start;
    let end = start + days * day_ms + hour * 3600 * 1000;
    while t < end {
        t = (t + 3600 * 1000).min(end);
        w.advance(t, 0, &cfg);
    }
    println!("{}", serde_json::to_string(&w.snapshot()).unwrap());
}
