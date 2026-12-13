//! Status window, rebuilt as an exact copy of the RO Classic Plus
//! `WinStatsCustom` screen (700 px wide).
//!
//! The source screen is a two-column panel: the six attributes with their
//! total, next-point cost and `+` button on the left, a combat summary on the
//! right, a points row and a pending-change bar at the bottom. This window
//! paints that layout itself (see `interface::painter`) so the geometry matches
//! the source; the `+` buttons keep the normal `InputEvent::StatUp` path and
//! the Details toggle hides the combat column like the source does.
//!
//! Approximations: the source's SVG radar chart is drawn as six labelled dots
//! (the renderer has no line/polygon primitive), and the pending Save/Reset
//! buttons are painted disabled until a pending-points buffer exists.

use std::cell::{Cell, RefCell};

use ragnarok_packets::StatUpType;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::painter;
use crate::interface::windows::WindowClass;
use crate::loaders::FontSize;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;
use crate::world::Player;

// Source palette (#1a1f28 base, #1f2530 raised, #8ec5ff accent, #e8b64c
// gold). Literal on purpose: this window is an exact copy of the Classic Plus
// screen and must not inherit the player's theme colours.
const BG: Color = Color::rgb_u8(26, 31, 40);
const RAISED: Color = Color::rgb_u8(31, 37, 48);
const SUNKEN: Color = Color::rgb_u8(16, 21, 29);
const BORDER: Color = Color::rgba_u8(120, 165, 220, 70);
const TEXT: Color = Color::rgb_u8(244, 246, 250);
const DIM: Color = Color::rgb_u8(180, 189, 208);
const FAINT: Color = Color::rgb_u8(94, 103, 122);
const ACCENT: Color = Color::rgb_u8(142, 197, 255);
const GOLD: Color = Color::rgb_u8(232, 180, 76);

const F_SM: FontSize = FontSize(10.0);
const F_CAPTION: FontSize = FontSize(11.0);
const F_BODY: FontSize = FontSize(12.0);
const F_LG: FontSize = FontSize(14.0);

const WIDTH: f32 = 700.0;
/// Width with the combat column hidden (the source drops it too).
const COLLAPSED_WIDTH: f32 = 420.0;
const HEIGHT: f32 = 500.0;

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Stat(Stat),
    ToggleDetails,
    Close,
}

#[derive(Clone, Copy)]
enum Stat {
    Strength,
    Agility,
    Vitality,
    Intelligence,
    Dexterity,
    Luck,
}

impl Stat {
    fn stat_up_type(self) -> StatUpType {
        match self {
            Self::Strength => StatUpType::Strength { amount: 1 },
            Self::Agility => StatUpType::Agility { amount: 1 },
            Self::Vitality => StatUpType::Vitality { amount: 1 },
            Self::Intelligence => StatUpType::Intelligence { amount: 1 },
            Self::Dexterity => StatUpType::Dexterity { amount: 1 },
            Self::Luck => StatUpType::Luck { amount: 1 },
        }
    }
}


