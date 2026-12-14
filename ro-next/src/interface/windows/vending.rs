//! Vending shop editor (`MC_VENDING` / `ZC_OPENSTORE`).
//!
//! `ZC_OPENSTORE` opens the shop editor of the official 2026 client
//! (`UIMerchantShopMakeWnd`, window id `WID_MERCHANTSHOPMAKEWND`): a 400 pixel
//! wide window with the shop name field, one row per shop slot (item icon,
//! item name, "Sell price" and an editable price field) and the `OK`/`Cancel`
//! bitmap buttons. The cart window (`UIMerchantMirrorItemWnd`, window 232 in
//! the message table, "Available Items for Vending") is the item source; it
//! lives in `vending_cart.rs`.
//!
//! The official window keeps four rows visible and grows with the number of
//! items put up; the height is derived from the row count here as well instead
//! of being fixed.

use ro_next_interface::components::text_box::DefaultHandler;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::{Element, ElementBox};
use ro_next_interface::event::{ClickHandler, Event, EventQueue, InputHandler};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::alignment::{HorizontalAlignment, VerticalAlignment};
use ro_next_interface::layout::{MouseButton, Resolver, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::skin::Slice;
use ro_next_interface::window::{CustomWindow, Window};
use ragnarok_packets::InventoryIndex;
use ro_next_networking::InventoryItem;
use rust_state::{ManuallyAssertExt, Path, State, VecIndexExt};

use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::resource::ItemSource;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::renderer::skin::SkinImage;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::{ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt};
use crate::state::vending::{Vending, VendingEntryPathExt, VendingPathExt};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};
use crate::world::ResourceMetadata;

/// Width of the shop editor (`UIMerchantShopMakeWnd` uses 400).
pub const VENDING_WINDOW_WIDTH: f32 = 400.0;
/// Width available inside the window border (the classic theme uses 4 px).
const CONTENT_WIDTH: f32 = VENDING_WINDOW_WIDTH - 8.0;
/// Left edge of the shop name label.
const NAME_LABEL_X: f32 = 2.0;
/// Top edge of the shop name label.
const NAME_LABEL_Y: f32 = 6.0;
/// Shop name input, matching the official (41, 22, width - 66, 16) edit box.
const NAME_INPUT_X: f32 = 37.0;
const NAME_INPUT_Y: f32 = 5.0;
const NAME_INPUT_WIDTH: f32 = 334.0;
const NAME_INPUT_HEIGHT: f32 = 16.0;
/// Height of one shop row.
const ROW_HEIGHT: f32 = 42.0;
/// Top edge of the first row relative to the content area.
const FIRST_ROW_Y: f32 = 37.0;
/// The 32x32 item cell sits six pixels above the price field, like the
/// official `DrawItemSlotFrame(3, y - 18)`.
const ITEM_CELL_X: f32 = 3.0;
const ITEM_CELL_INSET_Y: f32 = 6.0;
const ITEM_CELL_SIZE: f32 = 32.0;
const ITEM_ICON_INSET: f32 = 4.0;
/// Item name starts right of the cell.
const ITEM_NAME_X: f32 = 35.0;
const ITEM_NAME_WIDTH: f32 = 180.0;
/// "Sell price" label and the editable price field.
const PRICE_LABEL_X: f32 = 231.0;
const PRICE_INPUT_X: f32 = 277.0;
const PRICE_INPUT_WIDTH: f32 = 94.0;
const PRICE_INPUT_HEIGHT: f32 = 16.0;
/// Footer button bar and the two 42x20 bitmap buttons.
// The footer bar itself is 27 px high; the remaining pixels keep the bitmap
// buttons off the window border (the official 260 px window ends this way).
const FOOTER_HEIGHT: f32 = 34.0;
const BUTTON_WIDTH: f32 = 42.0;
const BUTTON_HEIGHT: f32 = 20.0;
const OK_BUTTON_X: f32 = CONTENT_WIDTH - 88.0;
const CANCEL_BUTTON_X: f32 = CONTENT_WIDTH - 42.0;
/// The official editor never shrinks below four rows (260 px window height).
const MINIMUM_ROWS: f32 = 4.0;
/// Maximum number of digits in a price field (99,990,000 is the cap).
const MAXIMUM_PRICE_DIGITS: usize = 8;
/// Maximum shop name length accepted by `CZ_REQ_OPENSTORE`.
const MAXIMUM_SHOP_NAME_LENGTH: usize = 36;

