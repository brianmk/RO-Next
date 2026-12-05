//! Cart window of the vending shop editor (`UIMerchantMirrorItemWnd`).
//!
//! The official client opens this small window next to the shop editor: a
//! 280 pixel wide grid of the cart items that may be put up, with the same
//! `itemwin_mid` slot cells as the inventory and the item quantity in the
//! bottom right corner of every cell. Double clicking a cell stages the whole
//! stack in the shop editor (the official client adds the stack from the
//! mirror window); right clicking shows the item information.

use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::alignment::{HorizontalAlignment, VerticalAlignment};
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::skin::Slice;
use ro_next_interface::window::{CustomWindow, Window};
use ragnarok_packets::InventoryIndex;
use ro_next_networking::InventoryItem;
use rust_state::{Path, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::resource::ItemSource;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::renderer::skin::SkinImage;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::{ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt};
use crate::state::vending::Vending;
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};
use crate::world::ResourceMetadata;

/// Width of the cart window (`UIMerchantMirrorItemWnd` uses 280).
pub const VENDING_CART_WINDOW_WIDTH: f32 = 280.0;
/// Available width inside the window border.
const CONTENT_WIDTH: f32 = VENDING_CART_WINDOW_WIDTH - 8.0;
/// The official grid starts 40 pixels from the left edge (20 pixels of
/// `itemwin_left` art plus the 20 pixel content inset).
const GRID_LEFT: f32 = 36.0;
/// Cell size of the cart grid.
const CELL_SIZE: f32 = 32.0;
const COLUMNS: usize = 7;
const MINIMUM_ROWS: usize = 2;
const MAXIMUM_ROWS: usize = 9;
/// Space below the grid: the official `DrawButtonBar` strip and the resize grip.
// Grid to window bottom: 27 px button bar plus the bottom border.
const FOOTER_HEIGHT: f32 = 34.0;
/// Icon inset inside a 32 pixel slot.
const ICON_INSET: f32 = 4.0;

struct AddCartItem<A, B> {
    vending_path: A,
    cart_path: B,
    inventory_index: u16,
}

impl<A, B> ClickHandler<ClientState> for AddCartItem<A, B>
where
    A: Path<ClientState, Vending> + Copy,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let Some(item) = state
            .get(&self.cart_path)
            .iter()
            .find(|item| item.index.0 == self.inventory_index)
        else {
            return;
        };

        let amount = match &item.details {
            ro_next_networking::InventoryItemDetails::Regular { amount, .. } => *amount,
            ro_next_networking::InventoryItemDetails::Equippable { .. } => 1,
        };

        let entry = crate::state::vending::VendingEntry {
            inventory_index: item.index.0,
            amount,
            price: String::new(),
            name: item.metadata.name.clone(),
        };

        state.update_value_with(self.vending_path, move |vending| {
            vending.clear_error();
            vending.add_entry(entry.clone());
        });
    }
}

struct CartItemInfo {
    inventory_index: u16,
}

impl ClickHandler<ClientState> for CartItemInfo {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::OpenItemInfo {
            inventory_index: InventoryIndex(self.inventory_index),
            source: ItemSource::Cart,
        });
    }
}

struct CartLayoutInfo {
    area: Area,
    content_height: f32,
    rows: usize,
}

struct VendingCartGrid<A, B> {
    vending_path: A,
    cart_path: B,
    handlers: Vec<AddCartItem<A, B>>,
    info_handlers: Vec<CartItemInfo>,
    shown_items: Vec<u16>,
}

impl<A, B> VendingCartGrid<A, B>
where
    A: Path<ClientState, Vending> + Copy,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy,
{
    fn new(vending_path: A, cart_path: B) -> Self {
        Self {
            vending_path,
            cart_path,
            handlers: Vec::new(),
            info_handlers: Vec::new(),
            shown_items: Vec::new(),
        }
    }

    fn rebuild_handlers(&mut self, state: &State<ClientState>) {
        let indices: Vec<u16> = state.get(&self.cart_path).iter().map(|item| item.index.0).collect();

        if self.shown_items == indices {
            return;
        }

        self.handlers.clear();
        self.info_handlers.clear();

        for inventory_index in &indices {
            self.handlers.push(AddCartItem {
                vending_path: self.vending_path,
                cart_path: self.cart_path,
                inventory_index: *inventory_index,
            });
            self.info_handlers.push(CartItemInfo {
                inventory_index: *inventory_index,
            });
        }

        self.shown_items = indices;
    }

    fn rows_for(items: usize) -> usize {
        items.div_ceil(COLUMNS).clamp(MINIMUM_ROWS, MAXIMUM_ROWS)
    }
}