/// Values the panel paints. Built from the live `Player`; the login-screen
/// demo (`RO_STATS_DEMO`) has no character yet, so it uses zeros instead of
/// panicking on a missing state.
struct StatsData {
    points: u32,
    rows: [(Stat, &'static str, i32, i32, u8); 6],
    atk: String,
    matk: String,
    hit: String,
    crit: String,
    range: String,
    def: String,
    mdef: String,
    flee: String,
    aspd: String,
    speed: String,
}

impl StatsData {
    fn empty() -> Self {
        Self {
            points: 0,
            rows: [
                (Stat::Strength, "Str", 1, 0, 0),
                (Stat::Agility, "Agi", 1, 0, 0),
                (Stat::Vitality, "Vit", 1, 0, 0),
                (Stat::Intelligence, "Int", 1, 0, 0),
                (Stat::Dexterity, "Dex", 1, 0, 0),
                (Stat::Luck, "Luk", 1, 0, 0),
            ],
            atk: "0 + 0".to_owned(),
            matk: "0 ~ 0".to_owned(),
            hit: "0".to_owned(),
            crit: "0".to_owned(),
            range: "0".to_owned(),
            def: "0 + 0".to_owned(),
            mdef: "0 + 0".to_owned(),
            flee: "0 + 0".to_owned(),
            aspd: "0".to_owned(),
            speed: "0%".to_owned(),
        }
    }

    fn from_player(player: &Player) -> Self {
        Self {
            points: player.stat_points,
            rows: [
                (
                    Stat::Strength,
                    "Str",
                    player.strength,
                    player.bonus_strength,
                    player.strength_stat_points_cost,
                ),
                (
                    Stat::Agility,
                    "Agi",
                    player.agility,
                    player.bonus_agility,
                    player.agility_stat_points_cost,
                ),
                (
                    Stat::Vitality,
                    "Vit",
                    player.vitality,
                    player.bonus_vitality,
                    player.vitality_stat_points_cost,
                ),
                (
                    Stat::Intelligence,
                    "Int",
                    player.intelligence,
                    player.bonus_intelligence,
                    player.intelligence_stat_points_cost,
                ),
                (
                    Stat::Dexterity,
                    "Dex",
                    player.dexterity,
                    player.bonus_dexterity,
                    player.dexterity_stat_points_cost,
                ),
                (
                    Stat::Luck,
                    "Luk",
                    player.luck,
                    player.bonus_luck,
                    player.luck_stat_points_cost,
                ),
            ],
            atk: format!("{} + {}", player.attack, player.bonus_attack),
            matk: format!("{} ~ {}", player.magic_attack_min, player.magic_attack_max),
            hit: player.hit.to_string(),
            crit: player.critical.to_string(),
            range: player.attack_range.0.to_string(),
            def: format!("{} + {}", player.defense, player.bonus_defense),
            mdef: format!("{} + {}", player.magic_defense, player.bonus_magic_defense),
            flee: format!("{} + {}", player.flee, player.perfect_dodge),
            aspd: player.attack_speed.to_string(),
            speed: format!("{}%", player.movement_speed() * 100 / 150),
        }
    }
}

pub struct StatsWindow<A> {
    player_path: A,
    details: bool,
}

impl<A> StatsWindow<A> {
    /// `details` picks the wide (combat visible) or narrow size; the toggle
    /// re-opens the window through `InputEvent::SetStatsDetails`.
    pub fn new(player_path: A, details: bool) -> Self {
        Self { player_path, details }
    }
}

impl<A> CustomWindow<ClientState> for StatsWindow<A>
where
    A: Path<ClientState, Player> + 'static,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Stats)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Status",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            resizable: false,
            skinned: false,
            title_height: 0.0,
            minimum_width: if self.details { WIDTH } else { COLLAPSED_WIDTH },
            maximum_width: if self.details { WIDTH } else { COLLAPSED_WIDTH },
            minimum_height: HEIGHT,
            maximum_height: HEIGHT,
            elements: (StatsPanel::new(self.player_path, self.details),),
        }
    }
}

struct StatsPanel<A> {
    player_path: A,
    hovered: RefCell<Option<Action>>,
    details: Cell<bool>,
}

impl<A> StatsPanel<A> {
    fn new(player_path: A, details: bool) -> Self {
        Self {
            player_path,
            hovered: RefCell::new(None),
            details: Cell::new(details),
        }
    }
}

impl<A> ClickHandler<ClientState> for StatsPanel<A> {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };

        match action {
            Action::Stat(stat) => queue.queue(InputEvent::StatUp {
                stat_type: stat.stat_up_type(),
            }),
            Action::ToggleDetails => queue.queue(InputEvent::SetStatsDetails {
                visible: !self.details.get(),
            }),
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::Stats }),
            Action::Close => queue.queue(InputEvent::ToggleStatsWindow),
        }
    }
}

impl<A> Element<ClientState> for StatsPanel<A>
where
    A: Path<ClientState, Player>,
{
    type LayoutInfo = Area;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| resolver.with_height(HEIGHT))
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

