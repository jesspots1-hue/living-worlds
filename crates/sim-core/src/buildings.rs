//! Buildings (placement, move, remove, effects), unlocks and discoveries.
//!
//! Every change the player makes goes through `check_placement` first, so the
//! interface can show a red/green preview with the reason, and the same rules
//! apply when the change is confirmed.
use crate::config::{Config, Cost};
use crate::world::{AnimalKind, Event, PropKind, Resources, Tile, World};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Building {
    pub id: u32,
    pub kind: String,
    /// Top-left tile of the footprint (smallest col and row).
    pub col: i32,
    pub row: i32,
    pub built_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Discovery {
    pub id: String,
    pub title: String,
    pub text: String,
    pub wall_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "reason")]
pub enum PlaceError {
    UnknownBuilding,
    Locked { needs: String },
    OutOfBounds,
    Water,
    Occupied { by: String },
    CannotAfford { missing: String },
    NoSuchBuilding,
}

impl std::fmt::Display for PlaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlaceError::UnknownBuilding => write!(f, "Unknown building."),
            PlaceError::Locked { needs } => write!(f, "Not unlocked yet: {needs}."),
            PlaceError::OutOfBounds => write!(f, "That is outside the forest."),
            PlaceError::Water => write!(f, "You cannot build on water."),
            PlaceError::Occupied { by } => write!(f, "There is {by} in the way."),
            PlaceError::CannotAfford { missing } => write!(f, "Not enough {missing}."),
            PlaceError::NoSuchBuilding => write!(f, "That building no longer exists."),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub kind: String,
    pub name: String,
    pub description: String,
    pub footprint: [i32; 2],
    pub cost: Cost,
    pub unlocked: bool,
    /// What is still needed to unlock it (empty when unlocked).
    pub needs: String,
    pub affordable: bool,
    pub built: usize,
}

/// The discoveries, in the order they appear in the journal's list.
/// Trees needed for the "full forest" discovery (a new world starts with about 160).
pub const FULL_FOREST: usize = 200;

pub const DISCOVERIES: &[(&str, &str, &str)] = &[
    ("first-sprout", "A new beginning", "A seed from an old tree has taken root. The forest grows by itself."),
    ("fireflies", "Fireflies", "After dark, small lights drift between the trees."),
    ("rain", "Rain", "Rain fell in the night and filled the stream."),
    ("deer", "A shy visitor", "A deer stepped out of the trees to drink from the stream."),
    ("fox", "The fox at dusk", "A fox has started visiting when the light fades."),
    ("birds", "Birdsong", "Birds have settled in the canopy."),
    ("ancient-tree", "An ancient tree", "A tree you have watched grow is now truly old. Essence gathers around it."),
    ("first-building", "A mark of your own", "You built something in the forest."),
    ("full-forest", "A full forest", "Two hundred trees now grow here."),
];

fn short(cost: &Cost, res: &Resources) -> Option<&'static str> {
    if res.wood + 1e-9 < cost.wood {
        Some("wood")
    } else if res.essence + 1e-9 < cost.essence {
        Some("essence")
    } else if res.sunlight + 1e-9 < cost.sunlight {
        Some("sunlight")
    } else if res.water + 1e-9 < cost.water {
        Some("water")
    } else {
        None
    }
}

