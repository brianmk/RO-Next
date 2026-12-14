use std::sync::Arc;

use ro_next_interface::MouseMode;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::{BaseLayoutInfo, Element};
use ro_next_interface::event::{ClickHandler, DropHandler, Event, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::{HorizontalAlignment, VerticalAlignment};
use ro_next_networking::{InventoryItem, InventoryItemDetails};
use rust_state::{Path, State};

use crate::InventoryPathExt;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::theme::{ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, ItemCardThemePathExt, TypographyTokensPathExt};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};
use crate::world::ResourceMetadata;

/// Default size of an item slot in interface pixels.
///
/// The `item_box!` component exposes a `size` option so that a larger variant
/// can be used for large icon grids while every other window keeps the default
/// size.
pub const DEFAULT_ITEM_BOX_SIZE: f32 = 40.0;

#[derive(Default)]
struct AmountDisplay {
    amount: u16,
    string: Option<String>,
}

impl AmountDisplay {
    fn update(&mut self, new_amount: u16) {
        if self.string.is_none() || self.amount != new_amount {
            self.string = Some(new_amount.to_string());
            self.amount = new_amount;
        }
    }
}

/// What the right click on an item box should do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemBoxContextMenu {
    /// The right click does nothing (default for item boxes that are not part
    /// of the player inventory, e.g. shop or cart lists).
    #[default]
    None,
    /// Open the inventory item context menu (use/equip, view info, ...).
    Inventory,
    /// Open the storage item context menu (take out, view info).
    Storage,
    /// Show the info window of a cart item; cart items are moved by dragging
    /// and double clicking, so there is no separate context menu.
    Cart,
}

struct ItemContextMenuHandler<P> {
    item_path: P,
    context_menu: ItemBoxContextMenu,
}

impl<P> ClickHandler<ClientState> for ItemContextMenuHandler<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        // Unwrapping here is fine since we only register the handler if the slot has a
        // item.
        let item = state.try_get(&self.item_path).unwrap();

        match self.context_menu {
            ItemBoxContextMenu::Inventory => queue.queue(InputEvent::OpenInventoryItemMenu {
                inventory_index: item.index,
            }),
            ItemBoxContextMenu::Storage => queue.queue(InputEvent::OpenStorageItemMenu { storage_index: item.index }),
            ItemBoxContextMenu::Cart => queue.queue(InputEvent::OpenItemInfo {
                inventory_index: item.index,
                source: ItemSource::Cart,
            }),
            ItemBoxContextMenu::None => {}
        }
    }
}

struct ItemBoxHandler<P> {
    item_path: P,
    source: ItemSource,
}

impl<P> ItemBoxHandler<P> {
    fn new(item_path: P, source: ItemSource) -> Self {
        Self { item_path, source }
    }
}

impl<P> ClickHandler<ClientState> for ItemBoxHandler<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        // Unwrapping here is fine since we only register the handler if the slot has a
        // item.
        let item = state.try_get(&self.item_path).unwrap().clone();

        // Do not start dragging immediately: a quick click on an item must not
        // pick it up by accident. The client promotes this pending drag to a real
        // `MoveItem` once the left button was held long enough or the mouse moved
        // beyond a small threshold while it was held.
        queue.queue(Event::SetMouseMode {
            mouse_mode: MouseMode::Custom {
                mode: MouseInputMode::PrepareItemDrag { item, source: self.source },
            },
        });
    }
}

impl<P> DropHandler<ClientState> for ItemBoxHandler<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { source, item },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: *source,
                destination: self.source,
                item: item.clone(),
            });
        }
    }
}

/// Forwards double clicks on an item to the client (used to store items in the
/// Kafra storage or take them out when the storage window is open).
struct ItemDoubleClickHandler<P> {
    item_path: P,
    source: ItemSource,
}

impl<P> ClickHandler<ClientState> for ItemDoubleClickHandler<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        // Unwrapping here is fine since we only register the handler if the slot has a
        // item.
        let item = state.try_get(&self.item_path).unwrap().clone();

        // The first click of the double click picked the item up; cancel that drag
        // state before the double-click action runs.
        queue.queue(Event::SetMouseMode {
            mouse_mode: MouseMode::Default,
        });

        // The client decides whether this is a storage move (storage window open)
        // or a use/equip action.
        queue.queue(InputEvent::ItemDoubleClick { source: self.source, item });
    }
}

