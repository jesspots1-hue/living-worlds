//! Economy and species parameters, loaded from JSON (config/*.json) so they
//! can be tuned without code changes. The repository's files are compiled in
//! as defaults.
use serde::Deserialize;
use std::collections::BTreeMap;

pub const DEFAULT_ECONOMY: &str = include_str!("../../../config/economy.json");
pub const DEFAULT_SPECIES: &str = include_str!("../../../config/species.json");
pub const DEFAULT_BUILDINGS: &str = include_str!("../../../config/buildings.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceRule {
    pub cap: f64,
    pub start: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    pub sunlight: ResourceRule,
    pub water: ResourceRule,
    pub wood: ResourceRule,
    pub essence: ResourceRule,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimalRule {
    pub max: u32,
    /// Tiles per minute.
    pub speed: f64,
    #[serde(default)]
    pub needs_flowers: u32,
    #[serde(default)]
    pub needs_trees: u32,
    #[serde(default)]
    pub needs_rabbits: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Economy {
    pub offline_cap_hours: f64,
    pub small_clock_rollback_minutes: i64,
    pub resources: Resources,
    pub sunlight_per_canopy_hour: f64,
    pub water_per_water_tile_hour: f64,
    pub rain_chance_per_day: f64,
    pub rain_water: f64,
    pub growth_sunlight_per_hour: f64,
    pub growth_water_per_hour: f64,
    pub essence_per_ancient_tree_hour: f64,
    pub wood_per_fallen_tree: f64,
    /// Fallen branches gathered per day from every mature or ancient tree.
    #[serde(default)]
    pub wood_per_tree_day: f64,
    pub tree_density_cap: f64,
    pub animals: BTreeMap<String, AnimalRule>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Species {
    pub growth_hours: [f64; 3],
    pub seed_chance_per_day: f64,
    pub lifespan_days: f64,
    pub canopy: [f64; 4],
    pub sun_need: f64,
    pub water_need: f64,
}

/// Amounts of each resource (missing = 0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Cost {
    pub sunlight: f64,
    pub water: f64,
    pub wood: f64,
    pub essence: f64,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Unlock {
    pub trees: u32,
    pub flowers: u32,
    pub buildings: u32,
    pub discovery: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Effect {
    pub bird_capacity: u32,
    pub night_light: u32,
    pub water_per_hour: f64,
    pub essence_per_hour: f64,
    pub flowers_per_day: u32,
    pub saplings_per_day: u32,
    pub wood_capacity: f64,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingRule {
    pub name: String,
    pub description: String,
    pub footprint: [i32; 2],
    pub cost: Cost,
    #[serde(default)]
    pub unlock: Unlock,
    #[serde(default)]
    pub effect: Effect,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub economy: Economy,
    pub species: BTreeMap<String, Species>,
    pub buildings: BTreeMap<String, BuildingRule>,
}

fn without_comments(json: &str, file: &str) -> Result<BTreeMap<String, serde_json::Value>, String> {
    let mut map: BTreeMap<String, serde_json::Value> = serde_json::from_str(json).map_err(|e| format!("{file}: {e}"))?;
    map.retain(|k, _| !k.starts_with('$'));
    Ok(map)
}

impl Config {
    pub fn from_json(economy: &str, species: &str, buildings: &str) -> Result<Self, String> {
        let economy: Economy = serde_json::from_str(economy).map_err(|e| format!("economy.json: {e}"))?;
        let mut species_map = BTreeMap::new();
        for (k, v) in without_comments(species, "species.json")? {
            let s: Species = serde_json::from_value(v).map_err(|e| format!("species.json {k}: {e}"))?;
            species_map.insert(k, s);
        }
        let mut building_map = BTreeMap::new();
        for (k, v) in without_comments(buildings, "buildings.json")? {
            let b: BuildingRule = serde_json::from_value(v).map_err(|e| format!("buildings.json {k}: {e}"))?;
            building_map.insert(k, b);
        }
        let c = Config { economy, species: species_map, buildings: building_map };
        c.validate()?;
        Ok(c)
    }

    pub fn default_config() -> Self {
        Self::from_json(DEFAULT_ECONOMY, DEFAULT_SPECIES, DEFAULT_BUILDINGS).expect("bundled config is valid")
    }

    fn validate(&self) -> Result<(), String> {
        let e = &self.economy;
        if !(0.0..=24.0 * 30.0).contains(&e.offline_cap_hours) {
            return Err("offlineCapHours must be between 0 and 720".into());
        }
        for (name, s) in &self.species {
            if s.growth_hours.iter().any(|h| *h <= 0.0) {
                return Err(format!("{name}: growthHours must be positive"));
            }
            if !(0.0..=1.0).contains(&s.seed_chance_per_day) {
                return Err(format!("{name}: seedChancePerDay must be 0..1"));
            }
        }
        for species in ["oak", "pine", "birch"] {
            if !self.species.contains_key(species) {
                return Err(format!("species.json is missing {species}"));
            }
        }
        for (k, b) in &self.buildings {
            if b.footprint.iter().any(|f| !(1..=3).contains(f)) {
                return Err(format!("{k}: footprint must be 1..3 tiles per side"));
            }
            let c = b.cost;
            if [c.sunlight, c.water, c.wood, c.essence].iter().any(|v| *v < 0.0) {
                return Err(format!("{k}: costs cannot be negative"));
            }
        }
        if self.buildings.len() != 8 {
            return Err(format!("buildings.json should define 8 buildings, found {}", self.buildings.len()));
        }
        for animal in ["rabbit", "deer", "fox", "bird"] {
            if !e.animals.contains_key(animal) {
                return Err(format!("economy.json animals is missing {animal}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_config_loads() {
        let c = Config::default_config();
        assert_eq!(c.species.len(), 3);
        assert_eq!(c.buildings.len(), 8);
        assert_eq!(c.buildings["cabin"].footprint, [2, 2]);
        assert_eq!(c.economy.offline_cap_hours, 24.0);
    }

    #[test]
    fn rejects_bad_values() {
        let bad = DEFAULT_SPECIES.replace("\"seedChancePerDay\": 0.05", "\"seedChancePerDay\": 3");
        assert!(Config::from_json(DEFAULT_ECONOMY, &bad, DEFAULT_BUILDINGS).is_err());
        assert!(Config::from_json("{}", DEFAULT_SPECIES, DEFAULT_BUILDINGS).is_err());
        let bad = DEFAULT_BUILDINGS.replace("\"footprint\": [2, 2]", "\"footprint\": [9, 2]");
        assert!(Config::from_json(DEFAULT_ECONOMY, DEFAULT_SPECIES, &bad).is_err());
    }
}
