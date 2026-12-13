//! Headgear catalogue behind the Wardrobe window.
//!
//! The wardrobe is a sprite browser: every headgear view id the client knows,
//! with a readable label and the male/female sprite paths that the renderer
//! would use. Unlike the source client it does not need a hand-written
//! `wardrobe.json`; the data comes from `accname.lub` (view id -> resource
//! name), `accessoryid.lub` (view id -> `ACCESSORY_*` constant) and the
//! headgear path template in `jobs.ron`.
//!
//! Obtainability, loyalty stock and the costume batch are server data in the
//! source client and are deliberately not invented here; the window labels
//! that instead of guessing.

use super::Library;

/// One headgear of the wardrobe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WardrobeEntry {
    /// Headgear view id stored in the equipment packets.
    pub view_id: u16,
    /// Readable label: prettified `ACCESSORY_*` symbol, or the resource name
    /// when the client has no symbolic name.
    pub label: String,
    /// The raw `ACCESSORY_*` constant, if the client defines one.
    pub symbol: Option<String>,
    /// `accname.lub` resource name, including the leading underscore.
    pub resource: String,
    /// Sprite path (relative to `data\sprite\`, without extension) for male
    /// characters. `None` when the headgear has no male sprite.
    pub male_sprite: Option<String>,
    /// Sprite path for female characters.
    pub female_sprite: Option<String>,
}

impl WardrobeEntry {
    /// Whether the client can draw the headgear for at least one sex.
    pub fn has_sprite(&self) -> bool {
        self.male_sprite.is_some() || self.female_sprite.is_some()
    }

    /// One-line detail for the inspector.
    pub fn detail_text(&self) -> String {
        let mut text = format!("#{}  {}\n", self.view_id, self.label);

        if let Some(symbol) = &self.symbol {
            text.push_str(&format!("Symbol: {symbol}\n"));
        }

        text.push_str(&format!("Resource: {}\n", self.resource));

        match (&self.male_sprite, &self.female_sprite) {
            (Some(male), Some(female)) => {
                text.push_str(&format!("Male sprite: data\\sprite\\{male}.spr\n"));
                text.push_str(&format!("Female sprite: data\\sprite\\{female}.spr"));
            }
            (Some(male), None) => text.push_str(&format!("Male sprite: data\\sprite\\{male}.spr\nNo female sprite.")),
            (None, Some(female)) => text.push_str(&format!("No male sprite.\nFemale sprite: data\\sprite\\{female}.spr")),
            (None, None) => text.push_str("This view id has no sprite for either sex in the client data."),
        }

        text
    }

    /// Whether the entry matches a search query over its label, symbol,
    /// resource name and view id.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();

        if query.is_empty() {
            return true;
        }

        self.label.to_lowercase().contains(&query)
            || self.resource.to_lowercase().contains(&query)
            || self.symbol.as_deref().is_some_and(|symbol| symbol.to_lowercase().contains(&query))
            || self.view_id.to_string() == query
    }
}

