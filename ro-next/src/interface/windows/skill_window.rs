//! Skill tree window, rebuilt as an exact copy of the RO Classic Plus
//! `SkillListV2` screen (620 px wide).
//!
//! The source is a grid of 80 × 112 skill cells (7 per row) with a slot at the
//! top, the skill name underneath and a level overlay; the panel header carries
//! a `+` button and the available points, and the titlebar carries the
//! "Hover tips" switch, the list-view toggle and close.
//!
//! Data comes from `skill_tree().layout()` (tabs and per-cell
//! `LearnableSkill`s) and `skill_tree().skills()` (learned levels).
//!
//! Approximations: skill icons are colour blocks (the sprite sheet is not
//! painted yet), hover tips only highlight the cell, and the list view is a
//! compact row list.

use std::cell::{Cell, RefCell};

use ragnarok_packets::SkillType;
use ragnarok_packets::SkillId;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{ManuallyAssertExt, State};

use crate::graphics::Color;
use crate::renderer::LayoutExt;
use crate::input::InputEvent;
use crate::interface::painter;
use crate::interface::windows::{SkillTreeWindowStatePathExt, WindowClass};
use crate::loaders::FontSize;
use crate::SkillTreePathExt;
use crate::state::skills::{LearnableSkill, LearnedSkill, SkillTabLayout, SkillTreeLayout};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::PlayerPathExt;

const WIDTH: f32 = 620.0;
const TITLE_HEIGHT: f32 = 48.0;
const TABS_HEIGHT: f32 = 34.0;
const CELL_WIDTH: f32 = 80.0;
const CELL_HEIGHT: f32 = 112.0;
const CELL_GAP_X: f32 = 4.0;
const ROW_GAP: f32 = 10.0;
const COLUMNS: usize = 7;
const FOOTER_HEIGHT: f32 = 44.0;

const BG: Color = Color::rgb_u8(26, 31, 40);
const RAISED: Color = Color::rgb_u8(31, 37, 48);
const SUNKEN: Color = Color::rgb_u8(16, 21, 29);
const BORDER: Color = Color::rgba_u8(120, 165, 220, 70);
const BORDER_BRIGHT: Color = Color::rgba_u8(120, 165, 220, 140);
const TEXT: Color = Color::rgb_u8(244, 246, 250);
const DIM: Color = Color::rgb_u8(180, 189, 208);
const FAINT: Color = Color::rgb_u8(94, 103, 122);
const ACCENT: Color = Color::rgb_u8(142, 197, 255);
const GOLD: Color = Color::rgb_u8(232, 180, 76);
const GOOD: Color = Color::rgb_u8(111, 207, 133);

const F_SM: FontSize = FontSize(9.0);
const F_CAPTION: FontSize = FontSize(10.0);
const F_BODY: FontSize = FontSize(11.0);
const F_NAME: FontSize = FontSize(12.0);
const F_TITLE: FontSize = FontSize(13.0);

/// Height of the panel for `rows` rows of cells.
pub fn height_for_rows(rows: usize) -> f32 {
    (TITLE_HEIGHT + TABS_HEIGHT + 16.0 + 40.0 + rows.max(1) as f32 * (CELL_HEIGHT + ROW_GAP) + FOOTER_HEIGHT + 14.0)
        .clamp(240.0, 700.0)
}

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Tab(usize),
    Select(SkillId),
    Raise,
    RaiseSkill(SkillId),
    Apply,
    Reset,
    ToggleList,
    ToggleTips,
    Close,
}

pub struct SkillTreeWindow {
    height: f32,
    class_tabs: Vec<String>,
}

impl SkillTreeWindow {
    pub fn new(rows: usize, class_tabs: Vec<String>) -> Self {
        Self {
            height: height_for_rows(rows),
            class_tabs,
        }
    }
}

struct SkillPanel {
    height: f32,
    class_tabs: Vec<String>,
    hovered: RefCell<Option<Action>>,
    tab: Cell<usize>,
    selected: Cell<Option<SkillId>>,
    list_view: Cell<bool>,
    hover_tips: Cell<bool>,
}