impl<A, B> Element<ClientState> for VendingCartGrid<A, B>
where
    A: Path<ClientState, Vending> + Copy + 'static,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy + 'static,
{
    type LayoutInfo = CartLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            self.rebuild_handlers(state);

            let rows = Self::rows_for(state.get(&self.cart_path).len());
            let content_height = rows as f32 * CELL_SIZE + FOOTER_HEIGHT;
            let area = resolver.with_height(content_height);

            CartLayoutInfo {
                area,
                content_height,
                rows,
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let area = layout_info.area;
        let cart = state.get(&self.cart_path);

        let text_primary = *state.get(&client_theme().tokens().color().text_primary());
        let font_small = *state.get(&client_theme().tokens().typography().font_sm());

        let grid_area = Area {
            left: area.left + GRID_LEFT,
            top: area.top,
            width: COLUMNS as f32 * CELL_SIZE,
            height: layout_info.rows as f32 * CELL_SIZE,
        };

        for row in 0..layout_info.rows {
            for column in 0..COLUMNS {
                let cell_area = Area {
                    left: grid_area.left + column as f32 * CELL_SIZE,
                    top: grid_area.top + row as f32 * CELL_SIZE,
                    width: CELL_SIZE,
                    height: CELL_SIZE,
                };

                layout.add_image(cell_area, SkinImage::InventoryPanel, Color::WHITE, Slice::NONE, false);

                let index = row * COLUMNS + column;
                let Some(item) = cart.get(index) else {
                    continue;
                };

                if let Some(texture) = &item.metadata.texture {
                    layout.add_texture(
                        Area {
                            left: cell_area.left + ICON_INSET,
                            top: cell_area.top + ICON_INSET,
                            width: CELL_SIZE - 2.0 * ICON_INSET,
                            height: CELL_SIZE - 2.0 * ICON_INSET,
                        },
                        texture.clone(),
                        Color::WHITE,
                        false,
                    );
                }

                if let ro_next_networking::InventoryItemDetails::Regular { amount, .. } = &item.details
                    && *amount > 1
                {
                    layout.add_text(
                        cell_area,
                        &amount.to_string(),
                        font_small,
                        text_primary,
                        Color::TRANSPARENT,
                        HorizontalAlignment::Right { offset: 2.0, border: 0.0 },
                        VerticalAlignment::Bottom { offset: 1.0 },
                        OverflowBehavior::Shrink,
                    );
                }

                if cell_area.check().run(layout) {
                    layout.add_immediate_tooltip(&item.metadata.tooltip_text);
                    layout.register_click_handler(MouseButton::Right, &self.info_handlers[index]);
                    layout.register_click_handler(MouseButton::DoubleLeft, &self.handlers[index]);
                }
            }
        }

        // The official cart window ends in the button bar strip with the resize
        // grip in its bottom right corner.
        layout.add_image(
            Area {
                left: area.left,
                top: area.top + layout_info.content_height - 23.0,
                width: CONTENT_WIDTH,
                height: 27.0,
            },
            SkinImage::TabBar,
            Color::WHITE,
            Slice::horizontal(12.0, 12.0),
            false,
        );

        layout.add_image(
            Area {
                left: area.left + CONTENT_WIDTH - 16.0,
                top: area.top + layout_info.content_height - 12.0,
                width: 16.0,
                height: 16.0,
            },
            SkinImage::VendingResize,
            Color::WHITE,
            Slice::NONE,
            false,
        );
    }
}

pub struct VendingCartWindow<A, B> {
    vending_path: A,
    cart_path: B,
}

impl<A, B> VendingCartWindow<A, B> {
    pub fn new(vending_path: A, cart_path: B) -> Self {
        Self {
            vending_path,
            cart_path,
        }
    }
}

impl<A, B> CustomWindow<ClientState> for VendingCartWindow<A, B>
where
    A: Path<ClientState, Vending> + Copy + 'static,
    B: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy + 'static,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendingCart)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: client_state().localization().vending_available_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            gaps: 0.0,
            minimum_width: VENDING_CART_WINDOW_WIDTH,
            maximum_width: VENDING_CART_WINDOW_WIDTH,
            elements: VendingCartGrid::new(self.vending_path, self.cart_path),
        }
    }
}
