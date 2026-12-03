//! Browse and buy from another player's vending shop.
//!
//! `CZ_REQ_BUY_FROMMC` (0x0130) requests the list; rAthena answers with
//! `ZC_PC_PURCHASE_ITEMLIST_FROMMC` (0x0800), which carries the seller's cart
//! slot, price, stock and item id of every row. The official client shows the
//! shop as a grid of item icons (`UIMerchantItemShopWnd`); hovering a cell
//! shows the item's tooltip, right-clicking opens its full preview and double
//! clicking buys one unit (`CZ_PC_PURCHASE_ITEMLIST_FROMMC`, 0x0134).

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

/// Width of the shop window (`UIMerchantItemShopWnd` / roBrowser `VendingShop`).
pub const VENDING_BROWSE_WIDTH: f32 = 288.0;
/// Available width inside the window border.
const CONTENT_WIDTH: f32 = VENDING_BROWSE_WIDTH - 8.0;
/// The grid starts 16 px from the window edge, like the official item window.
const GRID_LEFT: f32 = 12.0;
const CELL_SIZE: f32 = 32.0;
const COLUMNS: usize = 8;
const MINIMUM_ROWS: usize = 2;
const MAXIMUM_ROWS: usize = 6;
/// Footer strip with the close button.
const FOOTER_HEIGHT: f32 = 34.0;
/// Item icon inset inside its 32 px slot.
const ICON_INSET: f32 = 4.0;
/// Close button size (`btn_close.bmp`).
const CLOSE_BUTTON_WIDTH: f32 = 42.0;
const CLOSE_BUTTON_HEIGHT: f32 = 20.0;
/// Fallback title when the shop entry did not carry a name.
const DEFAULT_SHOP_TITLE: &str = "Vending";

/// Double click on a cell buys one unit.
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

/// Right click on a cell opens the full item preview (image + description).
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

pub struct ShopGridLayoutInfo {
    area: Area,
    content_height: f32,
    rows: usize,
}

pub struct VendingShopGrid<A> {
    browse_path: A,
    shown_rows: Vec<(InventoryIndex, u32, u16)>,
    buy_handlers: Vec<BuyVendingItem>,
    preview_handlers: Vec<ShowVendingItemPreview>,
    tooltips: Vec<String>,
    close_handler: CloseShop,
}

impl<A> VendingShopGrid<A>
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
            self.tooltips.push(format!("{}\n{} z", item.metadata.tooltip_text, item.price));
        }

        self.shown_rows = rows;
    }
}

impl<A> Element<ClientState> for VendingShopGrid<A>
where
    A: Path<ClientState, VendingBrowse> + Copy + 'static,
{
    type LayoutInfo = ShopGridLayoutInfo;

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
            let rows = count.div_ceil(COLUMNS).clamp(MINIMUM_ROWS, MAXIMUM_ROWS);
            let content_height = rows as f32 * CELL_SIZE + FOOTER_HEIGHT;
            let area = resolver.with_height(content_height);

            ShopGridLayoutInfo {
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
        let hover_color = *state.get(&client_theme().tokens().color().surface_highlight());
        let font_small = *state.get(&client_theme().tokens().typography().font_sm());

        for row in 0..layout_info.rows {
            for column in 0..COLUMNS {
                let index = row * COLUMNS + column;
                let cell_area = Area {
                    left: area.left + GRID_LEFT + column as f32 * CELL_SIZE,
                    top: area.top + row as f32 * CELL_SIZE,
                    width: CELL_SIZE,
                    height: CELL_SIZE,
                };

                let hovered = cell_area.check().run(layout);

                if hovered {
                    layout.add_rectangle(
                        cell_area,
                        CornerDiameter::uniform(0.0),
                        hover_color,
                        Color::TRANSPARENT,
                        ShadowPadding::uniform(0.0),
                    );
                }

                layout.add_image(cell_area, SkinImage::InventoryPanel, Color::WHITE, Slice::NONE, false);

                let Some(item) = items.get(index) else {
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

                if item.stock > 1 && item.stock != u16::MAX {
                    layout.add_text(
                        cell_area,
                        &item.stock.to_string(),
                        font_small,
                        text_primary,
                        Color::TRANSPARENT,
                        HorizontalAlignment::Right { offset: 2.0, border: 0.0 },
                        VerticalAlignment::Bottom { offset: 1.0 },
                        OverflowBehavior::Shrink,
                    );
                }

                if hovered {
                    layout.add_immediate_tooltip(&self.tooltips[index]);
                    layout.register_click_handler(MouseButton::Right, &self.preview_handlers[index]);
                    layout.register_click_handler(MouseButton::DoubleLeft, &self.buy_handlers[index]);
                }
            }
        }

        // Footer: the classic button bar with the close button on the right.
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
            elements: VendingShopGrid::new(self.browse_path),
        }
    }
}
