//! `InputEvent` handlers for the trade family.
//!
//! Each handler receives the whole event and destructures it; the
//! dispatcher in `user_events.rs` only routes.

use crate::*;

impl Client {
    /// `InputEvent::BrowseVendingShop`.
    pub(crate) fn handle_input_browse_vending_shop(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::BrowseVendingShop {
            owner_account_id,
            shop_name,
        } = event
        else {
            unreachable!("handle_input_browse_vending_shop called with a different event variant");
        };

        self.client_state
            .follow_mut(client_state().vending_browse())
            .set_pending_shop_name(shop_name);
        let _ = self.networking_system.request_vending_list(AccountId(owner_account_id));
    }

    /// `InputEvent::BuyVendingItem`.
    pub(crate) fn handle_input_buy_vending_item(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::BuyVendingItem { cart_index, amount, price } = event else {
            unreachable!("handle_input_buy_vending_item called with a different event variant");
        };

        let owner_account_id = self.client_state.follow(client_state().vending_browse()).owner_account_id();

        if let Some(zeny) = *self.client_state.follow(client_state().zeny())
            && zeny < u64::from(price)
        {
            self.push_chat_warning("You do not have enough zeny.".to_owned());
            return;
        }

        let _ = self
            .networking_system
            .purchase_from_vending(AccountId(owner_account_id), vec![(cart_index, amount)]);

        // rAthena resets its "which shop was opened" state after every
        // purchase request (`clif_parse_PurchaseReq`), so the next row
        // would fail with "store incorrect". Request the (updated) list
        // again to keep the window usable and its stock in sync. The
        // server does not send a success ack; the bought item arrives
        // through the regular inventory packets.
        self.client_state
            .follow_mut(client_state().vending_browse())
            .reduce_stock(cart_index, amount);
        let _ = self.networking_system.request_vending_list(AccountId(owner_account_id));
    }

    /// Close both windows of the vending editor and clear its state.
    pub(crate) fn close_vending_editor(&mut self) {
        self.interface.close_window_with_class(WindowClass::VendingCart);
        self.interface.close_window_with_class(WindowClass::Vending);
        self.client_state.follow_mut(client_state().vending()).close();
    }

    /// Cancel the shop creation and leave the server's vending state.
    pub(crate) fn cancel_vending_editor(&mut self) {
        let _ = self.networking_system.cancel_open_store();
        self.close_vending_editor();
    }

    /// `InputEvent::OpenVendingShopItemInfo`.
    pub(crate) fn handle_input_open_vending_shop_item_info(
        &mut self,
        event: InputEvent,
        _input_report: &InputReport,
        _client_tick: ClientTick,
    ) {
        let InputEvent::OpenVendingShopItemInfo { cart_index } = event else {
            unreachable!("handle_input_open_vending_shop_item_info called with a different event variant");
        };

        let Some(item) = self
            .client_state
            .follow(client_state().vending_browse())
            .items()
            .iter()
            .find(|item| item.cart_index == cart_index)
            .cloned()
        else {
            return;
        };

        // The shop list packet only carries item ids, so the row has no player
        // inventory entry. Build the same item shape the inventory uses and
        // open the normal item preview (artwork, description, stats) for it.
        let inventory_item = ro_next_networking::InventoryItem {
            metadata: item.metadata,
            index: item.cart_index,
            item_id: ragnarok_packets::ItemId(item.item_id),
            item_type: 0,
            slot: [0; 4],
            hire_expiration_date: 0,
            details: ro_next_networking::InventoryItemDetails::Regular {
                amount: match item.stock {
                    u16::MAX => 1,
                    stock => stock,
                },
                equipped_position: ragnarok_packets::EquipPosition::empty(),
                flags: ragnarok_packets::RegularItemFlags::IDENTIFIED,
            },
        };

        super::items::open_item_info_window_for_item(
            &self.client_state,
            &mut self.interface,
            &inventory_item,
            None,
            &self.library,
            &self.texture_loader,
        );
    }

    /// `InputEvent::VendingOpen`.
    pub(crate) fn handle_input_vending_open(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::VendingOpen = event else {
            unreachable!("handle_input_vending_open called with a different event variant");
        };

        let vending = self.client_state.follow(client_state().vending());
        let Some((shop_name, entries)) = vending.open_request() else {
            return;
        };

        let items: Vec<ragnarok_packets::StoreItemEntry> = entries
            .into_iter()
            .map(|(inventory_index, amount, price)| ragnarok_packets::StoreItemEntry {
                inventory_index,
                amount,
                price,
            })
            .collect();

        let _ = self.networking_system.request_open_store(shop_name, items);
        self.close_vending_editor();
    }

    /// `InputEvent::VendingCancel`.
    pub(crate) fn handle_input_vending_cancel(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::VendingCancel = event else {
            unreachable!("handle_input_vending_cancel called with a different event variant");
        };

        self.cancel_vending_editor();
    }

    /// `InputEvent::TradeRequest`.
    pub(crate) fn handle_input_trade_request(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeRequest { account_id } = event else {
            unreachable!("handle_input_trade_request called with a different event variant");
        };

        let _ = self.networking_system.request_trade(ragnarok_packets::AccountId(account_id));
    }

    /// `InputEvent::TradeAccept`.
    pub(crate) fn handle_input_trade_accept(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeAccept { account_id } = event else {
            unreachable!("handle_input_trade_accept called with a different event variant");
        };

        let _ = account_id;
        let _ = self.networking_system.answer_trade(true);
    }

    /// `InputEvent::TradeDecline`.
    pub(crate) fn handle_input_trade_decline(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeDecline = event else {
            unreachable!("handle_input_trade_decline called with a different event variant");
        };

        let trade = self.client_state.follow_mut(client_state().trade());
        trade.clear_request();
        self.interface.close_window_with_class(WindowClass::TradeRequest);
        let _ = self.networking_system.answer_trade(false);
    }

    /// `InputEvent::TradeAddItem`.
    pub(crate) fn handle_input_trade_add_item(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeAddItem { inventory_index, amount } = event else {
            unreachable!("handle_input_trade_add_item called with a different event variant");
        };

        let _ = self.networking_system.add_trade_item(inventory_index, amount as u32);
    }

    /// `InputEvent::TradeOfferZeny`.
    pub(crate) fn handle_input_trade_offer_zeny(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeOfferZeny = event else {
            unreachable!("handle_input_trade_offer_zeny called with a different event variant");
        };

        let amount = self
            .client_state
            .follow(client_state().trade())
            .zeny()
            .trim()
            .parse::<u32>()
            .unwrap_or(0);
        if amount > 0 {
            let _ = self.networking_system.add_trade_item(0, amount);
        }
    }

    /// `InputEvent::TradeLock`.
    pub(crate) fn handle_input_trade_lock(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeLock = event else {
            unreachable!("handle_input_trade_lock called with a different event variant");
        };

        let _ = self.networking_system.confirm_trade();
        self.client_state.follow_mut(client_state().trade()).set_locked(true);
    }

    /// `InputEvent::TradeCommit`.
    pub(crate) fn handle_input_trade_commit(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeCommit = event else {
            unreachable!("handle_input_trade_commit called with a different event variant");
        };

        let _ = self.networking_system.commit_trade();
    }

    /// `InputEvent::TradeCancel`.
    pub(crate) fn handle_input_trade_cancel(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::TradeCancel = event else {
            unreachable!("handle_input_trade_cancel called with a different event variant");
        };

        let _ = self.networking_system.cancel_trade();
        self.close_trade();
    }
}
