//! Map file name -> display name, from the official `data\mapnametable.txt`.
//!
//! The table is the same one robrowser uses for its map labels. It is stored
//! in CP949 in the base `data.grf` and in English in `CondaRO.grf`; the loader
//! combines every archive copy so the server's translation wins for the maps
//! it covers while the base table still provides the rest.

use encoding_rs::EUC_KR;
use hashbrown::HashMap;

use crate::loaders::GameFileLoader;

pub struct MapNames {
    names: HashMap<String, String>,
}

impl MapNames {
    pub fn load(game_file_loader: &GameFileLoader) -> Self {
        let mut names = HashMap::new();

        // `get_all` is highest priority first. Process the lowest priority
        // table first so the English server table (CondaRO.grf) overrides the
        // Korean base table for the maps it contains.
        for bytes in game_file_loader.get_all("data\\mapnametable.txt").iter().rev() {
            let (text, _) = EUC_KR.decode_without_bom_handling(bytes);
            Self::parse_into(&text, &mut names);
        }

        Self { names }
    }

    fn parse_into(text: &str, names: &mut HashMap<String, String>) {
        for line in text.lines() {
            let line = line.trim();

            if line.is_empty() || line.starts_with("//") || line.starts_with(';') {
                continue;
            }

            let mut fields = line.split('#');
            let Some(file_name) = fields.next() else {
                continue;
            };
            let Some(display_name) = fields.next() else {
                continue;
            };

            let display_name = display_name.trim();
            if display_name.is_empty() {
                continue;
            }

            let stem = file_name.trim().to_ascii_lowercase();
            let stem = stem.trim_end_matches(".rsw").trim_end_matches(".gat");

            if !stem.is_empty() {
                names.insert(stem.to_owned(), display_name.to_owned());
            }
        }
    }

    /// Display name for a server/resource map name, if the table has one.
    pub fn display_name(&self, map: &str) -> Option<&str> {
        let stem = map.trim().to_ascii_lowercase();
        let stem = stem.trim_end_matches(".rsw").trim_end_matches(".gat");

        self.names.get(stem).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use hashbrown::HashMap;

    use super::MapNames;

    #[test]
    fn parses_the_official_mapnametable_format() {
        let mut names = HashMap::new();
        MapNames::parse_into(
            "prontera.rsw#Prontera#\nnew_zone02.rsw#Training Ground#\n// commented.rsw#Nope#\nmalformed\n",
            &mut names,
        );

        assert_eq!(names.get("prontera").map(String::as_str), Some("Prontera"));
        assert_eq!(names.get("new_zone02").map(String::as_str), Some("Training Ground"));
        assert!(!names.contains_key("commented"));
    }

    #[test]
    #[ignore = "requires the CondaRO game archives in the client directory"]
    fn loads_display_names_from_the_archives() {
        let loader = crate::loaders::GameFileLoader::default();
        loader.load_archives_from_settings();
        let names = MapNames::load(&loader);

        assert_eq!(names.display_name("prontera"), Some("Prontera, Capital of Rune Midgard"));
        assert_eq!(names.display_name("new_zone02"), Some("Training Ground"));
        assert_eq!(names.display_name("new_1-2"), Some("Training Ground"));
    }

    #[test]
    fn strips_rsw_and_gat_suffixes_and_ignores_case() {
        let mut names = HashMap::new();
        MapNames::parse_into("Pay_Fild01.gat#Payon Field#\n", &mut names);

        let table = MapNames { names };
        assert_eq!(table.display_name("pay_fild01"), Some("Payon Field"));
        assert_eq!(table.display_name("PAY_FILD01.GAT"), Some("Payon Field"));
    }
}
