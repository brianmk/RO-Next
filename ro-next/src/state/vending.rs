//! Player-created vending shop state (`MC_VENDING`).
//!
//! The server sends `ZC_OPENSTORE` after the cast; the client shows the shop
//! editor and the list of items in the cart. Entries are
//! inventory-index/amount/price tuples, exactly what the `CZ_REQ_OPENSTORE`
//! packet takes. Keeping the state in `ClientState` lets the windows survive
//! one frame like the other server-driven windows.

use ragnarok_packets::InventoryIndex;
use ro_next_interface::element::StateElement;
use rust_state::RustState;
use serde::{Deserialize, Serialize};

/// Highest price the official client accepts for one vending entry
/// (`UIMerchantShopMakeWnd::SendMsg`, price check against 99,990,000).
pub const MAXIMUM_VENDING_PRICE: u32 = 99_990_000;

/// One item put up for sale.
#[derive(Clone, Debug, Default, PartialEq, Eq, RustState, Serialize, Deserialize)]
pub struct VendingEntry {
    pub inventory_index: u16,
    pub amount: u16,
    /// Price as typed into the row's price field. Kept as text so the field can
    /// be edited in place; [`Self::price_value`] parses it for the packet.
    pub price: String,
    /// Display name, copied when the entry is added.
    pub name: String,
}

impl VendingEntry {
    /// Parsed price, or `0` when the field is empty or invalid.
    pub fn price_value(&self) -> u32 {
        self.price
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|price| *price <= MAXIMUM_VENDING_PRICE)
            .unwrap_or(0)
    }

    /// Whether the row has a price the server will accept.
    pub fn is_priced(&self) -> bool {
        self.price_value() > 0
    }
}

/// The open vending-shop editor.
#[derive(Clone, Default, PartialEq, RustState, StateElement, Serialize, Deserialize)]
pub struct Vending {
    #[hidden_element]
    active: bool,
    #[hidden_element]
    slots: u16,
    #[hidden_element]
    shop_name: String,
    #[hidden_element]
    entries: Vec<VendingEntry>,
    /// Validation message shown at the bottom of the editor.
    #[hidden_element]
    error: String,
}

impl Vending {
    pub fn open(&mut self, slots: u16) {
        self.active = true;
        self.slots = slots.clamp(1, 13);
        self.shop_name.clear();
        self.entries.clear();
        self.error.clear();
    }

    pub fn close(&mut self) {
        self.active = false;
        self.entries.clear();
        self.error.clear();
    }

    pub fn entries(&self) -> &[VendingEntry] {
        &self.entries
    }

    pub fn shop_name(&self) -> &str {
        &self.shop_name
    }

    pub fn error(&self) -> &str {
        &self.error
    }

    pub fn set_error(&mut self, error: String) {
        self.error = error;
    }

    pub fn clear_error(&mut self) {
        self.error.clear();
    }

    /// Add one cart item to the first free shop row. An item can only be put up
    /// once, like in the official client: dragging the same cart slot onto the
    /// shop again does nothing.
    pub fn add_entry(&mut self, entry: VendingEntry) {
        if self.entries.len() >= self.slots as usize {
            return;
        }

        if self
            .entries
            .iter()
            .any(|existing| existing.inventory_index == entry.inventory_index)
        {
            return;
        }

        self.entries.push(entry);
    }

    pub fn remove_entry(&mut self, inventory_index: u16) {
        self.entries.retain(|entry| entry.inventory_index != inventory_index);
    }

    /// Rows that the editor draws: the official window keeps at least four
    /// rows visible and grows with the number of items put up.
    pub fn row_count(&self) -> usize {
        self.entries.len().max(4)
    }

    /// Entries that can be sent to the server (a name and at least one priced
    /// row are required).
    pub fn open_request(&self) -> Option<(String, Vec<OpenShopRow>)> {
        let shop_name = self.shop_name.trim();
        if shop_name.is_empty() {
            return None;
        }

        let items: Vec<OpenShopRow> = self
            .entries
            .iter()
            .filter(|entry| entry.is_priced())
            .map(|entry| (entry.inventory_index, entry.amount, entry.price_value()))
            .collect();

        if items.is_empty() {
            return None;
        }

        Some((shop_name.to_owned(), items))
    }
}