struct ShopNameFocus;
struct PriceFocus;

fn noop_input(_: &State<ClientState>, _: &mut EventQueue<ClientState>) {}

/// Input handler of the price fields: digits only, with the official 99,990,000
/// cap expressed as a digit limit.
struct PriceInput<P> {
    path: P,
}

impl<P> PriceInput<P> {
    fn new(path: P) -> Self {
        Self { path }
    }
}

impl<P> InputHandler<ClientState> for PriceInput<P>
where
    P: Path<ClientState, String> + Copy,
{
    fn handle_character(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>, character: char) {
        match character {
            '\x08' => state.update_value_with(self.path, |price| {
                price.pop();
            }),
            '\x0d' | '\x1b' => queue.queue(Event::Unfocus),
            character if character.is_ascii_digit() => state.update_value_with(self.path, move |price| {
                if price.len() >= MAXIMUM_PRICE_DIGITS {
                    return;
                }

                let mut candidate = price.clone();
                candidate.push(character);
                if candidate.parse::<u32>().map(|value| value <= crate::state::vending::MAXIMUM_VENDING_PRICE) == Ok(true) {
                    price.push(character);
                }
            }),
            _ => {}
        }
    }
}

struct RemoveVendingEntry<A> {
    vending_path: A,
    inventory_index: u16,
}

impl<A> ClickHandler<ClientState> for RemoveVendingEntry<A>
where
    A: Path<ClientState, Vending> + Copy,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let inventory_index = self.inventory_index;
        state.update_value_with(self.vending_path, move |vending| {
            vending.clear_error();
            vending.remove_entry(inventory_index);
        });
    }
}

struct VendingItemInfo {
    inventory_index: u16,
}

impl ClickHandler<ClientState> for VendingItemInfo {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::OpenItemInfo {
            inventory_index: InventoryIndex(self.inventory_index),
            source: ItemSource::Cart,
        });
    }
}

struct OpenShop<A> {
    vending_path: A,
}

impl<A> ClickHandler<ClientState> for OpenShop<A>
where
    A: Path<ClientState, Vending> + Copy,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let vending = state.get(&self.vending_path);

        if vending.shop_name().trim().is_empty() {
            let error = state
                .get(&client_state().localization().vending_error_no_name())
                .to_owned();
            state.update_value_with(self.vending_path, move |vending| vending.set_error(error.clone()));
            return;
        }

        if vending.open_request().is_none() {
            let error = state
                .get(&client_state().localization().vending_error_no_items())
                .to_owned();
            state.update_value_with(self.vending_path, move |vending| vending.set_error(error.clone()));
            return;
        }

        state.update_value_with(self.vending_path, |vending| vending.clear_error());
        queue.queue(InputEvent::VendingOpen);
    }
}

struct CancelShop;

impl ClickHandler<ClientState> for CancelShop {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::VendingCancel);
    }
}

struct ShopLayoutInfo {
    area: Area,
    content_height: f32,
    rows: usize,
}

/// The shop editor content: header, item rows and footer buttons.
struct VendingShopEditor<A, B> {
    vending_path: A,
    cart_path: B,
    children: Vec<ElementBox<ClientState>>,
    shown_indices: Option<Vec<u16>>,
    remove_handlers: Vec<RemoveVendingEntry<A>>,
    info_handlers: Vec<VendingItemInfo>,
    open_handler: OpenShop<A>,
    cancel_handler: CancelShop,
}

