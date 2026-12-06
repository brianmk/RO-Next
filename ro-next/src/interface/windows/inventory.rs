use ro_next_interface::components::sidebar::Sidebar;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::{BaseLayoutInfo, Element, ElementBox};
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::area::{Area, PartialArea};
use ro_next_interface::layout::{MouseButton, Resolver, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::{ComputedSelector, HorizontalAlignment, VerticalAlignment};
use ro_next_interface::skin::Slice;
use ro_next_interface::window::{CustomWindow, Window};
use ro_next_networking::InventoryItem;
use rust_state::{Path, PathExt, Selector, State, VecIndexExt};

use crate::ItemSource;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::components::item_box::{ItemBox, ItemBoxContextMenu};
use crate::interface::components::zeny::ZenyDisplay;
use crate::interface::windows::WindowClass;
use crate::loaders::{FontSize, OverflowBehavior};
use crate::renderer::skin::SkinImage;
use crate::settings::{InterfaceSettings, InterfaceSettingsPathExt};
use crate::state::inventory::{ItemCategory, item_category};
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::ResourceMetadata;

/// Number of rows of the inventory grid.
const INVENTORY_ROWS: usize = 4;
/// Number of columns of the inventory grid.
const INVENTORY_COLUMNS: usize = 10;
/// Maximum number of items that are shown in one tab. Like the original client
/// the grid is fixed size; items beyond this are clipped (the inventory has no
/// scroll view, same as before the tabs were added).
const SLOTS_PER_TAB: usize = INVENTORY_ROWS * INVENTORY_COLUMNS;

pub struct InventoryWindow<A, B> {
    items_path: A,
    settings_path: B,
}

impl<A, B> InventoryWindow<A, B> {
    pub fn new(items_path: A, settings_path: B) -> Self {
        Self { items_path, settings_path }
    }
}

impl<A, B> CustomWindow<ClientState> for InventoryWindow<A, B>
where
    A: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
    B: Path<ClientState, InterfaceSettings>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Inventory)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        // Vertical 23 px tab strip on the left, official 2019 inventory layout.
        // TODO(ui): the footer still misses the compare and sort icons of the
        // official client; add them together with the item comparison and
        // sorting features, so the buttons are not dead UI.
        window! {
            title: client_state().localization().inventory_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            // Official inventory: ten 32 pixel cells per row plus the border.
            // The grid caps the cells at 32 px so the tiled `itemwin_mid`
            // background stays aligned when the window is widened; the cells
            // shrink below that only when the window is too short for four
            // rows plus the footer.
            resizable: true,
            minimum_width: 351.0,
            maximum_width: 1200.0,
            minimum_height: 183.0,
            elements: Sidebar::new(
                // Vertical tab strip of the official 2019 inventory.
                23.0,
                (
                    InventoryTab::new(self.settings_path, ItemCategory::Consumables, "U\ns\ne"),
                    InventoryTab::new(self.settings_path, ItemCategory::Equipments, "E\nq\np"),
                    InventoryTab::new(self.settings_path, ItemCategory::Misc, "E\nt\nc"),
                ),
                InventoryContent::new(
                    InventoryGrid::new(self.items_path, self.settings_path),
                    split! {
                        gaps: theme().window().gaps(),
                        children: (
                            text! {
                                text: item_count_text(self.items_path, self.settings_path),
                                height: 17.0,
                                overflow_behavior: OverflowBehavior::Shrink,
                            },
                            text! {
                                text: client_state().localization().zeny_text(),
                                height: 17.0,
                                overflow_behavior: OverflowBehavior::Shrink,
                            },
                            ZenyDisplay::new(client_state().zeny()),
                            FooterIconButton::new(self.settings_path, FooterToggle::Compare),
                            FooterIconButton::new(self.settings_path, FooterToggle::DropLock),
                            FooterIconButton::new(self.settings_path, FooterToggle::Sort),
                            button! {
                                text: client_state().localization().cart_window_title(),
                                height: 17.0,
                                event: |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                                    queue.queue(InputEvent::OpenCartWindow);
                                },
                            },
                        ),
                    },
                ),
            ),
        }
    }
}

