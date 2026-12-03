//! Browse and buy from another player's vending shop.
//!
//! `CZ_REQ_BUY_FROMMC` (0x0130) requests the list; rAthena answers with
//! `ZC_PC_PURCHASE_ITEMLIST_FROMMC` (0x0800), which carries the seller's cart
//! slot, price, stock and item id of every row. The window is a vertical list
//! with the item icon on the left, the name in the middle and the price on the
//! right; hovering the icon shows the item tooltip and right-clicking opens the
//! full preview (`UIMerchantItemShopWnd` behaviour, with the row layout the
//! server uses for player shops).

use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, Event, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::alignment::{HorizontalAlignment, VerticalAlignment};
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::skin::Slice;
use ro_next_interface::window::{CustomWindow, Window};
use ragnarok_packets::InventoryIndex;
use rust_state::{Path, PathExt, Selector, State};

use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::renderer::skin::SkinImage;
use crate::state::theme::{ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt};
use crate::state::vending::{VendingBrowse, VendingBrowsePathExt};
use crate::state::{ClientState, client_theme};

/// Width of the shop window: one row is icon + name + price.
pub const VENDING_BROWSE_WIDTH: f32 = 340.0;
/// Available width inside the window border.
const CONTENT_WIDTH: f32 = VENDING_BROWSE_WIDTH - 8.0;
/// One shop row.
const ROW_HEIGHT: f32 = 36.0;
/// Item cell at the left of a row.
const ITEM_CELL_SIZE: f32 = 32.0;
const ITEM_CELL_X: f32 = 4.0;
const ITEM_CELL_INSET_Y: f32 = 2.0;
const ITEM_ICON_INSET: f32 = 4.0;
/// Name starts right of the icon cell.
const ITEM_NAME_X: f32 = 44.0;
const ITEM_NAME_WIDTH: f32 = 170.0;
/// Price is right aligned in the row.
const PRICE_WIDTH: f32 = 102.0;
/// Footer strip with the close button.
const FOOTER_HEIGHT: f32 = 34.0;
/// Close button size (`btn_close.bmp`).
const CLOSE_BUTTON_WIDTH: f32 = 42.0;
const CLOSE_BUTTON_HEIGHT: f32 = 20.0;
/// Fallback title when the shop entry did not carry a name.
const DEFAULT_SHOP_TITLE: &str = "Vending";

/// Double click on a row buys one unit.
struct BuyVendingItem {
    cart_index: InventoryIndex,
    price: u32,
}

impl ClickHandler<ClientState> for BuyVendingItem {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::BuyVendingItem {
            cart_index: self.cart_index,
            amount: 1,
            price: self.price,
        });
    }
}

/// Right click on an item icon opens the full item preview.
struct ShowVendingItemPreview {
    cart_index: InventoryIndex,
}

impl ClickHandler<ClientState> for ShowVendingItemPreview {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::OpenVendingShopItemInfo {
            cart_index: self.cart_index,
        });
    }
}

/// Footer close button.
struct CloseShop {
    window_id: u64,
}

impl ClickHandler<ClientState> for CloseShop {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(Event::CloseWindow { window_id: self.window_id });
    }
}

pub struct ShopListLayoutInfo {
    area: Area,
    content_height: f32,
    rows: usize,
}

pub struct VendingShopList<A> {
    browse_path: A,
    shown_rows: Vec<(InventoryIndex, u32, u16)>,
    buy_handlers: Vec<BuyVendingItem>,
    preview_handlers: Vec<ShowVendingItemPreview>,
    tooltips: Vec<String>,
    close_handler: CloseShop,
}

impl<A> VendingShopList<A>
where
    A: Path<ClientState, VendingBrowse> + Copy,
{
    fn new(browse_path: A) -> Self {
        Self {
            browse_path,
            shown_rows: Vec::new(),
            buy_handlers: Vec::new(),
            preview_handlers: Vec::new(),
            tooltips: Vec::new(),
            close_handler: CloseShop { window_id: 0 },
        }
    }

    fn rebuild_handlers(&mut self, state: &State<ClientState>) {
        let rows: Vec<(InventoryIndex, u32, u16)> = state
            .get(&self.browse_path)
            .items()
            .iter()
            .map(|item| (item.cart_index, item.price, item.stock))
            .collect();

        if self.shown_rows == rows {
            return;
        }

        self.buy_handlers.clear();
        self.preview_handlers.clear();
        self.tooltips.clear();

        for item in state.get(&self.browse_path).items() {
            self.buy_handlers.push(BuyVendingItem {
                cart_index: item.cart_index,
                price: item.price,
            });
            self.preview_handlers.push(ShowVendingItemPreview {
                cart_index: item.cart_index,
            });
            // The shop metadata only carries the composed name; build the full
            // tooltip (class, defense, weight, description, ...) from the same
            // item data the inventory tooltip uses, then append the shop price.
            let mut tooltip = crate::world::item_tooltip_text(&item.as_inventory_item());
            tooltip.push_str(&format!("\n\nPrice: {} z", item.price));
            self.tooltips.push(tooltip);
        }

        self.shown_rows = rows;
    }
}

