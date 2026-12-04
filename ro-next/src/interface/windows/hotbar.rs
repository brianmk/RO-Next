//! Hotbar window: two slim rows of nine large skill slots with the
//! transparency toggle and the bar switch on the right.
//!
//! The 2019 server keeps a hotbar as four tabs with 38 entries each (four rows
//! of nine, then two quick slots). The window draws two visible rows of the
//! active tab; `Ctrl+F12` rotates the visible rows through the four regular
//! rows of the bar and the bar switch swaps the two server bars (tabs 0 and
//! 1). `F12` hides and shows the whole window (handled by the input layer).
//!
//! The window is a fixed-size HUD element: it is opened at the bottom center of
//! the screen (the client positions it, so it stays centered at every
//! resolution and interface scale) and has no title bar, so the rows are as
//! slim as possible. The transparency toggle only removes the window
//! background and chrome; the slot cards, skill icons and the toggles stay
//! opaque.

use ragnarok_packets::HotbarSlot;
use ro_next_components::skill_box;
use ro_next_interface::application::Application;
use ro_next_interface::element::Element;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::event::{ClickHandler, DropHandler, EventQueue};
use ro_next_interface::layout::alignment::{HorizontalAlignment, VerticalAlignment};
use ro_next_interface::layout::area::{Area, PartialArea};
use ro_next_interface::layout::tooltip::TooltipExt;
use ro_next_interface::layout::{MouseButton, Resolver, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::MouseMode;
use ro_next_interface::window::{CustomWindow, Window, WindowTheme};
use rust_state::{ArrayLookupExt, OptionExt, Path, PathExt, Selector, State};

use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::SkillSource;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::state::inventory::InventoryPathExt;
use crate::settings::{InterfaceSettings, InterfaceSettingsPathExt};
use crate::state::hotbar::{HOTBAR_SLOTS_PER_ROW, Hotbar, VISIBLE_HOTBAR_SLOTS};
use crate::state::localization::{LocalizationPathExt, QolTextsPathExt};
use crate::state::skills::{LearnableSkill, LearnedSkill, LearnedSkillPath};
use crate::state::theme::{ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};

/// Size of one hotbar slot in interface pixels.
pub const HOTBAR_SLOT_SIZE: f32 = 52.0;
/// Gap between two slots (also shows the window background, which makes the
/// transparency toggle visible between the opaque slot cards).
pub const HOTBAR_SLOT_GAP: f32 = 1.7;
/// Clickable size of the round transparency toggle in interface pixels.
pub const HOTBAR_TOGGLE_SIZE: f32 = 17.0;
/// Size of the bar switch button (bar 1 / bar 2) in interface pixels.
pub const HOTBAR_BAR_SWITCH_SIZE: f32 = 17.0;
/// Horizontal gap between the slot grid and the right-hand controls.
pub const HOTBAR_CONTROLS_GAP: f32 = 4.0;
/// Small padding around the slot rows, so the window background is visible
/// above and below the cards (and disappears in transparent mode).
pub const HOTBAR_PADDING: f32 = 1.7;

/// Width of one row of slots.
const HOTBAR_ROW_WIDTH: f32 = HOTBAR_SLOTS_PER_ROW as f32 * HOTBAR_SLOT_SIZE + (HOTBAR_SLOTS_PER_ROW - 1) as f32 * HOTBAR_SLOT_GAP;
/// Width of the whole hotbar in interface pixels (two rows plus the controls).
pub const HOTBAR_WINDOW_WIDTH: f32 = HOTBAR_ROW_WIDTH + HOTBAR_CONTROLS_GAP + HOTBAR_TOGGLE_SIZE;
/// Height of the whole hotbar window in interface pixels.
pub const HOTBAR_WINDOW_HEIGHT: f32 = 2.0 * HOTBAR_SLOT_SIZE + HOTBAR_SLOT_GAP + HOTBAR_PADDING * 2.0;
/// Height of the one-row hotbar window (the default). The second row is opt-in
/// through the "Double hotbar" interface setting.
pub const HOTBAR_WINDOW_SINGLE_HEIGHT: f32 = HOTBAR_SLOT_SIZE + HOTBAR_PADDING * 2.0;

pub struct HotbarWindow<A, B, C> {
    skills_path: A,
    learned_skills_path: B,
    hotbar_path: C,
}

impl<A, B, C> HotbarWindow<A, B, C> {
    pub fn new(skills_path: A, learned_skills_path: B, hotbar_path: C) -> Self {
        Self {
            skills_path,
            learned_skills_path,
            hotbar_path,
        }
    }
}

/// Cell resolvers for the hotbar grid.
///
/// Every slot gets a fixed `HOTBAR_SLOT_SIZE` cell. The two right-hand cells
/// are the transparency toggle (top row) and the bar switch (bottom row).
struct HotbarCellResolvers<'a, App: Application> {
    slots_left: f32,
    row_top: f32,
    toggle_left: f32,
    toggle_top: f32,
    switch_left: f32,
    switch_top: f32,
    /// Number of slot rows that are actually visible (1 or 2).
    visible_rows: usize,
    text_layouter: &'a App::TextLayouter,
}