/// Tooltip of the equipped item that occupies the same slot as `item`.
fn equipped_counterpart_tooltip(state: &State<ClientState>, item: &InventoryItem<ResourceMetadata>) -> Option<Arc<str>> {
    let equip_position = match &item.details {
        InventoryItemDetails::Equippable { equip_position, .. } => *equip_position,
        InventoryItemDetails::Regular { .. } => return None,
    };

    state
        .get(&client_state().inventory().items())
        .iter()
        .find(|candidate| {
            candidate.is_equipped()
                && matches!(
                    &candidate.details,
                    InventoryItemDetails::Equippable { equipped_position, .. } if equipped_position.contains(equip_position)
                )
        })
        .map(|candidate| candidate.metadata.tooltip_text.clone())
}

pub struct ItemBox<A> {
    item_path: A,
    handler: ItemBoxHandler<A>,
    context_menu_handler: ItemContextMenuHandler<A>,
    double_click_handler: ItemDoubleClickHandler<A>,
    context_menu: ItemBoxContextMenu,
    amount_display: AmountDisplay,
    /// Cached tooltip text of the item in this box (composed name, card slots,
    /// options, favorite). Cloned from the pre-composed item metadata, so no
    /// tooltip string is built per frame.
    tooltip: Option<Arc<str>>,
    /// Tooltip of the hovered item plus the tooltip of the currently equipped
    /// counterpart, shown while the footer's compare toggle is enabled.
    compare_tooltip: Option<Arc<str>>,
    /// Height (and width) of the square slot in interface pixels.
    size: f32,
    /// Draw only the item icon on a transparent cell (official inventory look;
    /// the slot art comes from the window's panel background).
    plain: bool,
}