impl SkillPanel {
    fn new(height: f32, class_tabs: Vec<String>) -> Self {
        Self {
            height,
            class_tabs,
            hovered: RefCell::new(None),
            tab: Cell::new(0),
            selected: Cell::new(None),
            list_view: Cell::new(false),
            hover_tips: Cell::new(true),
        }
    }
}

impl ClickHandler<ClientState> for SkillPanel {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };

        match action {
            Action::Tab(index) => self.tab.set(index),
            Action::Select(skill_id) => self.selected.set(Some(skill_id)),
            Action::Raise => {
                if let Some(skill_id) = self.selected.get() {
                    queue.queue(InputEvent::DistributePointsForSkill { skill_id });
                }
            }
            Action::RaiseSkill(skill_id) => queue.queue(InputEvent::DistributePointsForSkill { skill_id }),
            Action::Apply => {
                let pending = state
                    .follow(client_state().skill_tree_window().pending_skill_points())
                    .clone();

                if !pending.is_empty() {
                    queue.queue(InputEvent::LevelUpSkills { skill_ids: pending });
                }
            }
            Action::Reset => queue.queue(InputEvent::ResetSkillPoints),
            Action::ToggleList => self.list_view.set(!self.list_view.get()),
            Action::ToggleTips => self.hover_tips.set(!self.hover_tips.get()),
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::SkillTree }),
            Action::Close => queue.queue(InputEvent::ToggleSkillTreeWindow),
        }
    }
}

impl Element<ClientState> for SkillPanel {
    type LayoutInfo = Area;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| resolver.with_height(self.height))
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        area: &'a Area,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        self.paint(state, area, layout);
    }
}

impl SkillPanel {
    fn paint<'a>(&'a self, state: &'a State<ClientState>, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        self.hovered.replace(None);

        let layout_data: &SkillTreeLayout = state.follow(client_state().skill_tree().layout());
        let learned = state.follow(client_state().skill_tree().skills());
        let points = state
            .try_follow_any(crate::state::this_player().manually_asserted().skill_points())
            .copied()
            .unwrap_or(0);
        let pending: &[SkillId] = state.follow(client_state().skill_tree_window().pending_skill_points());
        let open_points = (points as usize).saturating_sub(pending.len());

        let x = area.left;
        let y = area.top;

        // Dragging: painted windows have no framework title area, so the
        // painted title bar starts the window move itself. Buttons painted
        // below overwrite this action when they are hovered.
        let drag_area = Area {
            left: x,
            top: y,
            width: WIDTH,
            height: 48.0,
        };
        if painter::hovered(drag_area, layout) {
            self.hovered.replace(Some(Action::Drag));
        }

        painter::frame(layout, x, y, WIDTH, self.height, 10.0, BG, BORDER_BRIGHT);

        // --- titlebar -----------------------------------------------------
        painter::rect(layout, x + 1.0, y + 1.0, WIDTH - 2.0, TITLE_HEIGHT - 1.0, 9.0, RAISED);
        painter::rect(layout, x + 1.0, y + 28.0, WIDTH - 2.0, 19.0, 0.0, RAISED);
        painter::divider(layout, x + 1.0, y + TITLE_HEIGHT, WIDTH - 2.0, BORDER);

        painter::t(layout, x + 14.0, y + 10.0, 260.0, 28.0, "Skill Tree", F_TITLE, TEXT);

        // Hover tips switch.
        let tips_rect = Area {
            left: x + WIDTH - 214.0,
            top: y + 13.0,
            width: 100.0,
            height: 22.0,
        };
        let tips_hover = painter::hovered(tips_rect, layout);

        painter::t(
            layout,
            tips_rect.left,
            tips_rect.top,
            tips_rect.width - 34.0,
            tips_rect.height,
            "Hover tips",
            F_SM,
            if tips_hover { DIM } else { FAINT },
        );
        framed_switch(layout, tips_rect.left + 66.0, tips_rect.top + 3.0, self.hover_tips.get(), ACCENT);

        if tips_hover {
            self.hovered.replace(Some(Action::ToggleTips));
        }