impl World {
    pub fn building_rule<'c>(&self, cfg: &'c Config, kind: &str) -> Option<&'c crate::config::BuildingRule> {
        cfg.buildings.get(kind)
    }

    fn footprint_of(&self, cfg: &Config, b: &Building) -> [i32; 2] {
        cfg.buildings.get(&b.kind).map(|r| r.footprint).unwrap_or([1, 1])
    }

    pub(crate) fn building_covering(&self, cfg: &Config, col: i32, row: i32, ignore: Option<u32>) -> Option<&Building> {
        self.buildings.iter().find(|b| {
            if Some(b.id) == ignore {
                return false;
            }
            let [w, h] = self.footprint_of(cfg, b);
            col >= b.col && col < b.col + w && row >= b.row && row < b.row + h
        })
    }

    /// What is still needed to unlock `kind` ("" when it is unlocked).
    pub fn unlock_needs(&self, cfg: &Config, kind: &str) -> String {
        if self.unlocked.iter().any(|k| k == kind) {
            return String::new();
        }
        let Some(rule) = cfg.buildings.get(kind) else { return "unknown".into() };
        let u = &rule.unlock;
        let mut needs = vec![];
        let trees = self.trees.len() as u32;
        if trees < u.trees {
            needs.push(format!("{} trees (now {trees})", u.trees));
        }
        let flowers = self.count_props(PropKind::Flowers) as u32;
        if flowers < u.flowers {
            needs.push(format!("{} flower patches (now {flowers})", u.flowers));
        }
        if (self.buildings.len() as u32) < u.buildings {
            needs.push(format!("{} buildings (now {})", u.buildings, self.buildings.len()));
        }
        if let Some(d) = &u.discovery {
            if !self.discoveries.iter().any(|x| &x.id == d) {
                let title = DISCOVERIES.iter().find(|x| x.0 == d).map(|x| x.1).unwrap_or(d);
                needs.push(format!("the discovery \"{title}\""));
            }
        }
        needs.join(", ")
    }

    /// Can `kind` be placed with its top-left tile at (col, row)? `moving` is a
    /// building being moved (its own tiles do not block, and it costs nothing).
    pub fn check_placement(&self, cfg: &Config, kind: &str, col: i32, row: i32, moving: Option<u32>) -> Result<(), PlaceError> {
        let rule = cfg.buildings.get(kind).ok_or(PlaceError::UnknownBuilding)?;
        if moving.is_none() {
            let needs = self.unlock_needs(cfg, kind);
            if !needs.is_empty() {
                return Err(PlaceError::Locked { needs });
            }
        }
        let [w, h] = rule.footprint;
        for r in row..row + h {
            for c in col..col + w {
                match self.tile(c, r) {
                    None => return Err(PlaceError::OutOfBounds),
                    Some(Tile::Water) => return Err(PlaceError::Water),
                    Some(Tile::Grass) => {}
                }
                if self.tree_at(c, r) {
                    return Err(PlaceError::Occupied { by: "a tree".into() });
                }
                if let Some(b) = self.building_covering(cfg, c, r, moving) {
                    let name = cfg.buildings.get(&b.kind).map(|x| x.name.to_lowercase()).unwrap_or_default();
                    return Err(PlaceError::Occupied { by: format!("a {name}") });
                }
                if let Some(p) = self.props.iter().find(|p| p.col == c && p.row == r && matches!(p.kind, PropKind::Rock | PropKind::Log)) {
                    return Err(PlaceError::Occupied { by: if p.kind == PropKind::Rock { "a rock".into() } else { "a fallen log".into() } });
                }
            }
        }
        if moving.is_none() {
            if let Some(missing) = short(&rule.cost, &self.resources) {
                return Err(PlaceError::CannotAfford { missing: missing.into() });
            }
        }
        Ok(())
    }

    /// Small plants on the footprint make way for the building.
    fn clear_footprint(&mut self, col: i32, row: i32, [w, h]: [i32; 2]) {
        self.props.retain(|p| !(p.col >= col && p.col < col + w && p.row >= row && p.row < row + h));
    }

    pub fn place_building(&mut self, cfg: &Config, kind: &str, col: i32, row: i32, now_ms: i64) -> Result<u32, PlaceError> {
        self.check_placement(cfg, kind, col, row, None)?;
        let rule = cfg.buildings[kind].clone();
        let c = rule.cost;
        self.resources.wood -= c.wood;
        self.resources.essence -= c.essence;
        self.resources.sunlight -= c.sunlight;
        self.resources.water -= c.water;
        self.clear_footprint(col, row, rule.footprint);
        let id = self.take_id_pub();
        self.buildings.push(Building { id, kind: kind.into(), col, row, built_ms: now_ms });
        self.log_pub(now_ms, "build", format!("You built a {}.", rule.name.to_lowercase()));
        self.check_progress(cfg, now_ms);
        Ok(id)
    }

    pub fn move_building(&mut self, cfg: &Config, id: u32, col: i32, row: i32, now_ms: i64) -> Result<(), PlaceError> {
        let kind = self.buildings.iter().find(|b| b.id == id).ok_or(PlaceError::NoSuchBuilding)?.kind.clone();
        self.check_placement(cfg, &kind, col, row, Some(id))?;
        let fp = cfg.buildings[&kind].footprint;
        self.clear_footprint(col, row, fp);
        if let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) {
            b.col = col;
            b.row = row;
        }
        let name = cfg.buildings[&kind].name.to_lowercase();
        self.log_pub(now_ms, "move", format!("You moved the {name}."));
        Ok(())
    }

    /// Remove a building; half of its cost comes back.
    pub fn remove_building(&mut self, cfg: &Config, id: u32, now_ms: i64) -> Result<Cost, PlaceError> {
        let i = self.buildings.iter().position(|b| b.id == id).ok_or(PlaceError::NoSuchBuilding)?;
        let b = self.buildings.remove(i);
        let rule = cfg.buildings.get(&b.kind).cloned();
        let refund = rule.as_ref().map(|r| Cost {
            sunlight: r.cost.sunlight / 2.0,
            water: r.cost.water / 2.0,
            wood: r.cost.wood / 2.0,
            essence: r.cost.essence / 2.0,
        }).unwrap_or_default();
        self.resources.wood += refund.wood;
        self.resources.essence += refund.essence;
        self.resources.sunlight += refund.sunlight;
        self.resources.water += refund.water;
        self.clamp_pub(cfg);
        let name = rule.map(|r| r.name.to_lowercase()).unwrap_or_default();
        self.log_pub(now_ms, "remove", format!("You took down the {name}. Half of its materials came back."));
        Ok(refund)
    }

    pub fn catalog(&self, cfg: &Config) -> Vec<CatalogEntry> {
        cfg.buildings
            .iter()
            .map(|(kind, r)| {
                let needs = self.unlock_needs(cfg, kind);
                CatalogEntry {
                    kind: kind.clone(),
                    name: r.name.clone(),
                    description: r.description.clone(),
                    footprint: r.footprint,
                    cost: r.cost,
                    unlocked: needs.is_empty(),
                    needs,
                    affordable: short(&r.cost, &self.resources).is_none(),
                    built: self.buildings.iter().filter(|b| &b.kind == kind).count(),
                }
            })
            .collect()
    }

    pub(crate) fn count_effect<F: Fn(&crate::config::Effect) -> f64>(&self, cfg: &Config, f: F) -> f64 {
        self.buildings.iter().filter_map(|b| cfg.buildings.get(&b.kind)).map(|r| f(&r.effect)).sum()
    }

    pub(crate) fn discover(&mut self, id: &str, now_ms: i64) {
        if self.discoveries.iter().any(|d| d.id == id) {
            return;
        }
        if let Some((_, title, text)) = DISCOVERIES.iter().find(|d| d.0 == id) {
            self.discoveries.push(Discovery { id: id.into(), title: (*title).into(), text: (*text).into(), wall_ms: now_ms });
            self.journal.push(Event { wall_ms: now_ms, kind: "discovery".into(), text: format!("Discovery: {title}. {text}") });
        }
    }

    /// Discoveries and unlocks. Cheap; runs hourly and after every player action.
    pub fn check_progress(&mut self, cfg: &Config, now_ms: i64) {
        let has_event = |w: &World, kind: &str| w.journal.iter().any(|e| e.kind == kind);
        if has_event(self, "sprout") {
            self.discover("first-sprout", now_ms);
        }
        if has_event(self, "rain") {
            self.discover("rain", now_ms);
        }
        if self.count_animals(AnimalKind::Deer) > 0 {
            self.discover("deer", now_ms);
        }
        if self.count_animals(AnimalKind::Fox) > 0 {
            self.discover("fox", now_ms);
        }
        if self.count_animals(AnimalKind::Bird) >= 3 {
            self.discover("birds", now_ms);
        }
        if self.ancient_grown > 0 {
            self.discover("ancient-tree", now_ms);
        }
        if !self.buildings.is_empty() {
            self.discover("first-building", now_ms);
        }
        if self.trees.len() >= FULL_FOREST {
            self.discover("full-forest", now_ms);
        }
        let mut newly = vec![];
        for (kind, rule) in &cfg.buildings {
            if !self.unlocked.contains(kind) && self.unlock_needs(cfg, kind).is_empty() {
                newly.push((kind.clone(), rule.name.clone()));
            }
        }
        for (kind, name) in newly {
            self.unlocked.push(kind);
            self.journal.push(Event { wall_ms: now_ms, kind: "unlock".into(), text: format!("You can now build a {}.", name.to_lowercase()) });
        }
        self.trim_journal_pub();
    }

    /// Daily building effects: beehives spread flowers, nurseries plant saplings.
    pub(crate) fn building_days(&mut self, cfg: &Config, now_ms: i64) {
        let list: Vec<Building> = self.buildings.clone();
        for b in list {
            let Some(rule) = cfg.buildings.get(&b.kind) else { continue };
            for _ in 0..rule.effect.flowers_per_day {
                if self.count_props(PropKind::Flowers) >= 40 {
                    break;
                }
                if let Some((c, r)) = self.free_tile_near(cfg, b.col, b.row, 2) {
                    let variant = self.rng.below(3) as u8;
                    let dx = self.rng.range(-8.0, 8.0) as f32;
                    let dy = self.rng.range(-4.0, 4.0) as f32;
                    self.props.push(crate::world::Prop { kind: PropKind::Flowers, variant, col: c, row: r, dx, dy });
                }
            }
            for _ in 0..rule.effect.saplings_per_day {
                if self.resources.water < 5.0 || self.resources.sunlight < 5.0 {
                    break;
                }
                if let Some((c, r)) = self.free_tile_near(cfg, b.col, b.row, 2) {
                    let species = crate::world::Species::ALL[self.rng.below(3) as usize];
                    self.plant(species, c, r, now_ms);
                    self.resources.water -= 5.0;
                    self.resources.sunlight -= 5.0;
                }
            }
        }
    }

    fn free_tile_near(&mut self, cfg: &Config, col: i32, row: i32, radius: i32) -> Option<(i32, i32)> {
        for _ in 0..16 {
            let c = col + self.rng.below((radius * 2 + 1) as u32) as i32 - radius;
            let r = row + self.rng.below((radius * 2 + 1) as u32) as i32 - radius;
            if self.tile(c, r) == Some(Tile::Grass)
                && !self.tree_at(c, r)
                && self.building_covering(cfg, c, r, None).is_none()
                && !self.props.iter().any(|p| p.col == c && p.row == r)
            {
                return Some((c, r));
            }
        }
        None
    }
}

/// Result of a placement check or a building action, for the interface.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementCheck {
    pub ok: bool,
    pub message: String,
    pub error: Option<PlaceError>,
}

impl From<Result<(), PlaceError>> for PlacementCheck {
    fn from(r: Result<(), PlaceError>) -> Self {
        match r {
            Ok(()) => PlacementCheck { ok: true, message: String::new(), error: None },
            Err(e) => PlacementCheck { ok: false, message: e.to_string(), error: Some(e) },
        }
    }
}