/// Footer item counter ("shown/max" of the selected tab).
fn item_count_text<A, B>(items_path: A, settings_path: B) -> impl Selector<ClientState, String>
where
    A: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>> + Copy,
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    ComputedSelector::new_default(move |state: &ClientState| {
        let tab = *settings_path.inventory_tab().follow_safe(state);
        let items = items_path.follow_safe(state);
        let count = items
            .iter()
            .filter(|item| item_category(item) == tab && !item.is_equipped())
            .count()
            .min(SLOTS_PER_TAB);

        format!("{count}/{SLOTS_PER_TAB}")
    })
}

/// Tool toggle of the inventory footer.
#[derive(Clone, Copy)]
enum FooterToggle {
    Compare,
    DropLock,
    Sort,
}

impl FooterToggle {
    fn image(self, enabled: bool) -> (SkinImage, f32, f32) {
        match (self, enabled) {
            (FooterToggle::Compare, true) => (SkinImage::InventoryCompareOn, 12.0, 12.0),
            (FooterToggle::Compare, false) => (SkinImage::InventoryCompareOff, 12.0, 12.0),
            (FooterToggle::DropLock, true) => (SkinImage::InventoryDropLockOn, 14.0, 11.0),
            (FooterToggle::DropLock, false) => (SkinImage::InventoryDropLockOff, 14.0, 11.0),
            (FooterToggle::Sort, _) => (SkinImage::InventorySort, 25.0, 17.0),
        }
    }
}

/// One icon toggle of the official 2019 inventory footer.
struct FooterIconButton<B> {
    settings_path: B,
    toggle: FooterToggle,
}

impl<B> FooterIconButton<B>
where
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    fn new(settings_path: B, toggle: FooterToggle) -> Self {
        Self { settings_path, toggle }
    }

    fn is_enabled(&self, state: &State<ClientState>) -> bool {
        match self.toggle {
            FooterToggle::Compare => *state.get(&self.settings_path.inventory_compare()),
            FooterToggle::DropLock => *state.get(&self.settings_path.inventory_drop_lock()),
            FooterToggle::Sort => *state.get(&self.settings_path.inventory_sort()),
        }
    }
}

impl<B> ClickHandler<ClientState> for FooterIconButton<B>
where
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let enabled = self.is_enabled(state);

        match self.toggle {
            FooterToggle::Compare => state.update_value(self.settings_path.inventory_compare(), !enabled),
            FooterToggle::DropLock => state.update_value(self.settings_path.inventory_drop_lock(), !enabled),
            FooterToggle::Sort => state.update_value(self.settings_path.inventory_sort(), !enabled),
        }
    }
}

impl<B> Element<ClientState> for FooterIconButton<B>
where
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: resolver.with_height(17.0),
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let enabled = self.is_enabled(state);
        let (image, icon_width, icon_height) = self.toggle.image(enabled);

        let area = layout_info.area;
        let icon_area = Area {
            left: area.left + (area.width - icon_width) * 0.5,
            top: area.top + (area.height - icon_height) * 0.5,
            width: icon_width,
            height: icon_height,
        };

        if area.check().run(layout) {
            layout.set_hovered();
            // Same hit-test rule as the framework buttons: without the hover
            // gate one click toggled every footer button.
            layout.register_click_handler(MouseButton::Left, self);
        }

        layout.add_image(icon_area, image, Color::rgb_u8(255, 255, 255), Slice::NONE, false);
    }
}

/// One tab of the official vertical inventory tab strip./// One tab of the
/// official vertical inventory tab strip.
///
/// The 2019 client draws the tabs as white 20 px buttons with a one pixel
/// `#ccc` border, rounded on the left side only, and stacks the label
/// top-to-bottom. The selected tab is highlighted.
struct InventoryTab<B> {
    settings_path: B,
    tab: ItemCategory,
    label: &'static str,
}

impl<B> InventoryTab<B>
where
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    fn new(settings_path: B, tab: ItemCategory, label: &'static str) -> Self {
        Self { settings_path, tab, label }
    }
}