impl<A, B> VendingShopEditor<A, B>
where
    A: Path<ClientState, Vending> + Copy,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy,
{
    fn new(vending_path: A, cart_path: B) -> Self {
        Self {
            vending_path,
            cart_path,
            children: Vec::new(),
            shown_indices: None,
            remove_handlers: Vec::new(),
            info_handlers: Vec::new(),
            open_handler: OpenShop { vending_path },
            cancel_handler: CancelShop,
        }
    }

    /// Rebuild the text box children and the per-row click handlers when the
    /// set of staged items changed.
    fn rebuild_children(&mut self, state: &State<ClientState>) {
        use ro_next_interface::prelude::*;

        let indices: Vec<u16> = state
            .get(&self.vending_path)
            .entries()
            .iter()
            .map(|entry| entry.inventory_index)
            .collect();

        if self.shown_indices.as_deref() == Some(indices.as_slice()) {
            return;
        }

        self.children.clear();
        self.remove_handlers.clear();
        self.info_handlers.clear();

        let shop_name_path = self.vending_path.shop_name();
        self.children.push(ErasedElement::new(text_box! {
            ghost_text: client_state().localization().vending_shop_name_placeholder(),
            state: shop_name_path,
            input_handler: DefaultHandler::<_, _, MAXIMUM_SHOP_NAME_LENGTH>::new(shop_name_path, noop_input),
            foreground_color: client_theme().tokens().color().text_primary(),
            background_color: client_theme().tokens().color().surface_sunken(),
            highlight_color: client_theme().tokens().color().selection(),
            height: NAME_INPUT_HEIGHT,
            corner_diameter: CornerDiameter::uniform(0.0),
            font_size: client_theme().tokens().typography().font_body(),
            horizontal_alignment: HorizontalAlignment::Left { offset: 3.0, border: 0.0 },
            vertical_alignment: VerticalAlignment::Center { offset: 0.0 },
            overflow_behavior: OverflowBehavior::Shrink,
            focus_id: ShopNameFocus,
            skinned: false,
            shadow_color: Color::TRANSPARENT,
            shadow_padding: ShadowPadding::uniform(0.0),
        }));

        for (index, inventory_index) in indices.iter().enumerate() {
            let price_path = self.vending_path.entries().index(index).price().manually_asserted();
            self.children.push(ErasedElement::new(text_box! {
                ghost_text: "0",
                state: price_path,
                input_handler: PriceInput::new(price_path),
                foreground_color: client_theme().tokens().color().text_primary(),
                background_color: client_theme().tokens().color().surface_sunken(),
                highlight_color: client_theme().tokens().color().selection(),
                height: PRICE_INPUT_HEIGHT,
                corner_diameter: CornerDiameter::uniform(0.0),
                font_size: client_theme().tokens().typography().font_body(),
                horizontal_alignment: HorizontalAlignment::Left { offset: 3.0, border: 0.0 },
                vertical_alignment: VerticalAlignment::Center { offset: 0.0 },
                overflow_behavior: OverflowBehavior::Shrink,
                focus_id: PriceFocus,
                skinned: false,
                shadow_color: Color::TRANSPARENT,
                shadow_padding: ShadowPadding::uniform(0.0),
            }));

            self.remove_handlers.push(RemoveVendingEntry {
                vending_path: self.vending_path,
                inventory_index: *inventory_index,
            });
            self.info_handlers.push(VendingItemInfo {
                inventory_index: *inventory_index,
            });
        }

        self.shown_indices = Some(indices);
    }
}

