//! Development bridge: runs the real simulation and answers the same commands
//! the desktop app exposes, over HTTP on 127.0.0.1, so the interface can be
//! developed and tested in a normal browser (the page is opened with
//! `?sim=http://127.0.0.1:8787`). It is not part of the app.
//!
//! Usage: sim_devserver [port] [seed] [days-of-history] [speed]
//!   speed: simulated minutes per real second (default 1/60 = real time)
//!
//! POST /invoke/<command> with a JSON body of arguments → JSON result.
//! Extra command for tests: `dev_grant` adds resources.

use sim_core::buildings::PlacementCheck;
use sim_core::config::Config;
use sim_core::world::World;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Instant;

const DAY_MS: i64 = 86_400_000;
const T0: i64 = 1_767_258_000_000; // 2026-01-01 09:00 UTC

struct Dev {
    world: World,
    cfg: sim_core::config::Config,
    started: Instant,
    base_ms: i64,
    speed: f64,
}

impl Dev {
    fn now(&self) -> i64 {
        let real = self.started.elapsed().as_secs_f64();
        self.base_ms + (real * self.speed * 60_000.0) as i64
    }

    fn advance(&mut self) {
        let now = self.now();
        self.world.advance(now, 0, &self.cfg);
    }

    fn invoke(&mut self, cmd: &str, args: &Value) -> Result<Value, String> {
        self.advance();
        let now = self.now();
        let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string).ok_or(format!("missing {k}"));
        let i = |k: &str| args.get(k).and_then(Value::as_i64).map(|v| v as i32).ok_or(format!("missing {k}"));
        let check = |r: Result<(), sim_core::buildings::PlaceError>| serde_json::to_value(PlacementCheck::from(r)).unwrap();
        Ok(match cmd {
            "get_world" => serde_json::to_value(self.world.snapshot()).unwrap(),
            "get_catalog" => serde_json::to_value(self.world.catalog(&self.cfg)).unwrap(),
            "check_placement" => {
                let moving = args.get("moving").and_then(Value::as_u64).map(|v| v as u32);
                check(self.world.check_placement(&self.cfg, &s("kind")?, i("col")?, i("row")?, moving))
            }
            "place_building" => check(self.world.place_building(&self.cfg, &s("kind")?, i("col")?, i("row")?, now).map(|_| ())),
            "move_building" => check(self.world.move_building(&self.cfg, i("id")? as u32, i("col")?, i("row")?, now)),
            "remove_building" => check(self.world.remove_building(&self.cfg, i("id")? as u32, now).map(|_| ())),
            "dev_grant" => {
                let r = &mut self.world.resources;
                let g = |k: &str| args.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                r.sunlight += g("sunlight");
                r.water += g("water");
                r.wood += g("wood");
                r.essence += g("essence");
                json!(true)
            }
            "dev_skip" => {
                // Jump the clock forward by `minutes`.
                let m = args.get("minutes").and_then(Value::as_i64).unwrap_or(60);
                self.base_ms += m * 60_000;
                self.advance();
                json!(true)
            }
            _ => return Err(format!("unknown command {cmd}")),
        })
    }
}

fn respond(mut s: TcpStream, status: &str, body: &str) {
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: content-type\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn handle(dev: &mut Dev, stream: TcpStream) {
    let mut r = BufReader::new(stream.try_clone().expect("clone"));
    let mut line = String::new();
    if r.read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h == "\r\n" || h.is_empty() {
            break;
        }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    if method == "OPTIONS" {
        return respond(stream, "204 No Content", "");
    }
    let mut body = vec![0u8; len];
    let _ = r.read_exact(&mut body);
    let Some(cmd) = path.strip_prefix("/invoke/") else {
        return respond(stream, "404 Not Found", "\"not found\"");
    };
    let args: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    match dev.invoke(cmd, &args) {
        Ok(v) => respond(stream, "200 OK", &v.to_string()),
        Err(e) => respond(stream, "400 Bad Request", &Value::String(e).to_string()),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let port: u16 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(8787);
    let seed: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(7);
    let days: i64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let speed: f64 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0 / 60.0);
    let cfg = Config::default_config();
    let mut world = World::generate(seed, 26, T0, 0, &cfg);
    // Grow some history in hourly hops (offline catch-up is capped at 24 h).
    let mut t = T0;
    while t < T0 + days * DAY_MS {
        t += 3_600_000;
        world.advance(t, 0, &cfg);
    }
    let base_ms = T0 + days * DAY_MS;
    let mut dev = Dev { world, cfg, started: Instant::now(), base_ms, speed };
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    eprintln!("sim_devserver on http://127.0.0.1:{port} (seed {seed}, {days} days of history)");
    for s in listener.incoming().flatten() {
        handle(&mut dev, s);
    }
}