        // List toggle.
        let list_rect = Area {
            left: x + WIDTH - 104.0,
            top: y + 13.0,
            width: 26.0,
            height: 24.0,
        };
        let list_hover = painter::hovered(list_rect, layout);
        painter::frame(
            layout,
            list_rect.left,
            list_rect.top,
            list_rect.width,
            list_rect.height,
            5.0,
            if self.list_view.get() { RAISED } else { SUNKEN },
            if self.list_view.get() { ACCENT } else if list_hover { ACCENT } else { BORDER },
        );
        painter::tc(
            layout,
            list_rect.left,
            list_rect.top,
            list_rect.width,
            list_rect.height,
            "≡",
            F_BODY,
            if self.list_view.get() { ACCENT } else { DIM },
        );
        if list_hover {
            self.hovered.replace(Some(Action::ToggleList));
        }

        // Close.
        let close_rect = Area {
            left: x + WIDTH - 70.0,
            top: y + 13.0,
            width: 24.0,
            height: 24.0,
        };
        let close_hover = painter::hovered(close_rect, layout);
        painter::frame(
            layout,
            close_rect.left,
            close_rect.top,
            close_rect.width,
            close_rect.height,
            5.0,
            if close_hover { RAISED } else { SUNKEN },
            if close_hover { ACCENT } else { BORDER },
        );
        painter::tc(
            layout,
            close_rect.left,
            close_rect.top,
            close_rect.width,
            close_rect.height,
            "x",
            F_CAPTION,
            DIM,
        );
        if close_hover {
            self.hovered.replace(Some(Action::Close));
        }

        // --- tabs ---------------------------------------------------------
        let tab_count = layout_data.tabs.len().max(1);
        let selected_tab = self.tab.get().min(tab_count - 1);
        let mut tab_x = x + 12.0;

        for index in 0..tab_count {
            let rect = Area {
                left: tab_x,
                top: y + TITLE_HEIGHT + 8.0,
                width: 92.0,
                height: 26.0,
            };
            let hover = painter::hovered(rect, layout);
            let active = index == selected_tab;

            if active {
                painter::rect(layout, rect.left, rect.top, rect.width, rect.height, 5.0, RAISED);
                painter::rect(layout, rect.left, rect.top, rect.width, 2.0, 0.0, ACCENT);
            }

            let fallback = layout_data
                .tabs
                .get(index)
                .map(|tab| tab.name.as_str())
                .unwrap_or("Skills");
            // Classic Plus labels the tabs with the class names of the job
            // chain (Novice, Swordsman, Knight, ...), the client Lua only has
            // "First/Second/Third".
            let name = match index {
                0 => "Novice",
                _ => self.class_tabs.get(index - 1).map(String::as_str).unwrap_or(fallback),
            };

            painter::tc(
                layout,
                rect.left,
                rect.top,
                rect.width,
                rect.height,
                name,
                F_BODY,
                if active { TEXT } else if hover { DIM } else { FAINT },
            );

            if !active && hover {
                self.hovered.replace(Some(Action::Tab(index)));
            }

            tab_x += 96.0;
        }

        // --- panel --------------------------------------------------------
        let panel_top = y + TITLE_HEIGHT + TABS_HEIGHT + 12.0;
        painter::rect(
            layout,
            x + 10.0,
            panel_top,
            WIDTH - 20.0,
            self.height - (panel_top - y) - 12.0,
            6.0,
            SUNKEN,
        );

        // `+` button and points.
        let plus_rect = Area {
            left: x + 18.0,
            top: panel_top + 8.0,
            width: 26.0,
            height: 24.0,
        };
        let plus_hover = painter::hovered(plus_rect, layout);
        painter::frame(
            layout,
            plus_rect.left,
            plus_rect.top,
            plus_rect.width,
            plus_rect.height,
            13.0,
            if plus_hover { RAISED } else { BG },
            if self.selected.get().is_some() { BORDER_BRIGHT } else { BORDER },
        );
        painter::tc(
            layout,
            plus_rect.left,
            plus_rect.top,
            plus_rect.width,
            plus_rect.height,
            "+",
            F_NAME,
            if self.selected.get().is_some() { ACCENT } else { FAINT },
        );
        if plus_hover {
            self.hovered.replace(Some(Action::Raise));
        }

        painter::tr(
            layout,
            x + 10.0,
            panel_top + 8.0,
            WIDTH - 70.0,
            24.0,
            &format!("Skill points {points}"),
            F_CAPTION,
            DIM,
        );

        let Some(tab) = layout_data.tabs.get(selected_tab) else {
            self.finish(layout, area);
            return;
        };