impl<'a, App: Application> Resolvers<'a, App> for HotbarCellResolvers<'a, App> {
    fn for_index(&self, index: usize) -> Resolver<'a, App> {
        let area = match index < VISIBLE_HOTBAR_SLOTS {
            true => {
                let row = index / HOTBAR_SLOTS_PER_ROW;
                let column = index % HOTBAR_SLOTS_PER_ROW;

                if row < self.visible_rows {
                    PartialArea {
                        left: self.slots_left + column as f32 * (HOTBAR_SLOT_SIZE + HOTBAR_SLOT_GAP),
                        top: self.row_top + row as f32 * (HOTBAR_SLOT_SIZE + HOTBAR_SLOT_GAP),
                        width: HOTBAR_SLOT_SIZE,
                        height: Some(HOTBAR_SLOT_SIZE),
                    }
                } else {
                    // Hidden second row in the one-bar layout: keep the slot
                    // element alive but give it no pixels or hit area.
                    PartialArea {
                        left: self.slots_left,
                        top: self.row_top,
                        width: 0.0,
                        height: Some(0.0),
                    }
                }
            }
            false if index == VISIBLE_HOTBAR_SLOTS => PartialArea {
                left: self.toggle_left,
                top: self.toggle_top,
                width: HOTBAR_TOGGLE_SIZE,
                height: Some(HOTBAR_TOGGLE_SIZE),
            },
            false => {
                if self.visible_rows > 1 {
                    PartialArea {
                        left: self.switch_left,
                        top: self.switch_top,
                        width: HOTBAR_BAR_SWITCH_SIZE,
                        height: Some(HOTBAR_BAR_SWITCH_SIZE),
                    }
                } else {
                    PartialArea {
                        left: self.switch_left,
                        top: self.switch_top,
                        width: 0.0,
                        height: Some(0.0),
                    }
                }
            }
        };

        Resolver::new(area, 0.0, self.text_layouter)
    }

    fn give_back(&mut self, _: Resolver<'a, App>) {}
}

/// Item layer drawn on top of the skill slot of the same cell.
///
/// The hotbar state keeps item hotkeys (consumables); the skill box only draws
/// skills, so this overlay renders the item icon, its stack count and accepts
/// an item dropped from the inventory.
struct HotbarItemSlot {
    slot: HotbarSlot,
    drop_handler: AssignItemToHotbarDrop,
    use_handler: UseHotbarItem,
}

impl HotbarItemSlot {
    fn new(slot: HotbarSlot) -> Self {
        Self {
            slot,
            drop_handler: AssignItemToHotbarDrop { slot },
            use_handler: UseHotbarItem { slot },
        }
    }
}

impl Element<ClientState> for HotbarItemSlot {
    type LayoutInfo = Area;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| resolver.with_height(HOTBAR_SLOT_SIZE))
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        area: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let item = state.follow(client_state().hotbar()).item_in_slot(self.slot);
        let is_hovered = area.check().any_mouse_mode().run(layout);

        if is_hovered {
            layout.set_hovered();
            layout.register_drop_handler(&self.drop_handler);
        }

        let Some(item) = item else {
            return;
        };

        let color_tokens = client_theme().tokens().color();
        let typography = client_theme().tokens().typography();
        let font_small = *state.get(&typography.font_sm());

        let inventory_item = state
            .follow(client_state().inventory().items())
            .iter()
            .find(|inventory_item| inventory_item.item_id == item.item_id);

        if is_hovered {
            layout.add_rectangle(
                *area,
                CornerDiameter::uniform(6.0),
                *state.get(&color_tokens.state_hover()),
                Color::TRANSPARENT,
                ShadowPadding::uniform(0.0),
            );

            if let Some(inventory_item) = inventory_item {
                layout.add_immediate_tooltip(&inventory_item.metadata.tooltip_text);
            }

            layout.register_click_handler(MouseButton::Left, &self.use_handler);
        }

        if let Some(texture) = inventory_item.and_then(|item| item.metadata.texture.as_ref()) {
            let icon_size = 34.0;
            layout.add_texture(
                Area {
                    left: area.left + (area.width - icon_size) / 2.0,
                    top: area.top + (area.height - icon_size) / 2.0,
                    width: icon_size,
                    height: icon_size,
                },
                texture.clone(),
                Color::WHITE,
                true,
            );
        }

        if item.quantity > 1 {
            layout.add_text(
                Area {
                    left: area.left + area.width - 20.0,
                    top: area.top + area.height - 16.0,
                    width: 18.0,
                    height: 14.0,
                },
                &item.quantity.to_string(),
                font_small,
                *state.get(&color_tokens.text_primary()),
                Color::TRANSPARENT,
                HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );
        }
    }
}

