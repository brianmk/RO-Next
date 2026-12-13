//! Symbolic names of headgear view ids.
//!
//! `accessoryid.lub` defines the `ACCESSORY_IDs` table, mapping the constant
//! name of every headgear (e.g. `ACCESSORY_GOGGLES`) to its view id. The
//! resource name used for the sprite is a separate table
//! ([`AccessoryName`](super::AccessoryName), `accname.lub`, Korean strings).
//!
//! The wardrobe uses the symbolic name as a readable label where the resource
//! name would be Korean, and keeps the resource name for the sprite path.

use std::borrow::Cow;
use std::fmt::{Display, Formatter};

use hashbrown::HashMap;
use mlua::Lua;

use super::{HashMapExt, Library, LuaExt, Table};
use crate::loaders::GameFileLoader;

/// The `ACCESSORY_IDs` constant of one headgear view id.
pub struct AccessorySymbol(Cow<'static, str>);

impl AccessorySymbol {
    /// The constant name as defined in `accessoryid.lub`, e.g.
    /// `ACCESSORY_GOGGLES`.
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Display for AccessorySymbol {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Table for AccessorySymbol {
    type Key<'a> = u16;
    type Storage = HashMap<u16, Self>;

    fn load(game_file_loader: &GameFileLoader) -> mlua::Result<Self::Storage> {
        let state = Lua::load_from_game_files(game_file_loader, &[
            // Needed to get the `ACCESSORY_IDs` table.
            "data\\luafiles514\\lua files\\accessoryid.lub",
        ])?;

        let globals = state.globals();
        let mut result = HashMap::new();

        // A missing table simply means the wardrobe falls back to the resource
        // names, which is better than refusing to open the window.
        if let Ok(accessory_ids) = globals.get::<mlua::Table>("ACCESSORY_IDs") {
            for (name, view_id) in accessory_ids.pairs::<String, u16>().flatten() {
                if name.is_empty() {
                    continue;
                }

                result.insert(view_id, AccessorySymbol(Cow::Owned(name)));
            }
        }

        Ok(result.compact())
    }

    fn try_get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> Option<&'a Self> {
        library.accessory_symbol_table.get(&key)
    }

    fn get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> &'a Self {
        static DEFAULT: AccessorySymbol = AccessorySymbol(Cow::Borrowed(""));

        Self::try_get(library, key).unwrap_or(&DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    use super::AccessorySymbol;

    #[test]
    fn symbol_exposes_the_constant_name() {
        let symbol = AccessorySymbol(std::borrow::Cow::Borrowed("ACCESSORY_GOGGLES"));
        assert_eq!(symbol.name(), "ACCESSORY_GOGGLES");
        assert_eq!(symbol.to_string(), "ACCESSORY_GOGGLES");
    }
}