impl<B> ClickHandler<ClientState> for InventoryTab<B>
where
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value(self.settings_path.inventory_tab(), self.tab);
    }
}

impl<B> Element<ClientState> for InventoryTab<B>
where
    B: Path<ClientState, InterfaceSettings> + Copy,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: resolver.with_height(46.0),
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let selected = *state.get(&self.settings_path.inventory_tab()) == self.tab;
        let hovered = layout_info.area.check().run(layout);

        if hovered {
            layout.set_hovered();
            // Only the hovered tab may handle the click. Registering every tab
            // made one click run all three handlers, so the last tab in the
            // strip always won and the clicked tab never changed.
            layout.register_click_handler(MouseButton::Left, self);
        }

        let background = match (selected, hovered) {
            (true, _) => Color::rgb_u8(206, 222, 255),
            (false, true) => Color::rgb_u8(235, 241, 255),
            (false, false) => Color::rgb_u8(252, 252, 252),
        };

        layout.add_rectangle(
            layout_info.area,
            // Rounded on the left side only, like the official tabs.
            CornerDiameter {
                top_left: 5.0,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 5.0,
            },
            background,
            Color::rgb_u8(204, 204, 204),
            ShadowPadding::uniform(1.0),
        );

        let text_color = match selected {
            true => Color::rgb_u8(20, 30, 80),
            false => Color::rgb_u8(70, 70, 80),
        };

        layout.add_text(
            layout_info.area,
            self.label,
            FontSize(11.0),
            text_color,
            text_color,
            HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
            VerticalAlignment::Center { offset: 0.0 },
            OverflowBehavior::Shrink,
        );

    }
}

/// Inventory body: the item grid fills the available area above a
/// bottom-anchored footer.
///
/// A plain tuple would give both children the same resolver (they would
/// overlap), and `split` divides width rather than height. This element probes
/// the footer height once, shrinks the grid area by that amount, and places the
/// footer at the bottom edge so the zeny/sort/cart row stays on the margin even
/// when the window is resized.
struct InventoryContent<G, F> {
    grid: G,
    footer: F,
}

impl<G, F> InventoryContent<G, F> {
    fn new(grid: G, footer: F) -> Self {
        Self { grid, footer }
    }
}

impl<G, F> Element<ClientState> for InventoryContent<G, F>
where
    G: Element<ClientState>,
    F: Element<ClientState>,
{
    type LayoutInfo = (G::LayoutInfo, F::LayoutInfo);

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let area = resolver.push_available_area();
            let text_layouter = resolver.get_text_layouter();
            let fallback_height = area.height.unwrap_or(0.0);

            // Probe the footer with the full area to learn its natural height.
            let mut footer_probe = Resolver::new(area, 0.0, text_layouter);
            let _ = self
                .footer
                .create_layout_info(state, store.child_store(1), &mut footer_probe);
            let footer_height = footer_probe.get_used_height().min(fallback_height);

            let grid_height = (fallback_height - footer_height).max(0.0);
            let grid_area = PartialArea {
                left: area.left,
                top: area.top,
                width: area.width,
                height: Some(grid_height),
            };
            let mut grid_resolver = Resolver::new(grid_area, 0.0, text_layouter);
            let grid = self
                .grid
                .create_layout_info(state, store.child_store(0), &mut grid_resolver);

            let footer_area = PartialArea {
                left: area.left,
                top: area.top + grid_height,
                width: area.width,
                height: Some(footer_height),
            };
            let mut footer_resolver = Resolver::new(footer_area, 0.0, text_layouter);
            let footer = self
                .footer
                .create_layout_info(state, store.child_store(1), &mut footer_resolver);

            resolver.commit_used_height(fallback_height);
            (grid, footer)
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        self.grid.lay_out(state, store.child_store(0), &layout_info.0, layout);
        self.footer.lay_out(state, store.child_store(1), &layout_info.1, layout);
    }
}