/// Dropping an inventory item on a hotbar cell binds it to that slot.
struct AssignItemToHotbarDrop {
    slot: HotbarSlot,
}

impl DropHandler<ClientState> for AssignItemToHotbarDrop {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { item, .. },
        } = mouse_mode
        {
            queue.queue(InputEvent::AssignItemToHotbar {
                slot: self.slot,
                item: item.clone(),
            });
        }
    }
}

/// Clicking a hotbar item uses it, like pressing its F-key.
struct UseHotbarItem {
    slot: HotbarSlot,
}

impl ClickHandler<ClientState> for UseHotbarItem {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::UseSkillInSlot { slot: self.slot });
    }
}

struct HotbarRowsLayoutInfo<Slots, Items, Toggle, Switch> {
    slots: Slots,
    items: Items,
    toggle: Toggle,
    bar_switch: Switch,
}

/// The two skill rows, the transparency toggle and the bar switch.
struct HotbarRows<Slots, Items, Toggle, Switch> {
    slots: Slots,
    items: Items,
    toggle: Toggle,
    bar_switch: Switch,
}

impl<Slots, Items, Toggle, Switch> HotbarRows<Slots, Items, Toggle, Switch> {
    fn new(slots: Slots, items: Items, toggle: Toggle, bar_switch: Switch) -> Self {
        Self {
            slots,
            items,
            toggle,
            bar_switch,
        }
    }
}

impl<Slots, Items, Toggle, Switch> Element<ClientState> for HotbarRows<Slots, Items, Toggle, Switch>
where
    Slots: Element<ClientState>,
    Items: Element<ClientState>,
    Toggle: Element<ClientState>,
    Switch: Element<ClientState>,
{
    type LayoutInfo = HotbarRowsLayoutInfo<Slots::LayoutInfo, Items::LayoutInfo, Toggle::LayoutInfo, Switch::LayoutInfo>;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available_area = resolver.push_available_area();
            let double_hotbar = *state.follow(client_state().interface_settings().double_hotbar());
            let visible_rows = if double_hotbar { 2 } else { 1 };
            let window_height = if double_hotbar {
                HOTBAR_WINDOW_HEIGHT
            } else {
                HOTBAR_WINDOW_SINGLE_HEIGHT
            };
            let row_top = available_area.top + HOTBAR_PADDING;
            let toggle_left = available_area.left + HOTBAR_ROW_WIDTH + HOTBAR_CONTROLS_GAP;
            let toggle_top = row_top + (HOTBAR_SLOT_SIZE - HOTBAR_TOGGLE_SIZE) / 2.0;
            let switch_top = row_top + HOTBAR_SLOT_SIZE + HOTBAR_SLOT_GAP + (HOTBAR_SLOT_SIZE - HOTBAR_BAR_SWITCH_SIZE) / 2.0;

            let mut cell_resolvers = HotbarCellResolvers::<ClientState> {
                slots_left: available_area.left,
                row_top,
                toggle_left,
                toggle_top,
                switch_left: toggle_left,
                switch_top,
                visible_rows,
                text_layouter: resolver.get_text_layouter(),
            };

            let slots = self.slots.create_layout_info(state, store.child_store(0), &mut cell_resolvers);
            // Same cell resolvers: every item overlay sits exactly on its skill
            // slot and is laid out after it, so the item icon wins visually.
            let items = self.items.create_layout_info(state, store.child_store(1), &mut cell_resolvers);

            let toggle_area = PartialArea {
                left: cell_resolvers.toggle_left,
                top: cell_resolvers.toggle_top,
                width: HOTBAR_TOGGLE_SIZE,
                height: Some(HOTBAR_TOGGLE_SIZE),
            };
            let mut toggle_resolver = Resolver::new(toggle_area, 0.0, resolver.get_text_layouter());
            let toggle = self.toggle.create_layout_info(state, store.child_store(2), &mut toggle_resolver);

            let switch_area = PartialArea {
                left: cell_resolvers.switch_left,
                top: cell_resolvers.switch_top,
                width: HOTBAR_BAR_SWITCH_SIZE,
                height: Some(HOTBAR_BAR_SWITCH_SIZE),
            };
            let mut switch_resolver = Resolver::new(switch_area, 0.0, resolver.get_text_layouter());
            let bar_switch = self
                .bar_switch
                .create_layout_info(state, store.child_store(3), &mut switch_resolver);

            resolver.commit_used_height(window_height);

            HotbarRowsLayoutInfo {
                slots,
                items,
                toggle,
                bar_switch,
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
        self.slots.lay_out(state, store.child_store(0), &layout_info.slots, layout);
        self.items.lay_out(state, store.child_store(1), &layout_info.items, layout);
        self.toggle.lay_out(state, store.child_store(2), &layout_info.toggle, layout);
        self.bar_switch
            .lay_out(state, store.child_store(3), &layout_info.bar_switch, layout);
    }
}