impl<A, B> Element<ClientState> for VendingShopEditor<A, B>
where
    A: Path<ClientState, Vending> + Copy + 'static,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy + 'static,
{
    type LayoutInfo = ShopLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            self.rebuild_children(state);

            let rows = state.get(&self.vending_path).row_count();
            let rows = rows.max(MINIMUM_ROWS as usize);
            let content_height = FIRST_ROW_Y + rows as f32 * ROW_HEIGHT + FOOTER_HEIGHT;
            let area = resolver.with_height(content_height);

            let name_area = Area {
                left: area.left + NAME_INPUT_X,
                top: area.top + NAME_INPUT_Y,
                width: NAME_INPUT_WIDTH,
                height: NAME_INPUT_HEIGHT,
            };
            let mut name_resolver = Resolver::new(name_area, 0.0, resolver.get_text_layouter());
            self.children[0].create_layout_info(state, store.child_store(0), &mut name_resolver);

            for (index, _) in state.get(&self.vending_path).entries().iter().enumerate() {
                let price_area = Area {
                    left: area.left + PRICE_INPUT_X,
                    top: area.top + FIRST_ROW_Y + index as f32 * ROW_HEIGHT,
                    width: PRICE_INPUT_WIDTH,
                    height: PRICE_INPUT_HEIGHT,
                };
                let mut price_resolver = Resolver::new(price_area, 0.0, resolver.get_text_layouter());
                self.children[index + 1].create_layout_info(state, store.child_store(index as u64 + 1), &mut price_resolver);
            }

            ShopLayoutInfo {
                area,
                content_height,
                rows,
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let area = layout_info.area;
        let vending = state.get(&self.vending_path);
        let cart = state.get(&self.cart_path);

        let name_label_path = client_state().localization().vending_shop_name_label();
        let price_label_path = client_state().localization().vending_price_label();
        let warning_text_path = client_state().localization().vending_warning_text();

        let text_primary = *state.get(&client_theme().tokens().color().text_primary());
        let text_secondary = *state.get(&client_theme().tokens().color().text_secondary());
        let text_disabled = *state.get(&client_theme().tokens().color().text_disabled());
        let danger = *state.get(&client_theme().tokens().color().state_danger());
        let font_body = *state.get(&client_theme().tokens().typography().font_body());
        let font_label = *state.get(&client_theme().tokens().typography().font_label());
        let font_small = *state.get(&client_theme().tokens().typography().font_sm());

        let name_label = state.get(&name_label_path).as_str();
        layout.add_text(
            Area {
                left: area.left + NAME_LABEL_X,
                top: area.top + NAME_LABEL_Y,
                width: 34.0,
                height: 16.0,
            },
            name_label,
            font_body,
            text_primary,
            Color::TRANSPARENT,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            VerticalAlignment::Center { offset: 0.0 },
            OverflowBehavior::Shrink,
        );

        let price_label = state.get(&price_label_path).as_str();

        for row in 0..layout_info.rows {
            let row_top = area.top + FIRST_ROW_Y + row as f32 * ROW_HEIGHT;
            let entry = vending.entries().get(row);
            let item = entry.and_then(|entry| {
                cart.iter()
                    .find(|item| item.index.0 == entry.inventory_index)
            });

            // 32x32 item cell (`itemwin_mid`) and the item icon.
            let cell_area = Area {
                left: area.left + ITEM_CELL_X,
                top: row_top - ITEM_CELL_INSET_Y,
                width: ITEM_CELL_SIZE,
                height: ITEM_CELL_SIZE,
            };
            layout.add_image(cell_area, SkinImage::InventoryPanel, Color::WHITE, Slice::NONE, false);

            if let Some(item) = item {
                if let Some(texture) = &item.metadata.texture {
                    layout.add_texture(
                        Area {
                            left: cell_area.left + ITEM_ICON_INSET,
                            top: cell_area.top + ITEM_ICON_INSET,
                            width: ITEM_CELL_SIZE - 2.0 * ITEM_ICON_INSET,
                            height: ITEM_CELL_SIZE - 2.0 * ITEM_ICON_INSET,
                        },
                        texture.clone(),
                        Color::WHITE,
                        false,
                    );
                }

                if let Some(entry) = entry
                    && entry.amount > 1
                {
                    layout.add_text(
                        cell_area,
                        &entry.amount.to_string(),
                        font_small,
                        text_primary,
                        Color::TRANSPARENT,
                        HorizontalAlignment::Right { offset: 2.0, border: 0.0 },
                        VerticalAlignment::Bottom { offset: 1.0 },
                        OverflowBehavior::Shrink,
                    );
                }

                if let Some(entry) = entry {
                    layout.add_text(
                        Area {
                            left: area.left + ITEM_NAME_X,
                            top: row_top + 3.0,
                            width: ITEM_NAME_WIDTH,
                            height: 16.0,
                        },
                        &entry.name,
                        font_body,
                        text_primary,
                        Color::TRANSPARENT,
                        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                        VerticalAlignment::Center { offset: 0.0 },
                        OverflowBehavior::Shrink,
                    );
                }
            }

            // The row's hit area excludes the price field so double clicking the
            // text box does not remove the item.
            let row_area = Area {
                left: area.left + ITEM_CELL_X,
                top: row_top - ITEM_CELL_INSET_Y,
                width: ITEM_NAME_X + ITEM_NAME_WIDTH - ITEM_CELL_X,
                height: ITEM_CELL_SIZE + 2.0 * ITEM_CELL_INSET_Y,
            };
            if row_area.check().run(layout)
                && let Some(item) = item
            {
                layout.add_immediate_tooltip(&item.metadata.tooltip_text);
                layout.register_click_handler(MouseButton::Right, &self.info_handlers[row]);
                if entry.is_some() {
                    layout.register_click_handler(MouseButton::DoubleLeft, &self.remove_handlers[row]);
                }
            }

            // "Sell price" label and the price field.
            layout.add_text(
                Area {
                    left: area.left + PRICE_LABEL_X,
                    top: row_top + 3.0,
                    width: PRICE_INPUT_X - 4.0 - PRICE_LABEL_X,
                    height: 16.0,
                },
                price_label,
                font_body,
                text_secondary,
                Color::TRANSPARENT,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );

            if entry.is_none() {
                let price_area = Area {
                    left: area.left + PRICE_INPUT_X,
                    top: row_top,
                    width: PRICE_INPUT_WIDTH,
                    height: PRICE_INPUT_HEIGHT,
                };
                layout.add_rectangle(
                    price_area,
                    CornerDiameter::uniform(0.0),
                    *state.get(&client_theme().tokens().color().state_disabled()),
                    Color::TRANSPARENT,
                    ShadowPadding::uniform(0.0),
                );
                layout.add_text(
                    price_area,
                    "0",
                    font_body,
                    text_disabled,
                    Color::TRANSPARENT,
                    HorizontalAlignment::Left { offset: 3.0, border: 0.0 },
                    VerticalAlignment::Center { offset: 0.0 },
                    OverflowBehavior::Shrink,
                );
            }
        }

        // Text box children: shop name first, then one price field per entry.
        for (index, child) in self.children.iter().enumerate() {
            child.lay_out(state, store.child_store(index as u64), &(), layout);
        }

        // Footer bar and the official OK/Cancel bitmaps.
        let footer_y = area.top + layout_info.content_height - 23.0;
        layout.add_image(
            Area {
                left: area.left,
                top: footer_y,
                width: CONTENT_WIDTH,
                height: 27.0,
            },
            SkinImage::TabBar,
            Color::WHITE,
            Slice::horizontal(12.0, 12.0),
            false,
        );

        let warning = match vending.error() {
            "" => state.get(&warning_text_path).as_str(),
            error => error,
        };
        layout.add_text(
            Area {
                left: area.left + 1.0,
                top: area.top + layout_info.content_height - 39.0,
                width: CONTENT_WIDTH - 2.0,
                height: 16.0,
            },
            warning,
            font_label,
            match vending.error() {
                "" => text_secondary,
                _ => danger,
            },
            Color::TRANSPARENT,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            VerticalAlignment::Center { offset: 0.0 },
            OverflowBehavior::Shrink,
        );

        let button_top = area.top + layout_info.content_height - 20.0;
        let ok_area = Area {
            left: area.left + OK_BUTTON_X,
            top: button_top,
            width: BUTTON_WIDTH,
            height: BUTTON_HEIGHT,
        };
        let ok_hovered = ok_area.check().run(layout);
        layout.add_image(
            ok_area,
            match ok_hovered {
                true => SkinImage::VendingOkHovered,
                false => SkinImage::VendingOk,
            },
            Color::WHITE,
            Slice::NONE,
            false,
        );
        if ok_hovered {
            layout.register_click_handler(MouseButton::Left, &self.open_handler);
        }

        let cancel_area = Area {
            left: area.left + CANCEL_BUTTON_X,
            top: button_top,
            width: BUTTON_WIDTH,
            height: BUTTON_HEIGHT,
        };
        let cancel_hovered = cancel_area.check().run(layout);
        layout.add_image(
            cancel_area,
            match cancel_hovered {
                true => SkinImage::VendingCancelHovered,
                false => SkinImage::VendingCancel,
            },
            Color::WHITE,
            Slice::NONE,
            false,
        );
        if cancel_hovered {
            layout.register_click_handler(MouseButton::Left, &self.cancel_handler);
        }
    }
}

pub struct VendingWindow<A, B> {
    vending_path: A,
    cart_path: B,
}

impl<A, B> VendingWindow<A, B> {
    pub fn new(vending_path: A, cart_path: B) -> Self {
        Self {
            vending_path,
            cart_path,
        }
    }
}

impl<A, B> CustomWindow<ClientState> for VendingWindow<A, B>
where
    A: Path<ClientState, Vending> + Copy + 'static,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy + 'static,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Vending)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: client_state().localization().vending_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            gaps: 0.0,
            minimum_width: VENDING_WINDOW_WIDTH,
            maximum_width: VENDING_WINDOW_WIDTH,
            elements: VendingShopEditor::new(self.vending_path, self.cart_path),
        }
    }
}
