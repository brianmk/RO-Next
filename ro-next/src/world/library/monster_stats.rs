//! Server-side monster stats and drops.
//!
//! The client archives contain no mob database, so the numbers the monster
//! guide needs (HP, EXP, attack/defence, race/size/element, drops) are exported
//! from the rAthena `mob_db.yml` + SQL item table into `data\monster_stats.ron`
//! and shipped with the client archive. The file is keyed by mob id, which is
//! the same id the navigation table uses as the job id.
//!
//! If the file is missing (older installs), the database is empty and the
//! window shows the client-side navigation data only.

use hashbrown::HashMap;
use ragnarok_packets::JobId;
use ro_next_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

/// One drop of a monster.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct MonsterDrop {
    pub item_id: u32,
    pub name: String,
    /// Drop rate in 1/10000 (rAthena `Rate`).
    pub rate: u32,
}

/// Stats of one monster from the server database.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct MonsterStats {
    /// Aegis name from the server database (`PORING`), used to match the
    /// client navigation entries whose job id differs from the mob id.
    #[serde(default)]
    pub aegis: String,
    pub level: u16,
    pub hp: u32,
    pub base_exp: u32,
    pub job_exp: u32,
    pub attack_min: u16,
    pub attack_max: u16,
    pub defense: u16,
    pub magic_defense: u16,
    pub attack_range: u16,
    pub size: String,
    pub race: String,
    pub element: String,
    pub element_level: u8,
    pub drops: Vec<MonsterDrop>,
}

impl MonsterStats {
    /// Element with its level, e.g. `Water 1`.
    pub fn element_label(&self) -> String {
        format!("{} {}", self.element, self.element_level)
    }

    /// `1 - 2` attack range.
    pub fn attack_label(&self) -> String {
        match self.attack_min == self.attack_max {
            true => self.attack_min.to_string(),
            false => format!("{} - {}", self.attack_min, self.attack_max),
        }
    }
}

/// All monster stats, keyed by mob id.
#[derive(Default, Deserialize)]
pub struct MonsterStatsDatabase {
    #[serde(default)]
    entries: HashMap<u32, MonsterStats>,
    #[serde(skip)]
    by_aegis: HashMap<String, u32>,
}

impl MonsterStatsDatabase {
    pub fn load(game_file_loader: &GameFileLoader) -> Self {
        let Ok(bytes) = game_file_loader.get("data\\monster_stats.ron") else {
            return Self::default();
        };

        let text = String::from_utf8_lossy(&bytes);

        match ron::from_str::<Self>(&text) {
            Ok(mut database) => {
                database.by_aegis = database
                    .entries
                    .iter()
                    .map(|(id, stats)| (stats.aegis.to_lowercase(), *id))
                    .collect();
                database
            }
            Err(error) => {
                #[cfg(feature = "debug")]
                ro_next_debug::log(&format!("monster stats: failed to parse data\\monster_stats.ron: {error}"));
                Self::default()
            }
        }
    }

    pub fn get(&self, job_id: JobId) -> Option<&MonsterStats> {
        self.entries.get(&(job_id.0 as u32))
    }

    /// Stats for a client navigation entry: by mob id first, then by Aegis name
    /// (the navigation job id is the sprite id, which is not always the mob id).
    pub fn get_for(&self, job_id: JobId, aegis_name: &str) -> Option<&MonsterStats> {
        self.get(job_id)
            .or_else(|| self.by_aegis.get(&aegis_name.to_lowercase()).and_then(|id| self.entries.get(id)))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::MonsterStatsDatabase;

    #[test]
    fn parses_a_minimal_entry() {
        let database: MonsterStatsDatabase = ron::from_str(
            r#"(
                entries: {
                    1002: (
                        level: 1, hp: 55, base_exp: 150, job_exp: 40,
                        attack_min: 1, attack_max: 1, defense: 2, magic_defense: 5,
                        attack_range: 1, size: "Medium", race: "Plant",
                        element: "Water", element_level: 1,
                        drops: [(item_id: 909, name: "Jellopy", rate: 7000)],
                    ),
                },
            )"#,
        )
        .expect("minimal monster stats must parse");

        let stats = database.get(ragnarok_packets::JobId(1002)).expect("entry");
        assert_eq!(stats.hp, 55);
        assert_eq!(stats.element_label(), "Water 1");
        assert_eq!(stats.drops[0].name, "Jellopy");
    }
}