/// The grid of item boxes of the selected inventory tab.
///
/// The grid is rebuilt whenever the list of items shown in the selected tab
/// changes. Every item box points to the *real* position in the inventory, so
/// the item identity (inventory index) used by the use/equip/move/drop flows is
/// unchanged.
struct InventoryGrid<A, B> {
    items_path: A,
    settings_path: B,
    /// Positions in the inventory vector that are currently built into the
    /// grid.
    shown_positions: Option<Vec<usize>>,
    /// Square cell edge used by the currently built rows.
    slot_size: f32,
    rows: Vec<ElementBox<ClientState>>,
}

impl<A, B> InventoryGrid<A, B> {
    fn new(items_path: A, settings_path: B) -> Self {
        Self {
            items_path,
            settings_path,
            shown_positions: None,
            slot_size: 32.0,
            rows: Vec::new(),
        }
    }
}

impl<A, B> Element<ClientState> for InventoryGrid<A, B>
where
    A: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
    B: Path<ClientState, InterfaceSettings>,
{
    type LayoutInfo = ();

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            use ro_next_interface::prelude::*;

            let selected_tab = *state.follow(self.settings_path.inventory_tab());
            let items = state.follow(self.items_path);

            // The inventory panel tiles `itemwin_mid.bmp` at its native 32 px
            // cell size. Keep the item boxes on that same grid: cap the cell at
            // 32 px and shrink it only when the grid area is too short for four
            // rows. `InventoryContent` already removed the footer height from
            // this resolver.
            let available = resolver.available_area();
            let available_height = available.height.unwrap_or(INVENTORY_ROWS as f32 * 32.0);
            let slot_size = (available.width / INVENTORY_COLUMNS as f32)
                .min(32.0)
                .min(available_height / INVENTORY_ROWS as f32)
                .max(16.0)
                .floor();
            // Do not let the row splitter distribute extra width across the ten
            // boxes: that turns the cells into rectangles and the icons no
            // longer sit in the painted slots.
            if available.width > slot_size * INVENTORY_COLUMNS as f32 {
                resolver.reduce_available_width(available.width - slot_size * INVENTORY_COLUMNS as f32);
            }

            let mut positions: Vec<usize> = items
                .iter()
                .enumerate()
                .filter(|(_, item)| item_category(item) == selected_tab)
                // Equipped items disappear from the inventory grid and are only
                // shown in the equipment window (classic client behaviour).
                .filter(|(_, item)| !item.is_equipped())
                .map(|(position, _)| position)
                .take(SLOTS_PER_TAB)
                .collect();

            // Display-only sorting: the entries still point at the real
            // inventory positions, so use/equip/move keep working.
            if *state.follow(self.settings_path.inventory_sort()) {
                positions.sort_by_key(|position| (items[*position].item_id.0, *position));
            }

            if self.shown_positions.as_deref() != Some(&positions) || (self.slot_size - slot_size).abs() > f32::EPSILON {
                let shown_positions = positions;
                self.slot_size = slot_size;
                self.rows.clear();

                for row in 0..INVENTORY_ROWS {
                    let items_path = self.items_path;
                    let shown_positions = shown_positions.clone();

                    self.rows.push(ErasedElement::new(split! {
                        gaps: 0.0,
                        children: std::array::from_fn::<_, INVENTORY_COLUMNS, _>(|column| {
                            let slot = row * INVENTORY_COLUMNS + column;
                            // Items beyond the last one of the tab render as empty boxes.
                            let position = shown_positions.get(slot).copied().unwrap_or(usize::MAX);
                            ItemBox::component_new(items_path.index(position), ItemSource::Inventory, slot_size)
                                    .with_plain_style()
                                    .with_context_menu(ItemBoxContextMenu::Inventory)
                        }),
                    }));
                }

                self.shown_positions = Some(shown_positions);
            }

            self.rows
                .iter_mut()
                .enumerate()
                .for_each(|(index, element)| element.create_layout_info(state, store.child_store(index as u64), resolver));
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        _: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        self.rows
            .iter()
            .enumerate()
            .for_each(|(index, element)| element.lay_out(state, store.child_store(index as u64), &(), layout));
    }
}
