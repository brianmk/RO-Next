//! UI state of the Wardrobe window: search text and the selected headgear.
//!
//! The catalogue itself is immutable and built from the client archives (see
//! [`crate::world::wardrobe`]); only the user-editable part lives here, so the
//! search box can write it through the regular input system.

use ro_next_interface::element::StateElement;
use rust_state::RustState;

/// Search text and selected headgear view id.
#[derive(Default, RustState, StateElement)]
pub struct Wardrobe {
    /// Search text; matches labels, resource names, symbols and view ids.
    pub query: String,
    /// Selected headgear view id, if any.
    pub selected: Option<u16>,
}

impl Wardrobe {
    pub fn select(&mut self, view_id: u16) {
        self.selected = Some(view_id);
    }
}

#[cfg(test)]
mod tests {
    use super::Wardrobe;

    #[test]
    fn select_stores_the_view_id() {
        let mut wardrobe = Wardrobe::default();
        assert_eq!(wardrobe.selected, None);

        wardrobe.select(1234);
        assert_eq!(wardrobe.selected, Some(1234));

        wardrobe.select(1);
        assert_eq!(wardrobe.selected, Some(1));
    }
}