        let grid_top = panel_top + 40.0;
        let content_bottom = y + self.height - FOOTER_HEIGHT - 6.0;

        if self.list_view.get() {
            self.paint_list(layout, tab, learned, pending, x + 22.0, grid_top, content_bottom);
        } else {
            self.paint_grid(layout, tab, learned, pending, x + 20.0, grid_top, content_bottom);
        }

        self.paint_footer(layout, x, y, open_points, pending.is_empty());

        self.finish(layout, area);
    }

    fn paint_footer<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        x: f32,
        y: f32,
        open_points: usize,
        pending_empty: bool,
    ) {
        let footer_top = y + self.height - FOOTER_HEIGHT;
        painter::divider(layout, x + 20.0, footer_top, WIDTH - 40.0, BORDER);

        painter::t(layout, x + 24.0, footer_top + 12.0, 120.0, 18.0, "SKILL POINTS", F_SM, FAINT);
        painter::t(
            layout,
            x + 132.0,
            footer_top + 8.0,
            60.0,
            22.0,
            &open_points.to_string(),
            F_NAME,
            ACCENT,
        );

        let reset_rect = Area {
            left: x + WIDTH - 196.0,
            top: footer_top + 8.0,
            width: 74.0,
            height: 28.0,
        };
        let reset_hover = painter::hovered(reset_rect, layout);
        painter::frame(
            layout,
            reset_rect.left,
            reset_rect.top,
            reset_rect.width,
            reset_rect.height,
            7.0,
            if reset_hover && !pending_empty { RAISED } else { SUNKEN },
            if reset_hover { ACCENT } else { BORDER },
        );
        painter::tc(
            layout,
            reset_rect.left,
            reset_rect.top,
            reset_rect.width,
            reset_rect.height,
            "Reset",
            F_CAPTION,
            match (pending_empty, reset_hover) {
                (true, _) => FAINT,
                (false, true) => ACCENT,
                (false, false) => DIM,
            },
        );
        if reset_hover {
            self.hovered.replace(Some(Action::Reset));
        }

        let apply_rect = Area {
            left: x + WIDTH - 112.0,
            top: footer_top + 8.0,
            width: 84.0,
            height: 28.0,
        };
        let apply_hover = painter::hovered(apply_rect, layout);
        painter::frame(
            layout,
            apply_rect.left,
            apply_rect.top,
            apply_rect.width,
            apply_rect.height,
            7.0,
            if apply_hover && !pending_empty { ACCENT } else if pending_empty { SUNKEN } else { RAISED },
            if apply_hover { ACCENT } else if pending_empty { BORDER } else { BORDER_BRIGHT },
        );
        painter::tc(
            layout,
            apply_rect.left,
            apply_rect.top,
            apply_rect.width,
            apply_rect.height,
            "Apply",
            F_CAPTION,
            match (pending_empty, apply_hover) {
                (true, _) => FAINT,
                (false, true) => DIM,
                (false, false) => ACCENT,
            },
        );
        if apply_hover {
            self.hovered.replace(Some(Action::Apply));
        }
    }

    fn paint_grid<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        tab: &'a SkillTabLayout,
        learned: &'a [LearnedSkill],
        pending: &'a [SkillId],
        origin_left: f32,
        grid_top: f32,
        bottom: f32,
    ) {
        let mut tooltip: Option<(&LearnableSkill, Option<&LearnedSkill>, f32, f32)> = None;

        let mut entries: Vec<_> = tab.skills.iter().collect();
        entries.sort_by_key(|(slot, _)| **slot);

        for (order, (_, skill)) in entries.into_iter().enumerate() {
            let row = order / COLUMNS;
            let column = order % COLUMNS;
            let cell_x = origin_left + column as f32 * (CELL_WIDTH + CELL_GAP_X);
            let cell_y = grid_top + row as f32 * (CELL_HEIGHT + ROW_GAP);

            if cell_y + CELL_HEIGHT > bottom {
                continue;
            }

            let learned_level = learned
                .iter()
                .find(|learned| learned.skill_id == skill.skill_id)
                .map(|learned| learned.skill_level.0)
                .unwrap_or(0);
            let pending_count = pending.iter().filter(|pending| **pending == skill.skill_id).count() as u16;
            let level = learned_level.saturating_add(pending_count);

            let rect = Area {
                left: cell_x,
                top: cell_y,
                width: CELL_WIDTH,
                height: CELL_HEIGHT,
            };
            let hover = painter::hovered(rect, layout);
            let selected = self.selected.get() == Some(skill.skill_id);

            if selected {
                painter::rect(layout, cell_x - 1.0, cell_y - 1.0, CELL_WIDTH + 2.0, CELL_HEIGHT + 2.0, 6.0, ACCENT);
            } else if hover {
                painter::rect(layout, cell_x - 1.0, cell_y - 1.0, CELL_WIDTH + 2.0, CELL_HEIGHT + 2.0, 6.0, BORDER_BRIGHT);
            }

            painter::rect(layout, cell_x, cell_y, CELL_WIDTH, CELL_HEIGHT, 5.0, BG);

            // Icon placeholder: a 48 px block tinted from the skill id.
            let tint = match skill.skill_id.0 % 4 {
                0 => Color::rgba_u8(142, 197, 255, 40),
                1 => Color::rgba_u8(232, 180, 76, 40),
                2 => Color::rgba_u8(111, 207, 133, 40),
                _ => Color::rgba_u8(196, 140, 255, 40),
            };
            painter::frame(
                layout,
                cell_x + 16.0,
                cell_y + 6.0,
                48.0,
                48.0,
                6.0,
                tint,
                BORDER,
            );
            let slot_area = Area {
                left: cell_x + 16.0,
                top: cell_y + 6.0,
                width: 48.0,
                height: 48.0,
            };

            if let (Some(actions), Some(sprite)) = (&skill.actions, &skill.sprite) {
                // Icons do not all share one size; the ACT frame clips can be
                // larger than the texture, so fit against the largest frame.
                let mut maximum_dimension = 1.0f32;

                for action in &actions.actions {
                    for motion in &action.motions {
                        for sprite_clip in &motion.sprite_clips {
                            let dimensions = sprite_clip
                                .size
                                .map(|size| (size.x as f32, size.y as f32))
                                .or_else(|| {
                                    sprite.textures.get(sprite_clip.sprite_number as usize).map(|texture| {
                                        let size = texture.get_size();
                                        (size.width as f32, size.height as f32)
                                    })
                                })
                                .unwrap_or((1.0, 1.0));

                            maximum_dimension = maximum_dimension.max(dimensions.0).max(dimensions.1);
                        }
                    }
                }

                let scale = slot_area.width.min(slot_area.height) / maximum_dimension;
                layout.add_sprite(slot_area, actions, sprite, &skill.animation_state, Color::WHITE, scale);
            }

            // Level badge in the slot corner: dark backing so it stays
            // readable on top of the skill sprite.
            painter::rect(layout, cell_x + 42.0, cell_y + 42.0, 22.0, 13.0, 3.0, Color::rgba_u8(10, 14, 20, 200));
            painter::tc(
                layout,
                cell_x + 42.0,
                cell_y + 42.0,
                22.0,
                13.0,
                &format!("{level}/{}", skill.maximum_level.0),
                F_SM,
                match (pending_count > 0, level > 0) {
                    (true, _) => GOLD,
                    (false, true) => GOLD,
                    (false, false) => FAINT,
                },
            );

            // Pending increase, the same "+n" badge the reference shows.
            if pending_count > 0 {
                painter::rect(layout, cell_x + 64.0, cell_y + 8.0, 14.0, 13.0, 4.0, Color::rgba_u8(232, 180, 76, 60));
                painter::tc(
                    layout,
                    cell_x + 64.0,
                    cell_y + 8.0,
                    14.0,
                    13.0,
                    &format!("+{pending_count}"),
                    F_SM,
                    GOLD,
                );
            }

            painter::paragraph(
                layout,
                Area {
                    left: cell_x + 4.0,
                    top: cell_y + 58.0,
                    width: CELL_WIDTH - 8.0,
                    height: 50.0,
                },
                &skill.skill_name,
                F_SM,
                if level > 0 { TEXT } else { DIM },
            );

            if hover {
                self.hovered.replace(Some(Action::Select(skill.skill_id)));
                tooltip = Some((
                    skill,
                    learned.iter().find(|learned| learned.skill_id == skill.skill_id),
                    cell_x,
                    cell_y,
                ));
            }
            if hover || selected {
                // Small round "+" on the card raises this skill directly.
                let raise_rect = Area {
                    left: cell_x + CELL_WIDTH - 18.0,
                    top: cell_y + 4.0,
                    width: 14.0,
                    height: 14.0,
                };
                let raise_hover = painter::hovered(raise_rect, layout);

                painter::rect(
                    layout,
                    raise_rect.left,
                    raise_rect.top,
                    raise_rect.width,
                    raise_rect.height,
                    7.0,
                    if raise_hover { ACCENT } else { RAISED },
                );
                painter::tc(
                    layout,
                    raise_rect.left,
                    raise_rect.top,
                    raise_rect.width,
                    raise_rect.height,
                    "+",
                    F_SM,
                    if raise_hover { BG } else { ACCENT },
                );

                if raise_hover {
                    self.hovered.replace(Some(Action::RaiseSkill(skill.skill_id)));
                }
            }

        }

        if self.hover_tips.get()
            && let Some((skill, learned, cell_x, cell_y)) = tooltip
        {
            layout.with_layer(|layout| {
                self.paint_tooltip(layout, skill, learned, cell_x, cell_y, origin_left - 20.0);
            });
        }
    }

    fn paint_tooltip<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        skill: &'a LearnableSkill,
        learned: Option<&'a LearnedSkill>,
        anchor_x: f32,
        anchor_y: f32,
        window_left: f32,
    ) {
        const TOOLTIP_WIDTH: f32 = 208.0;

        let level = learned.map(|learned| learned.skill_level.0).unwrap_or(0);
        let type_label = match learned.map(|learned| learned.skill_type) {
            Some(SkillType::Passive) => "Passive",
            Some(SkillType::Attack) => "Attack",
            Some(SkillType::Ground) => "Ground",
            Some(SkillType::SelfCast) => "Self-cast",
            Some(SkillType::Support) => "Support",
            Some(SkillType::Trap) => "Trap",
            None => "—",
        };

        let mut lines = vec![
            format!("Level {level}/{}", skill.maximum_level.0),
            format!("Type: {type_label}"),
        ];

        if let Some(learned) = learned {
            lines.push(format!("SP: {}   Range: {}", learned.spell_point_cost, learned.attack_range.0));
        } else {
            lines.push("Not learned".to_owned());
        }

        let height = 30.0 + lines.len() as f32 * 13.0 + 6.0;
        let window_right = window_left + WIDTH - 6.0;
        let mut x = anchor_x + CELL_WIDTH + 6.0;

        if x + TOOLTIP_WIDTH > window_right {
            x = anchor_x - TOOLTIP_WIDTH - 6.0;
        }

        let x = x.max(window_left + 6.0);
        let y = anchor_y.max(56.0).min(600.0 - height);

        painter::frame(layout, x, y, TOOLTIP_WIDTH, height, 6.0, SUNKEN, BORDER_BRIGHT);
        painter::t(layout, x + 8.0, y + 5.0, TOOLTIP_WIDTH - 16.0, 18.0, &skill.skill_name, F_NAME, TEXT);
        painter::divider(layout, x + 8.0, y + 24.0, TOOLTIP_WIDTH - 16.0, BORDER);

        let mut line_y = y + 28.0;

        for line in lines {
            painter::t(layout, x + 8.0, line_y, TOOLTIP_WIDTH - 16.0, 13.0, &line, F_SM, DIM);
            line_y += 13.0;
        }
    }

    fn paint_list<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        tab: &SkillTabLayout,
        learned: &[LearnedSkill],
        pending: &[SkillId],
        origin_left: f32,
        grid_top: f32,
        bottom: f32,
    ) {
        let left = origin_left;
        let mut row_y = grid_top;
        let mut tooltip: Option<(&LearnableSkill, Option<&LearnedSkill>, f32, f32)> = None;
        let mut entries: Vec<_> = tab.skills.iter().collect();
        entries.sort_by_key(|(index, _)| **index);

        for (_, skill) in entries {
            let learned_level = learned
                .iter()
                .find(|learned| learned.skill_id == skill.skill_id)
                .map(|learned| learned.skill_level.0)
                .unwrap_or(0);
            let pending_count = pending.iter().filter(|pending| **pending == skill.skill_id).count() as u16;
            let level = learned_level.saturating_add(pending_count);

            if row_y + 22.0 > bottom {
                break;
            }

            let rect = Area {
                left,
                top: row_y,
                width: WIDTH - 50.0,
                height: 22.0,
            };
            let hover = painter::hovered(rect, layout);
            let selected = self.selected.get() == Some(skill.skill_id);

            painter::rect(
                layout,
                rect.left,
                rect.top,
                rect.width,
                rect.height,
                4.0,
                if selected { RAISED } else if hover { BG } else { SUNKEN },
            );
            painter::t(layout, rect.left + 8.0, rect.top, 340.0, rect.height, &skill.skill_name, F_BODY, TEXT);
            painter::tr(
                layout,
                rect.left,
                rect.top,
                rect.width - 90.0,
                rect.height,
                &format!("{level}/{}", skill.maximum_level.0),
                F_SM,
                if pending_count > 0 || level > 0 { GOLD } else { FAINT },
            );
            if hover {
                self.hovered.replace(Some(Action::Select(skill.skill_id)));
            }

            row_y += 24.0;
        }
    }

    fn finish<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, area: &Area) {
        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);
        }
    }
}