impl<A> StatsPanel<A>
where
    A: Path<ClientState, Player>,
{
    fn paint<'a>(&'a self, state: &'a State<ClientState>, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        let data = match state.try_follow_any(self.player_path) {
            Some(player) => StatsData::from_player(player),
            None => StatsData::empty(),
        };
        let bg = BG;
        let raised = RAISED;
        let sunken = SUNKEN;
        let border = BORDER;
        let text = TEXT;
        let dim = DIM;
        let faint = FAINT;
        let accent = ACCENT;
        let gold = GOLD;
        let f_sm = F_SM;
        let f_caption = F_CAPTION;
        let f_body = F_BODY;
        let f_lg = F_LG;

        let x = area.left;
        let y = area.top;

        self.hovered.replace(None);

        let width = area.width;

        // Dragging: painted windows have no framework title area, so the
        // painted title bar starts the window move itself. Buttons painted
        // below overwrite this action when they are hovered.
        let drag_area = Area {
            left: x,
            top: y,
            width: width,
            height: 52.0,
        };
        if painter::hovered(drag_area, layout) {
            self.hovered.replace(Some(Action::Drag));
        }

        painter::frame(layout, x, y, width, HEIGHT, 10.0, bg, border);

        // --- titlebar -----------------------------------------------------
        painter::rect(layout, x + 1.0, y + 1.0, width - 2.0, 51.0, 9.0, raised);
        painter::rect(layout, x + 1.0, y + 30.0, width - 2.0, 22.0, 0.0, raised);
        painter::divider(layout, x + 1.0, y + 52.0, width - 2.0, border);

        painter::t(layout, x + 14.0, y + 12.0, 220.0, 28.0, "Status", f_lg, text);

        painter::t(layout, x + width - 280.0, y + 14.0, 44.0, 24.0, "Points", f_sm, faint);
        painter::tr(
            layout,
            x + width - 236.0,
            y + 12.0,
            52.0,
            28.0,
            &data.points.to_string(),
            f_lg,
            gold,
        );

        // Details toggle.
        let details_rect = Area {
            left: x + width - 160.0,
            top: y + 14.0,
            width: 84.0,
            height: 24.0,
        };
        let details_hover = painter::hovered(details_rect, layout);

        painter::frame(
            layout,
            details_rect.left,
            details_rect.top,
            details_rect.width,
            details_rect.height,
            6.0,
            if details_hover { raised } else { sunken },
            if details_hover { accent } else { border },
        );
        painter::tc(
            layout,
            details_rect.left,
            details_rect.top,
            details_rect.width,
            details_rect.height,
            if self.details.get() { "Details v" } else { "Details >" },
            f_caption,
            if self.details.get() { text } else { dim },
        );
        if details_hover {
            self.hovered.replace(Some(Action::ToggleDetails));
        }

        // Close.
        let close_rect = Area {
            left: x + width - 40.0,
            top: y + 14.0,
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
            if close_hover { raised } else { sunken },
            if close_hover { accent } else { border },
        );
        painter::tc(
            layout,
            close_rect.left,
            close_rect.top,
            close_rect.width,
            close_rect.height,
            "x",
            f_caption,
            dim,
        );
        if close_hover {
            self.hovered.replace(Some(Action::Close));
        }

        // --- attributes (left column) -------------------------------------
        let left_x = x + 14.0;
        let left_w = 336.0;

        painter::t(layout, left_x, y + 62.0, 170.0, 16.0, "Attribute", f_sm, faint);
        painter::tr(layout, left_x + 176.0, y + 62.0, 64.0, 16.0, "Total", f_sm, faint);
        painter::tr(layout, left_x + 244.0, y + 62.0, 60.0, 16.0, "Cost", f_sm, faint);

        let rows = data.rows;

        let mut row_y = y + 82.0;

        for (stat, label, base, bonus, cost) in rows {
            let enabled = cost > 0 && data.points >= cost as u32;

            painter::t(layout, left_x, row_y, 120.0, 28.0, label, f_body, text);
            painter::tr(
                layout,
                left_x + 176.0,
                row_y,
                64.0,
                28.0,
                &(base + bonus).to_string(),
                f_body,
                text,
            );
            let cost_text = match cost {
                0 => "max".to_owned(),
                cost => cost.to_string(),
            };

            painter::tr(
                layout,
                left_x + 244.0,
                row_y,
                58.0,
                28.0,
                &cost_text,
                f_caption,
                if enabled { gold } else { faint },
            );

            let plus_rect = Area {
                left: left_x + 306.0,
                top: row_y + 3.0,
                width: 24.0,
                height: 22.0,
            };
            let plus_hover = enabled && painter::hovered(plus_rect, layout);

            painter::frame(
                layout,
                plus_rect.left,
                plus_rect.top,
                plus_rect.width,
                plus_rect.height,
                5.0,
                if plus_hover { raised } else { sunken },
                if !enabled {
                    border
                } else if plus_hover {
                    accent
                } else {
                    border
                },
            );
            painter::tc(
                layout,
                plus_rect.left,
                plus_rect.top,
                plus_rect.width,
                plus_rect.height,
                "+",
                f_body,
                if enabled { accent } else { faint },
            );

            if plus_hover {
                self.hovered.replace(Some(Action::Stat(stat)));
            }

            painter::divider(layout, left_x, row_y + 29.0, left_w, border);
            row_y += 30.0;
        }

        // Build-spread radar: grid hexagon, inner ring, axes and the current
        // base+bonus shape. The source draws the same chart as an SVG polygon.
        let chart_x = left_x + 168.0;
        let chart_y = y + 340.0;
        let radius = 52.0;
        let labels = ["Str", "Agi", "Vit", "Int", "Dex", "Luk"];

        let vertex = |index: usize, scale: f32| {
            let angle = std::f32::consts::TAU * index as f32 / 6.0 - std::f32::consts::FRAC_PI_2;
            (chart_x + angle.cos() * radius * scale, chart_y + angle.sin() * radius * scale)
        };

        let outer: Vec<(f32, f32)> = (0..6).map(|index| vertex(index, 1.0)).collect();
        let inner: Vec<(f32, f32)> = (0..6).map(|index| vertex(index, 0.55)).collect();

        painter::polygon(layout, &inner, Color::TRANSPARENT, faint);

        for index in 0..6 {
            painter::line(layout, (chart_x, chart_y), vertex(index, 1.0), 1.0, faint);
        }

        let shape: Vec<(f32, f32)> = rows
            .iter()
            .enumerate()
            .map(|(index, (_, _, base, bonus, _))| {
                let fraction = ((base + bonus) as f32 / 120.0).clamp(0.08, 1.0);
                vertex(index, fraction)
            })
            .collect();

        painter::polygon(layout, &shape, Color::rgba_u8(142, 197, 255, 55), accent);
        painter::polygon(layout, &outer, Color::TRANSPARENT, border);

        for (index, label) in labels.iter().enumerate() {
            let (px, py) = vertex(index, 1.28);
            painter::tc(layout, px - 18.0, py - 7.0, 36.0, 14.0, label, f_sm, faint);
        }

        painter::tc(layout, chart_x - 70.0, chart_y + 88.0, 140.0, 14.0, "build spread", f_sm, faint);

        // Pending bar.
        painter::divider(layout, x + 1.0, y + HEIGHT - 46.0, width - 2.0, border);
        painter::t(
            layout,
            left_x,
            y + HEIGHT - 38.0,
            180.0,
            28.0,
            "No unsaved changes",
            f_caption,
            faint,
        );

        let reset_rect = Area {
            left: x + width - 192.0,
            top: y + HEIGHT - 40.0,
            width: 58.0,
            height: 26.0,
        };
        let save_rect = Area {
            left: x + width - 128.0,
            top: y + HEIGHT - 40.0,
            width: 64.0,
            height: 26.0,
        };

        for (rect, label) in [(reset_rect, "Reset"), (save_rect, "Save")] {
            painter::frame(layout, rect.left, rect.top, rect.width, rect.height, 5.0, bg, border);
            painter::tc(layout, rect.left, rect.top, rect.width, rect.height, label, f_caption, faint);
        }

        // --- combat (right column) ----------------------------------------
        if self.details.get() {
        let right_x = x + 364.0;
        let right_w = width - 364.0 - 14.0;

        let groups: [[(&str, String); 5]; 2] = [
            [
                ("Atk", data.atk),
                ("Matk", data.matk),
                ("Hit", data.hit),
                ("Crit", data.crit),
                ("Range", data.range),
            ],
            [
                ("Def", data.def),
                ("Mdef", data.mdef),
                ("Flee", data.flee),
                ("Aspd", data.aspd),
                ("Speed", data.speed),
            ],
        ];

        let mut group_y = y + 62.0;

        // The source draws the ten combat values as two bordered group cards
        // (offense, defence), 12 px apart and padded inside.
        for group in groups.iter() {
            let card_height = 5.0 * 26.0 + 18.0;

            painter::frame(
                layout,
                right_x,
                group_y,
                right_w,
                card_height,
                6.0,
                Color::rgb_u8(21, 26, 34),
                border,
            );

            let mut row_y = group_y + 9.0;

            for (index, (label, value)) in group.iter().enumerate() {
                painter::t(layout, right_x + 9.0, row_y, 90.0, 24.0, label, f_caption, dim);
                painter::tr(
                    layout,
                    right_x + 9.0,
                    row_y,
                    right_w - 18.0,
                    24.0,
                    value.as_str(),
                    f_body,
                    text,
                );

                if index < 4 {
                    painter::divider(layout, right_x + 9.0, row_y + 25.0, right_w - 18.0, border);
                }

                row_y += 26.0;
            }

            group_y += card_height + 12.0;
        }

        // Preview note.
        painter::rect(layout, right_x, group_y + 10.0, 5.0, 5.0, 2.5, accent);
        painter::t(
            layout,
            right_x + 12.0,
            group_y + 4.0,
            right_w - 12.0,
            18.0,
            "Preview of unsaved points",
            f_sm,
            faint,
        );

        // rocalc button (painted; the source opens an external calculator).
        let rocalc_rect = Area {
            left: right_x,
            top: group_y + 30.0,
            width: 120.0,
            height: 26.0,
        };
        let rocalc_hover = painter::hovered(rocalc_rect, layout);
        painter::frame(
            layout,
            rocalc_rect.left,
            rocalc_rect.top,
            rocalc_rect.width,
            rocalc_rect.height,
            5.0,
            if rocalc_hover { raised } else { bg },
            border,
        );
        painter::tc(
            layout,
            rocalc_rect.left,
            rocalc_rect.top,
            rocalc_rect.width,
            rocalc_rect.height,
            "Open in rocalc",
            f_caption,
            dim,
        );

        }

        // Register the click handler while the pointer is inside the window.
        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);
        }
    }
}