/// Click handler for the hotbar transparency toggle.
///
/// Besides toggling the state (which is read every frame, so the change is
/// applied live) the interface settings are saved immediately, so the choice
/// survives crashes like the other interface settings.
struct TransparentHotbarToggle<A, B> {
    value_path: A,
    settings_path: B,
}

impl<A, B> ClickHandler<ClientState> for TransparentHotbarToggle<A, B>
where
    A: Path<ClientState, bool>,
    B: Path<ClientState, InterfaceSettings>,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value_with(self.value_path, |transparent| *transparent = !*transparent);
        state.update_value_with(self.settings_path, |settings| settings.save());
    }
}

/// Click handler for the bar switch (bar 1 / bar 2).
struct HotbarBarSwitchHandler;

impl ClickHandler<ClientState> for HotbarBarSwitchHandler {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::SwitchHotbarBar);
    }
}

/// The bar switch button: shows the number of the active server bar and
/// switches between bar 1 and bar 2.
struct HotbarBarSwitch<A> {
    hotbar_path: A,
    tooltip: String,
}

impl<A> HotbarBarSwitch<A> {
    fn new(hotbar_path: A) -> Self {
        Self {
            hotbar_path,
            tooltip: String::new(),
        }
    }
}

impl<A> Element<ClientState> for HotbarBarSwitch<A>
where
    A: Path<ClientState, Hotbar>,
{
    type LayoutInfo = ro_next_interface::layout::area::Area;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        self.tooltip = state.get(&client_state().localization().qol().hotbar_bar_switch_tooltip()).clone();

        with_single_resolver(resolvers, |resolver| resolver.with_height(HOTBAR_BAR_SWITCH_SIZE))
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        area: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        use ro_next_interface::prelude::*;

        let color_tokens = client_theme().tokens().color();
        let typography = client_theme().tokens().typography();
        let active_tab = state.follow(self.hotbar_path).active_tab();
        let height = area.height.min(area.width);
        let box_area = ro_next_interface::layout::area::Area {
            left: area.left,
            top: area.top,
            width: area.width,
            height,
        };

        layout.add_rectangle(
            box_area,
            CornerDiameter::uniform(5.0),
            *state.get(&color_tokens.surface_raised()),
            *state.get(&color_tokens.border()),
            ShadowPadding::uniform(0.0),
        );

        layout.add_text(
            box_area,
            match active_tab {
                0 => "1",
                _ => "2",
            },
            *state.get(&typography.font_sm()),
            *state.get(&color_tokens.text_overlay()),
            *state.get(&color_tokens.text_overlay_accent()),
            HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
            VerticalAlignment::Center { offset: 0.0 },
            OverflowBehavior::Shrink,
        );

        if box_area.check().run(layout) {
            layout.register_click_handler(ro_next_interface::layout::MouseButton::Left, &HotbarBarSwitchHandler);

            struct HotbarBarSwitchTooltip;
            layout.add_tooltip(&self.tooltip, HotbarBarSwitchTooltip.tooltip_id());
        }
    }
}

/// Height of the hotbar window for the current double-hotbar setting.
fn hotbar_window_height<A>(double_hotbar_path: A) -> impl Selector<ClientState, f32>
where
    A: Path<ClientState, bool> + Copy + 'static,
{
    ro_next_interface::prelude::ComputedSelector::new_default(move |state: &ClientState| {
        if *double_hotbar_path.follow_safe(state) {
            HOTBAR_WINDOW_HEIGHT
        } else {
            HOTBAR_WINDOW_SINGLE_HEIGHT
        }
    })
}