/// Classic Plus class names for the skill tree tabs of a job.
///
/// The client data names the tabs "First"/"Second"/"Third"; the reference UI
/// labels them with the class progression instead (Novice, Swordsman, Knight).
pub(crate) fn class_tab_names(job_aegis: &str) -> Vec<String> {
    let name = job_aegis.to_uppercase();

    let matches = |keys: &[&str]| keys.iter().any(|key| name.contains(key));
    let names: &[&str] = if matches(&[
        "SWORDMAN",
        "KNIGHT",
        "CRUSADER",
        "PALADIN",
        "LORD_KNIGHT",
        "RUNE_KNIGHT",
        "ROYAL_GUARD",
    ]) {
        &["Swordsman", "Knight", "Lord Knight"]
    } else if matches(&[
        "MAGICIAN",
        "WIZARD",
        "SAGE",
        "PROFESSOR",
        "HIGH_WIZARD",
        "ARCH_MAGE",
        "WARLOCK",
        "SORCERER",
    ]) {
        &["Magician", "Wizard", "High Wizard"]
    } else if matches(&["ARCHER", "HUNTER", "BARD", "DANCER", "SNIPER", "MINSTREL", "GYPSY", "RANGER", "MAESTRO", "TROUBADOUR"]) {
        &["Archer", "Hunter", "Sniper"]
    } else if matches(&["ACOLYTE", "PRIEST", "MONK", "CHAMPION", "ARCH_BISHOP", "SURA"]) {
        &["Acolyte", "Priest", "Arch Bishop"]
    } else if matches(&["MERCHANT", "BLACKSMITH", "ALCHEMIST", "WHITESMITH", "CREATOR", "MECHANIC", "GENETIC"]) {
        &["Merchant", "Blacksmith", "Whitesmith"]
    } else if matches(&["THIEF", "ASSASSIN", "ROGUE", "STALKER", "GUILLOTINE_CROSS", "SHADOW_CHASER"]) {
        &["Thief", "Assassin", "Assassin Cross"]
    } else {
        &[]
    };

    names.iter().map(|name| (*name).to_owned()).collect()
}

fn framed_switch(layout: &mut WindowLayout<'_, ClientState>, x: f32, y: f32, on: bool, accent: Color) {
    painter::frame(layout, x, y, 26.0, 14.0, 7.0, if on { accent } else { SUNKEN }, BORDER);
    painter::rect(layout, x + if on { 14.0 } else { 3.0 }, y + 2.0, 10.0, 10.0, 5.0, if on { BG } else { FAINT });
}

impl CustomWindow<ClientState> for SkillTreeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::SkillTree)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let height = self.height;

        window! {
            title: "Skill Tree",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            resizable: false,
            skinned: false,
            title_height: 0.0,
            minimum_width: WIDTH,
            maximum_width: WIDTH,
            minimum_height: height,
            maximum_height: height,
            elements: (SkillPanel::new(height, self.class_tabs),),
        }
    }
}