impl<A> Element<ClientState> for VendingShopList<A>
where
    A: Path<ClientState, VendingBrowse> + Copy + 'static,
{
    type LayoutInfo = ShopListLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        self.close_handler.window_id = store.get_window_id();
        self.rebuild_handlers(state);

        with_single_resolver(resolvers, |resolver| {
            let count = state.get(&self.browse_path).items().len();
            let rows = count.clamp(2, 13);
            let content_height = rows as f32 * ROW_HEIGHT + FOOTER_HEIGHT;
            let area = resolver.with_height(content_height);

            ShopListLayoutInfo {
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
        let items = state.get(&self.browse_path).items();

        let text_primary = *state.get(&client_theme().tokens().color().text_primary());
        let text_secondary = *state.get(&client_theme().tokens().color().text_secondary());
        let hover_color = *state.get(&client_theme().tokens().color().surface_highlight());
        let font_small = *state.get(&client_theme().tokens().typography().font_sm());
        let font_body = *state.get(&client_theme().tokens().typography().font_body());

        for row in 0..layout_info.rows {
            let row_top = area.top + row as f32 * ROW_HEIGHT;
            let row_area = Area {
                left: area.left,
                top: row_top,
                width: CONTENT_WIDTH,
                height: ROW_HEIGHT,
            };
            let cell_area = Area {
                left: area.left + ITEM_CELL_X,
                top: row_top + ITEM_CELL_INSET_Y,
                width: ITEM_CELL_SIZE,
                height: ITEM_CELL_SIZE,
            };
            layout.add_image(cell_area, SkinImage::InventoryPanel, Color::WHITE, Slice::NONE, false);

            let Some(item) = items.get(row) else {
                continue;
            };

            let icon_area = Area {
                left: cell_area.left + ITEM_ICON_INSET,
                top: cell_area.top + ITEM_ICON_INSET,
                width: ITEM_CELL_SIZE - 2.0 * ITEM_ICON_INSET,
                height: ITEM_CELL_SIZE - 2.0 * ITEM_ICON_INSET,
            };
            let icon_hovered = icon_area.check().run(layout);
            let row_hovered = row_area.check().run(layout);
            let hovered = icon_hovered || row_hovered;

            if hovered {
                layout.add_rectangle(
                    row_area,
                    CornerDiameter::uniform(0.0),
                    hover_color,
                    Color::TRANSPARENT,
                    ShadowPadding::uniform(0.0),
                );
            }

            if let Some(texture) = &item.metadata.texture {
                layout.add_texture(icon_area, texture.clone(), Color::WHITE, false);
            }

            if icon_hovered {
                // The item description and price pop up when the icon is hovered.
                layout.add_immediate_tooltip(&self.tooltips[row]);
                layout.register_click_handler(MouseButton::Right, &self.preview_handlers[row]);
            }

            // The row itself buys (double click).
            if hovered {
                layout.register_click_handler(MouseButton::DoubleLeft, &self.buy_handlers[row]);
            }

            layout.add_text(
                Area {
                    left: area.left + ITEM_NAME_X,
                    top: row_top + 10.0,
                    width: ITEM_NAME_WIDTH,
                    height: 16.0,
                },
                &item.metadata.name,
                font_body,
                text_primary,
                Color::TRANSPARENT,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );

            if item.stock > 1 && item.stock != u16::MAX {
                layout.add_text(
                    Area {
                        left: area.left + ITEM_NAME_X,
                        top: row_top + 22.0,
                        width: ITEM_NAME_WIDTH,
                        height: 12.0,
                    },
                    &format!("x{}", item.stock),
                    font_small,
                    text_secondary,
                    Color::TRANSPARENT,
                    HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                    VerticalAlignment::Center { offset: 0.0 },
                    OverflowBehavior::Shrink,
                );
            }

            layout.add_text(
                Area {
                    left: area.left + CONTENT_WIDTH - PRICE_WIDTH - 8.0,
                    top: row_top + 10.0,
                    width: PRICE_WIDTH,
                    height: 16.0,
                },
                &format!("{} z", item.price),
                font_body,
                text_primary,
                Color::TRANSPARENT,
                HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );
        }

        // Footer: classic button bar with the close button on the right.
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

        let close_area = Area {
            left: area.left + CONTENT_WIDTH - 45.0,
            top: area.top + layout_info.content_height - 20.0,
            width: CLOSE_BUTTON_WIDTH,
            height: CLOSE_BUTTON_HEIGHT,
        };
        let close_hovered = close_area.check().run(layout);
        layout.add_image(
            close_area,
            match close_hovered {
                true => SkinImage::VendingCloseHovered,
                false => SkinImage::VendingClose,
            },
            Color::WHITE,
            Slice::NONE,
            false,
        );
        if close_hovered {
            layout.register_click_handler(MouseButton::Left, &self.close_handler);
        }
    }
}

pub struct VendingBrowseWindow<A> {
    browse_path: A,
}

impl<A> VendingBrowseWindow<A> {
    pub fn new(browse_path: A) -> Self {
        Self { browse_path }
    }
}

impl<A> CustomWindow<ClientState> for VendingBrowseWindow<A>
where
    A: Path<ClientState, VendingBrowse> + Copy + 'static,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendingBrowse)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        fn title<A>(browse_path: A) -> impl Selector<ClientState, String>
        where
            A: Path<ClientState, VendingBrowse>,
        {
            ComputedSelector::new_default(move |state: &ClientState| {
                let shop_name = browse_path.shop_name().follow_safe(state);

                match shop_name.is_empty() {
                    true => DEFAULT_SHOP_TITLE.to_owned(),
                    false => shop_name.clone(),
                }
            })
        }

        window! {
            title: title(self.browse_path),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            gaps: 0.0,
            minimum_width: VENDING_BROWSE_WIDTH,
            maximum_width: VENDING_BROWSE_WIDTH,
            elements: VendingShopList::new(self.browse_path),
        }
    }
}