/// One row of another player's vending shop shown in the browse window.
///
/// The server list (`ZC_PC_PURCHASE_ITEMLIST_FROMMC`, 0x0800) carries the
/// seller's cart slot; the client has to echo it back in
/// `CZ_PC_PURCHASE_ITEMLIST_FROMMC` (0x0134) to buy that row.
#[derive(Clone, Debug)]
pub struct VendingShopItem {
    pub item_id: u32,
    pub price: u32,
    pub stock: u16,
    pub cart_index: InventoryIndex,
    /// Client-side item data (icon, stats, description, tooltip) loaded from
    /// `iteminfo` when the shop list arrives. The packet only carries item ids.
    pub metadata: crate::world::ResourceMetadata,
}

/// One row of an open-shop request: cart slot, amount and unit price.
///
/// `CZ_REQ_OPENSTORE2` echoes the cart slots of the entries the player priced,
/// which is why the slot leads the row instead of the item id.
type OpenShopRow = (u16, u16, u32);

impl VendingShopItem {
    pub fn new(
        item_id: u32,
        price: u32,
        stock: u16,
        cart_index: InventoryIndex,
        metadata: crate::world::ResourceMetadata,
    ) -> Self {
        Self {
            item_id,
            price,
            stock,
            cart_index,
            metadata,
        }
    }
    /// Build the inventory-item shape of this row so the normal item tooltip
    /// and preview code can be reused (the shop packet only carries the id).
    pub fn as_inventory_item(&self) -> ro_next_networking::InventoryItem<crate::world::ResourceMetadata> {
        ro_next_networking::InventoryItem {
            metadata: self.metadata.clone(),
            index: self.cart_index,
            item_id: ragnarok_packets::ItemId(self.item_id),
            item_type: 0,
            slot: [0; 4],
            hire_expiration_date: 0,
            details: ro_next_networking::InventoryItemDetails::Regular {
                amount: match self.stock {
                    u16::MAX => 1,
                    stock => stock,
                },
                equipped_position: ragnarok_packets::EquipPosition::empty(),
                flags: ragnarok_packets::RegularItemFlags::IDENTIFIED,
            },
        }
    }

}

/// The vending shop of another player that is currently open in the browse
/// window.
#[derive(Default, RustState, StateElement)]
pub struct VendingBrowse {
    #[hidden_element]
    active: bool,
    #[hidden_element]
    owner_account_id: u32,
    #[hidden_element]
    shop_id: u32,
    #[hidden_element]
    shop_name: String,
    /// Title of the shop whose list was requested. Used as a fallback when the
    /// shop owner entity is not known when the list arrives.
    #[hidden_element]
    pending_shop_name: String,
    #[hidden_element]
    items: Vec<VendingShopItem>,
}

impl VendingBrowse {
    pub fn open(&mut self, owner_account_id: u32, shop_id: u32, shop_name: String, items: Vec<VendingShopItem>) {
        self.active = true;
        self.owner_account_id = owner_account_id;
        self.shop_id = shop_id;
        self.shop_name = shop_name;
        self.pending_shop_name.clear();
        self.items = items;
    }

    pub fn close(&mut self) {
        self.active = false;
        self.owner_account_id = 0;
        self.shop_id = 0;
        self.shop_name.clear();
        self.pending_shop_name.clear();
        self.items.clear();
    }

    /// Remember the title of the shop the player clicked before the server
    /// answers with the item list.
    pub fn set_pending_shop_name(&mut self, shop_name: String) {
        self.pending_shop_name = shop_name;
    }