impl<A> ItemBox<A>
where
    A: Copy,
{
    /// This function is supposed to be called from a component macro
    /// and not intended to be called manually.
    #[inline(always)]
    pub fn component_new(item_path: A, source: ItemSource, size: f32) -> Self {
        Self {
            item_path,
            handler: ItemBoxHandler::new(item_path, source),
            context_menu_handler: ItemContextMenuHandler {
                item_path,
                context_menu: ItemBoxContextMenu::None,
            },
            double_click_handler: ItemDoubleClickHandler { item_path, source },
            context_menu: ItemBoxContextMenu::None,
            amount_display: AmountDisplay::default(),
            tooltip: None,
            compare_tooltip: None,
            size: size.max(1.0),
            plain: false,
        }
    }

    /// Use the official flat slot style: no per-cell card, only the icon with a
    /// four pixel inset (the inventory background supplies the slot art).
    pub fn with_plain_style(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Enable the right click context menu on this item box.
    pub fn with_context_menu(mut self, context_menu: ItemBoxContextMenu) -> Self {
        self.context_menu = context_menu;
        self.context_menu_handler.context_menu = context_menu;
        self
    }
}

impl<A> Element<ClientState> for ItemBox<A>
where
    A: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let area = resolver.with_height(self.size);

            self.tooltip = state.try_get(&self.item_path).map(|item| item.metadata.tooltip_text.clone());
            self.compare_tooltip = None;

            if *state.get(&client_state().interface_settings().inventory_compare())
                && let Some(item) = state.try_get(&self.item_path)
                && let Some(equipped_tooltip) = equipped_counterpart_tooltip(state, item)
            {
                let item_tooltip = self.tooltip.as_deref().unwrap_or_default();
                self.compare_tooltip = Some(Arc::from(format!("{item_tooltip}\n\nEquipped:\n{equipped_tooltip}")));
            }

            if let Some(item) = state.try_get(&self.item_path)
                && item.metadata.texture.as_ref().is_some()
                && let InventoryItemDetails::Regular { amount, .. } = &item.details
            {
                self.amount_display.update(*amount);
            }

            Self::LayoutInfo { area }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        // The card colors come from the interface theme so that the classic
        // (light) theme gets white cards while the default theme stays dark.
        let item_card_theme = client_theme().item_card();
        // The slot is designed for a 40 pixel box; a larger box scales the
        // corner radius, shadow and amount text so the enlarged card stays
        // balanced and the amount remains readable.
        let size_scale = (self.size / DEFAULT_ITEM_BOX_SIZE).clamp(1.0, 1.75);

        let (is_hovered, background_color) = match layout.get_mouse_mode() {
            MouseMode::Custom {
                mode: MouseInputMode::MoveItem { .. },
            } => match layout_info.area.check().any_mouse_mode().run(layout) {
                true => {
                    // Since we are not in default mouse mode we need to mark the window as
                    // hovered.
                    layout.set_hovered();

                    (true, *state.get(&item_card_theme.drag_hovered_background_color()))
                }
                false => (false, *state.get(&item_card_theme.drag_background_color())),
            },
            _ => match layout_info.area.check().run(layout) {
                true => (true, *state.get(&item_card_theme.hovered_background_color())),
                false => (false, *state.get(&item_card_theme.background_color())),
            },
        };

        let is_dragging = matches!(layout.get_mouse_mode(), MouseMode::Custom {
            mode: MouseInputMode::MoveItem { .. },
        });

        if !self.plain {
            layout.add_rectangle(
                layout_info.area,
                CornerDiameter::uniform((20.0 * size_scale).min(self.size / 4.0)),
                background_color,
                *state.get(&item_card_theme.border_color()),
                ShadowPadding::diagonal(2.0 * size_scale, 5.0 * size_scale),
            );
        }

        if is_hovered {
            layout.register_drop_handler(&self.handler);
        }

        if is_hovered
            && !is_dragging
            && let Some(tooltip) = self.compare_tooltip.as_deref().or(self.tooltip.as_deref())
        {
            // Items show their information immediately while hovered (the
            // delayed tooltip path is for short button labels).
            layout.add_immediate_tooltip(tooltip);
        }

        if let Some(item) = state.try_get(&self.item_path)
            && let Some(texture) = item.metadata.texture.as_ref()
        {
            let texture_size = match self.plain {
                // Fill the square cell. The item textures carry their own
                // transparent padding; an extra inset made them look tiny in a
                // widened inventory.
                true => layout_info.area.width.min(layout_info.area.height).max(1.0),
                false => layout_info.area.width.min(layout_info.area.height),
            };
            let texture_area = Area {
                left: layout_info.area.left + (layout_info.area.width - texture_size) / 2.0,
                top: layout_info.area.top + (layout_info.area.height - texture_size) / 2.0,
                width: texture_size,
                height: texture_size,
            };

            layout.add_texture(texture_area, texture.clone(), Color::WHITE, false);

            let tokens = client_theme().tokens();
            let typography = tokens.typography();
            let favorite_font_size = (*state.get(&typography.font_body_lg())).scaled_by(size_scale);
            let amount_font_size = (*state.get(&typography.font_body())).scaled_by(size_scale);

            if item.is_favorite() {
                let marker_area = Area {
                    left: layout_info.area.left + 2.0 * size_scale,
                    top: layout_info.area.top + 1.0 * size_scale,
                    width: 12.0 * size_scale,
                    height: 12.0 * size_scale,
                };

                layout.add_text(
                    marker_area,
                    "*",
                    favorite_font_size,
                    *state.get(&client_theme().tokens().color().state_favorite()),
                    *state.get(&client_theme().tokens().color().state_favorite()),
                    HorizontalAlignment::Left { offset: 0.0, border: 1.0 },
                    VerticalAlignment::Top { offset: 0.0 },
                    OverflowBehavior::Shrink,
                );
            }

            if is_hovered {
                layout.register_click_handler(MouseButton::Left, &self.handler);
                layout.register_click_handler(MouseButton::DoubleLeft, &self.double_click_handler);

                if self.context_menu != ItemBoxContextMenu::None {
                    layout.register_click_handler(MouseButton::Right, &self.context_menu_handler);
                }
            }

            if matches!(item.details, InventoryItemDetails::Regular { .. })
                && let Some(amount) = self.amount_display.string.as_ref()
            {
                // The amount display is populated in `create_layout_info`; an item
                // can arrive between layout creation and layout (e.g. the login
                // inventory burst), in which case we simply skip the amount text
                // for this frame instead of unwrapping `None`.
                layout.add_text(
                    layout_info.area,
                    amount,
                    amount_font_size,
                    *state.get(&item_card_theme.text_color()),
                    *state.get(&item_card_theme.highlight_color()),
                    // TODO: Put this in the theme
                    HorizontalAlignment::Right {
                        offset: 3.0 * size_scale,
                        border: 3.0 * size_scale,
                    },
                    // TODO: Put this in the theme
                    VerticalAlignment::Bottom { offset: 3.0 * size_scale },
                    OverflowBehavior::Shrink,
                );
            }
        }
    }
}
