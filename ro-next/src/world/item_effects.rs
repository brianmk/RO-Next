//! Data-driven "use item" visual effects.
//!
//! The official client resolves the effect of a consumed item through its
//! `ItemEffect` table (item id -> effect id) and then through the effect table
//! (effect id -> render layers). roBrowser keeps the same two tables in
//! `DB/Items/ItemEffect.js` and `DB/Effects/EffectTable.js`; the facts are
//! stored here as data so a server can override them without rebuilding:
//!
//! * `data\client\item_effects.ron` - 453 consumables -> official effect id,
//! * `data\client\item_effect_visuals.ron` - the 33 effect ids those items use,
//!   with the `.str`/`.spr` file and optional sound of each layer.
//!
//! The tables are embedded as a fallback (same file) and overridden by the
//! archive copy, like the robe/shield data.

use std::collections::HashMap;
use std::sync::OnceLock;

use ragnarok_packets::ItemId;
use ro_next_loaders::FileLoader;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::loaders::GameFileLoader;

const ITEMS_PATH: &str = "data\\client\\item_effects.ron";
const ITEMS_FALLBACK: &str = include_str!("../../archive/data/client/item_effects.ron");
const VISUALS_PATH: &str = "data\\client\\item_effect_visuals.ron";
const VISUALS_FALLBACK: &str = include_str!("../../archive/data/client/item_effect_visuals.ron");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ItemEffectKind {
    /// A `.str` world effect (`data\texture\effect\<file>.str`).
    Str,
    /// A sprite effect (`data\sprite\이팩트\<file>.spr/.act`).
    Spr,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ItemEffectLayer {
    pub kind: ItemEffectKind,
    pub file: String,
    /// Sound file below `data\wav\` (without the extension).
    pub wav: Option<String>,
    /// Whether the layer follows the using entity instead of the ground.
    pub attached_entity: bool,
}

#[derive(Deserialize)]
struct ItemsFile {
    items: Vec<ItemRow>,
}

#[derive(Deserialize)]
struct ItemRow {
    item_id: u32,
    effect_id: u16,
}

#[derive(Deserialize)]
struct VisualsFile {
    effects: Vec<VisualRow>,
}

#[derive(Deserialize)]
struct VisualRow {
    effect_id: u16,
    layers: Vec<ItemEffectLayer>,
}

struct ItemEffectTable {
    items: HashMap<u32, u16>,
    visuals: HashMap<u16, Vec<ItemEffectLayer>>,
}

static TABLE: OnceLock<ItemEffectTable> = OnceLock::new();

/// Reads one table from the archive and falls back to the compiled copy.
///
/// Every failure is logged so a silent fallback can no longer hide a broken
/// patch. Missing archive overrides are expected (the compiled tables are the
/// shipped default); a present but unreadable/invalid override, and an invalid
/// compiled fallback, are errors.
fn read_data<T: DeserializeOwned>(loader: &GameFileLoader, path: &str, fallback: &str) -> Option<T> {
    match loader.get(path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => match ron::from_str::<T>(&text) {
                Ok(data) => {
                    crate::logging::log_debug!("item effects: loaded {path} from the archive");
                    return Some(data);
                }
                Err(error) => {
                    crate::logging::log_error!(
                        "item effects: failed to parse archive {path} ({error}); falling back to the compiled table"
                    );
                }
            },
            Err(error) => {
                crate::logging::log_error!("item effects: archive {path} is not valid UTF-8 ({error}); falling back to the compiled table");
            }
        },
        Err(error) => {
            crate::logging::log_warn!(
                "item effects: {path} is not present in the archives ({error:?}); falling back to the compiled table"
            );
        }
    }

    match ron::from_str::<T>(fallback) {
        Ok(data) => {
            // WARN, not INFO: the default client verbosity only prints warnings,
            // and a fallback that is never reported is exactly how a stale or
            // broken patch goes unnoticed.
            crate::logging::log_warn!("item effects: using the compiled fallback for {path}");
            Some(data)
        }
        Err(error) => {
            crate::logging::log_error!("item effects: the compiled fallback for {path} is invalid ({error}); item effects are disabled");
            None
        }
    }
}