/// Build a selector for a hotbar window value that depends on the "transparent
/// hotbar" setting.
///
/// In transparent mode the window background, border and shadow are replaced by
/// fully transparent values, so only the slot cards, skill icons and the
/// toggles are visible. The normal values are taken from the active theme,
/// which makes this work for the default and the classic theme alike.
fn hotbar_window_value<Theme, Transparent, Value, Select>(
    theme_path: Theme,
    transparent_path: Transparent,
    select: Select,
    transparent_value: Value,
) -> impl Selector<ClientState, Value>
where
    Theme: Path<ClientState, WindowTheme<ClientState>> + Copy + 'static,
    Transparent: Path<ClientState, bool> + Copy + 'static,
    Value: Copy + Default + 'static,
    Select: Fn(&WindowTheme<ClientState>) -> Value + 'static,
{
    ro_next_interface::prelude::ComputedSelector::new_default(move |state: &ClientState| match *transparent_path.follow_safe(state) {
        true => transparent_value,
        false => select(theme_path.follow_safe(state)),
    })
}

impl<A, B, C> CustomWindow<ClientState> for HotbarWindow<A, B, C>
where
    A: Path<ClientState, [Option<LearnableSkill>; VISIBLE_HOTBAR_SLOTS]>,
    B: Path<ClientState, Vec<LearnedSkill>>,
    C: Path<ClientState, Hotbar>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Hotbar)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let settings_path = client_state().interface_settings();
        let transparent_path = settings_path.transparent_hotbar();
        let double_hotbar_path = settings_path.double_hotbar();
        let minimum_height = hotbar_window_height(double_hotbar_path);
        let maximum_height = hotbar_window_height(double_hotbar_path);
        let window_theme_path = client_theme().window();

        let background_color = hotbar_window_value(
            window_theme_path,
            transparent_path,
            |window| window.background_color,
            Color::TRANSPARENT,
        );
        let shadow_color = hotbar_window_value(
            window_theme_path,
            transparent_path,
            |window| window.shadow_color,
            Color::TRANSPARENT,
        );
        let shadow_padding = hotbar_window_value(
            window_theme_path,
            transparent_path,
            |window| window.shadow_padding,
            ShadowPadding::uniform(0.0),
        );
        let corner_diameter = hotbar_window_value(
            window_theme_path,
            transparent_path,
            |window| window.corner_diameter,
            CornerDiameter::uniform(0.0),
        );

        let slots = std::array::from_fn::<_, VISIBLE_HOTBAR_SLOTS, _>(|slot| {
            let learnable_skill_path = self.skills_path.array_index(slot).unwrapped();
            let learned_skill_path = LearnedSkillPath::new(learnable_skill_path, self.learned_skills_path);

            skill_box! {
                learnable_skill_path,
                learned_skill_path,
                source: SkillSource::Hotbar { slot: HotbarSlot(slot as u16) },
                size: HOTBAR_SLOT_SIZE,
                // The official client only shows the skill icon in the hotbar;
                // the level text belongs to the skill tree.
                show_level: false,
            }
        });

        let item_slots = std::array::from_fn::<_, VISIBLE_HOTBAR_SLOTS, _>(|slot| {
            HotbarItemSlot::new(HotbarSlot(slot as u16))
        });

        let transparency_toggle = round_toggle! {
            tooltip: client_state().localization().hotbar_transparency_button_tooltip(),
            state: transparent_path,
            event: TransparentHotbarToggle {
                value_path: transparent_path,
                settings_path,
            },
            size: 14.0,
            hit_size: HOTBAR_TOGGLE_SIZE,
            alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
            shadow_color: Color::TRANSPARENT,
            shadow_padding: ShadowPadding::uniform(0.0),
        };

        let bar_switch = HotbarBarSwitch::new(self.hotbar_path);

        window! {
            title: client_state().localization().hotbar_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            // Slim HUD element: no title bar, no window padding, only the rows.
            title_height: 0.0,
            title_gap: 0.0,
            gaps: 0.0,
            background_color: background_color,
            shadow_color: shadow_color,
            shadow_padding: shadow_padding,
            border: 0.0,
            corner_diameter: corner_diameter,
            // The frame is color based so that the transparent mode works in
            // every theme and the background can be hidden without hiding the
            // opaque slot cards.
            skinned: false,
            closable: false,
            resizable: false,
            minimum_width: HOTBAR_WINDOW_WIDTH,
            maximum_width: HOTBAR_WINDOW_WIDTH,
            minimum_height: minimum_height,
            maximum_height: maximum_height,
            elements: (
                HotbarRows::new(slots, item_slots, transparency_toggle, bar_switch),
            ),
        }
    }
}