    pub fn pending_shop_name(&self) -> &str {
        &self.pending_shop_name
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn owner_account_id(&self) -> u32 {
        self.owner_account_id
    }

    pub fn items(&self) -> &[VendingShopItem] {
        &self.items
    }

    /// Refresh the icon of every shop row with the given item id after the
    /// asynchronous item sprite finished loading.
    pub fn update_item_sprite(&mut self, item_id: u32, texture: std::sync::Arc<crate::graphics::Texture>) {
        self.items.iter_mut().filter(|item| item.item_id == item_id).for_each(|item| {
            item.metadata.texture = Some(texture.clone());
        });
    }

    /// Reduce the locally shown stock after a purchase. The server does not
    /// send an updated shop list on success (only the buyer's inventory and
    /// zeny change), so the browse list has to update itself.
    pub fn reduce_stock(&mut self, cart_index: InventoryIndex, amount: u16) {
        let Some(item) = self.items.iter_mut().find(|item| item.cart_index == cart_index) else {
            return;
        };

        item.stock = item.stock.saturating_sub(amount);
        self.items.retain(|item| item.stock > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::{MAXIMUM_VENDING_PRICE, Vending, VendingBrowse, VendingEntry, VendingShopItem};

    #[test]
    fn entries_are_capped_by_slots_and_duplicates_are_ignored() {
        let mut vending = Vending::default();
        vending.open(2);
        vending.add_entry(VendingEntry {
            inventory_index: 1,
            amount: 1,
            price: "100".into(),
            name: "Red Potion".into(),
        });
        vending.add_entry(VendingEntry {
            inventory_index: 1,
            amount: 2,
            price: "150".into(),
            name: "Red Potion".into(),
        });
        assert_eq!(vending.entries().len(), 1);
        assert_eq!(vending.entries()[0].amount, 1);
        assert_eq!(vending.entries()[0].price, "100");

        vending.add_entry(VendingEntry {
            inventory_index: 2,
            amount: 1,
            price: "1".into(),
            name: "Apple".into(),
        });
        vending.add_entry(VendingEntry {
            inventory_index: 3,
            amount: 1,
            price: "1".into(),
            name: "Knife".into(),
        });
        assert_eq!(vending.entries().len(), 2);

        vending.remove_entry(1);
        assert_eq!(vending.entries()[0].inventory_index, 2);
    }

    #[test]
    fn open_request_requires_a_name_and_a_priced_row() {
        let mut vending = Vending::default();
        vending.open(4);
        vending.add_entry(VendingEntry {
            inventory_index: 1,
            amount: 3,
            price: "0".into(),
            name: "Red Potion".into(),
        });

        assert!(vending.open_request().is_none());

        vending.add_entry(VendingEntry {
            inventory_index: 2,
            amount: 1,
            price: "1,500".into(),
            name: "Apple".into(),
        });
        // Comma separated input is not a valid packet price.
        assert!(vending.open_request().is_none());

        vending.entries[0].price = "100".into();
        vending.entries[1].price = "1500".into();
        assert!(vending.open_request().is_none());

        vending.shop_name = "Potions".into();
        let (name, items) = vending.open_request().expect("a named shop with prices can open");
        assert_eq!(name, "Potions");
        assert_eq!(items, vec![(1, 3, 100), (2, 1, 1500)]);
    }

    #[test]
    fn price_is_capped_at_the_official_limit() {
        let entry = VendingEntry {
            price: format!("{}", MAXIMUM_VENDING_PRICE + 1),
            ..VendingEntry::default()
        };
        assert_eq!(entry.price_value(), 0);

        let entry = VendingEntry {
            price: MAXIMUM_VENDING_PRICE.to_string(),
            ..VendingEntry::default()
        };
        assert_eq!(entry.price_value(), MAXIMUM_VENDING_PRICE);
    }

    #[test]
    fn row_count_keeps_four_rows_visible() {
        let mut vending = Vending::default();
        vending.open(13);
        assert_eq!(vending.row_count(), 4);

        for index in 0..6 {
            vending.add_entry(VendingEntry {
                inventory_index: index,
                amount: 1,
                price: "1".into(),
                name: "Item".into(),
            });
        }
        assert_eq!(vending.row_count(), 6);
    }

    #[test]
    fn browse_purchase_reduces_stock_and_drops_sold_out_rows() {
        use ragnarok_packets::InventoryIndex;

        let mut browse = VendingBrowse::default();
        browse.open(42, 7, "Potion Shop".into(), vec![
            VendingShopItem::new(501, 50, 2, InventoryIndex(0), Default::default()),
            VendingShopItem::new(502, 10, 1, InventoryIndex(1), Default::default()),
        ]);

        assert!(browse.is_active());
        browse.reduce_stock(InventoryIndex(0), 1);
        assert_eq!(browse.items()[0].stock, 1);
        browse.reduce_stock(InventoryIndex(0), 1);
        assert_eq!(browse.items().len(), 1);
        assert_eq!(browse.items()[0].cart_index, InventoryIndex(1));

        browse.close();
        assert!(!browse.is_active());
        assert!(browse.items().is_empty());
    }
}
