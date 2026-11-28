//! Economy and species parameters, loaded from JSON (config/*.json) so they
//! can be tuned without code changes. The repository's files are compiled in
//! as defaults.
use serde::Deserialize;
use std::collections::BTreeMap;

pub const DEFAULT_ECONOMY: &str = include_str!("../../../config/economy.json");
pub const DEFAULT_SPECIES: &str = include_str!("../../../config/species.json");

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

#[derive(Debug, Clone)]
pub struct Config {
    pub economy: Economy,
    pub species: BTreeMap<String, Species>,
}

impl Config {
    pub fn from_json(economy: &str, species: &str) -> Result<Self, String> {
        let economy: Economy = serde_json::from_str(economy).map_err(|e| format!("economy.json: {e}"))?;
        let mut species_raw: BTreeMap<String, serde_json::Value> =
            serde_json::from_str(species).map_err(|e| format!("species.json: {e}"))?;
        species_raw.retain(|k, _| !k.starts_with('$'));
        let mut species = BTreeMap::new();
        for (k, v) in species_raw {
            let s: Species = serde_json::from_value(v).map_err(|e| format!("species.json {k}: {e}"))?;
            species.insert(k, s);
        }
        let c = Config { economy, species };
        c.validate()?;
        Ok(c)
    }

    pub fn default_config() -> Self {
        Self::from_json(DEFAULT_ECONOMY, DEFAULT_SPECIES).expect("bundled config is valid")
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
        assert_eq!(c.economy.offline_cap_hours, 24.0);
    }

    #[test]
    fn rejects_bad_values() {
        let bad = DEFAULT_SPECIES.replace("\"seedChancePerDay\": 0.05", "\"seedChancePerDay\": 3");
        assert!(Config::from_json(DEFAULT_ECONOMY, &bad).is_err());
        assert!(Config::from_json("{}", DEFAULT_SPECIES).is_err());
    }
}