/// Loads both item-effect tables once, at client start.
pub fn load(loader: &GameFileLoader) {
    let table = ItemEffectTable::load(loader);
    report_coverage(&table);
    let _ = TABLE.set(table);
}

/// Reports table combinations that would silently fall back at runtime.
fn report_coverage(table: &ItemEffectTable) {
    if table.items.is_empty() {
        crate::logging::log_error!("item effects: the item table is empty; no consumable can play its official effect");
    }

    if table.visuals.is_empty() {
        crate::logging::log_error!("item effects: the visual table is empty; every item effect will be skipped");
    }

    let missing_visuals = table
        .items
        .values()
        .filter(|effect_id| !table.visuals.contains_key(effect_id))
        .count();
    if missing_visuals > 0 {
        crate::logging::log_warn!(
            "item effects: {missing_visuals} item row(s) reference an effect id without visual layers; those items fall back to the \
             classic EF_EXIT rule"
        );
    }
}

impl ItemEffectTable {
    fn load(loader: &GameFileLoader) -> Self {
        let items = read_data::<ItemsFile>(loader, ITEMS_PATH, ITEMS_FALLBACK)
            .map(|file| file.items.into_iter().map(|row| (row.item_id, row.effect_id)).collect())
            .unwrap_or_default();

        let visuals = read_data::<VisualsFile>(loader, VISUALS_PATH, VISUALS_FALLBACK)
            .map(|file| file.effects.into_iter().map(|row| (row.effect_id, row.layers)).collect())
            .unwrap_or_default();

        Self { items, visuals }
    }

    fn effect_id(&self, item_id: ItemId) -> Option<u16> {
        self.items.get(&item_id.0).copied()
    }

    fn layers(&self, effect_id: u16) -> Option<&[ItemEffectLayer]> {
        self.visuals.get(&effect_id).map(Vec::as_slice)
    }
}

/// Render layers of the effect id used by `item_id`, if any.
pub fn layers_for_item(item_id: ItemId) -> Option<&'static [ItemEffectLayer]> {
    let Some(table) = TABLE.get() else {
        crate::logging::warn_once(
            module_path!(),
            "item-effects-table-not-loaded",
            format_args!(
                "item effects: table was not loaded; item {} cannot play its official effect",
                item_id.0
            ),
        );
        return None;
    };
    let effect_id = table.effect_id(item_id)?;
    table.layers(effect_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tables_parse_and_cover_potions() {
        let items = ron::from_str::<ItemsFile>(ITEMS_FALLBACK).expect("item table must parse");
        let visuals = ron::from_str::<VisualsFile>(VISUALS_FALLBACK).expect("visual table must parse");

        assert_eq!(items.items.len(), 453);
        assert_eq!(visuals.effects.len(), 33);
        assert!(items.items.iter().any(|row| row.item_id == 501 && row.effect_id == 204));
        assert!(
            visuals
                .effects
                .iter()
                .any(|row| row.effect_id == 204 && row.layers.iter().any(|layer| layer.file == "빨간포션"))
        );
    }

    /// A client without archive overrides (the shipped layout) must load the
    /// compiled tables and report the fallback instead of ending up empty.
    #[test]
    fn missing_archive_tables_use_the_compiled_fallback() {
        let loader = GameFileLoader::default();

        let items = read_data::<ItemsFile>(&loader, ITEMS_PATH, ITEMS_FALLBACK).expect("compiled item table must load");
        let visuals = read_data::<VisualsFile>(&loader, VISUALS_PATH, VISUALS_FALLBACK).expect("compiled visual table must load");

        assert_eq!(items.items.len(), 453);
        assert_eq!(visuals.effects.len(), 33);
    }
}