/// Turn an `ACCESSORY_*` constant into a readable label.
///
/// `ACCESSORY_GOGGLES` -> `Goggles`, `ACCESSORY_3DGLASSES` -> `3dglasses`,
/// `ACCESSORY_CATTYHAIRBAND` -> `Cattyhairband`. The source client uses proper
/// display names from the item database; the client data only has constants, so
/// this is the closest the client can derive on its own.
pub fn pretty_symbol(symbol: &str) -> String {
    let stripped = symbol.strip_prefix("ACCESSORY_").unwrap_or(symbol);

    stripped
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let lower = part.to_ascii_lowercase();
            let mut chars = lower.chars();

            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Label of an entry: the prettified symbol when the client defines one,
/// otherwise the resource name without its leading underscore.
pub fn label_for(symbol: Option<&str>, resource: &str) -> String {
    match symbol {
        Some(symbol) if !symbol.is_empty() => pretty_symbol(symbol),
        _ => resource.trim_start_matches('_').replace('_', " "),
    }
}

impl Library {
    /// Build the headgear catalogue, sorted by label.
    pub fn wardrobe_entries(&self) -> Vec<WardrobeEntry> {
        let mut entries: Vec<WardrobeEntry> = self
            .accessory_view_ids()
            .filter_map(|view_id| {
                let resource = self.accessory_resource(view_id)?;
                let symbol = self.accessory_symbol(view_id).map(ToOwned::to_owned);

                Some(WardrobeEntry {
                    view_id,
                    label: label_for(symbol.as_deref(), resource),
                    symbol,
                    resource: resource.to_owned(),
                    male_sprite: self.accessory_sprite_path(view_id, ragnarok_packets::Sex::Male),
                    female_sprite: self.accessory_sprite_path(view_id, ragnarok_packets::Sex::Female),
                })
            })
            .collect();

        entries.sort_by(|left, right| {
            left.label
                .to_lowercase()
                .cmp(&right.label.to_lowercase())
                .then_with(|| left.view_id.cmp(&right.view_id))
        });

        entries
    }
}

/// Filter a catalogue by a search query, preserving the catalogue order.
pub fn filter<'a>(entries: &'a [WardrobeEntry], query: &str) -> Vec<&'a WardrobeEntry> {
    entries.iter().filter(|entry| entry.matches(query)).collect()
}

#[cfg(test)]
mod tests {
    use super::{WardrobeEntry, filter, label_for, pretty_symbol};

    fn entry(view_id: u16, label: &str, resource: &str) -> WardrobeEntry {
        WardrobeEntry {
            view_id,
            label: label.to_owned(),
            symbol: None,
            resource: resource.to_owned(),
            male_sprite: Some(format!("악세사리\\남\\남_{resource}")),
            female_sprite: None,
        }
    }

    #[test]
    fn symbols_become_readable_labels() {
        assert_eq!(pretty_symbol("ACCESSORY_GOGGLES"), "Goggles");
        assert_eq!(pretty_symbol("ACCESSORY_CATTYHAIRBAND"), "Cattyhairband");
        assert_eq!(pretty_symbol("ACCESSORY_3DGLASSES"), "3dglasses");
        assert_eq!(pretty_symbol("GOGGLES"), "Goggles");
        assert_eq!(pretty_symbol("ACCESSORY_"), "");
    }

    #[test]
    fn label_falls_back_to_the_resource_name() {
        assert_eq!(label_for(Some("ACCESSORY_GOGGLES"), "_고글"), "Goggles");
        assert_eq!(label_for(None, "_고글"), "고글");
        assert_eq!(label_for(None, "_cat_ears"), "cat ears");
    }

    #[test]
    fn entries_without_a_sprite_are_marked() {
        let mut empty = entry(1, "Goggles", "_고글");
        empty.male_sprite = None;
        empty.female_sprite = None;

        assert!(!empty.has_sprite());
        assert!(empty.detail_text().contains("no sprite"));

        let full = entry(2, "Hat", "_모자");
        assert!(full.has_sprite());
        assert!(full.detail_text().contains("data\\sprite\\악세사리\\남\\남__모자.spr"));
    }

    #[test]
    fn search_matches_label_resource_symbol_and_view_id() {
        let goggles = entry(1, "Goggles", "_고글");
        let mut hat = entry(207, "Hat", "_모자");
        hat.symbol = Some("ACCESSORY_HAT".to_owned());

        assert!(goggles.matches("gog"));
        assert!(goggles.matches("_고글"));
        assert!(hat.matches("accessory_hat"));
        assert!(hat.matches("207"));
        assert!(!hat.matches("goggles"));
        assert!(goggles.matches("  "));
    }

    #[test]
    fn filter_preserves_order() {
        let entries = vec![entry(1, "Alpha", "_a"), entry(2, "Beta", "_b"), entry(3, "Alpine", "_c")];
        let filtered = filter(&entries, "al");

        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].view_id, 1);
        assert_eq!(filtered[1].view_id, 3);
        assert_eq!(filter(&entries, "").len(), 3);
    }
}
