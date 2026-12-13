//! Hunt guide: where to hunt next, for the current character.
//!
//! Unlike the monster guide (which is a lookup of every monster), this window
//! ranks hunting targets for the player's base level and job: monsters close
//! to the player's level with a good EXP/HP ratio come first, and the ranking
//! is nudged by the job's damage profile (magic jobs favour low magic defence,
//! melee jobs low defence, support jobs get a bonus on undead/demon targets for
//! holy damage).
//!
//! Everything is built from the client-side databases, so the window needs no
//! server round-trip.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use ragnarok_packets::JobId;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::State;

use crate::graphics::{Color, Texture};
use crate::input::InputEvent;
use crate::interface::painter;
use crate::interface::windows::WindowClass;
use crate::loaders::{FontSize, SpriteLoader};
use crate::state::theme::InterfaceThemeType;
use crate::state::ClientState;
use crate::world::{MonsterDatabase, MonsterStats, MonsterStatsDatabase};

const WIDTH: f32 = 780.0;
const HEIGHT: f32 = 560.0;
const TITLE_HEIGHT: f32 = 44.0;
const LIST_WIDTH: f32 = 470.0;
const ROW_HEIGHT: f32 = 24.0;
const HEADER_HEIGHT: f32 = 22.0;
const ROWS_VISIBLE: usize = 18;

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
const F_TITLE: FontSize = FontSize(15.0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobFamily {
    Melee,
    Magic,
    Ranged,
    Support,
}

impl JobFamily {
    /// Coarse damage profile of a job, used only for the ranking nudge.
    fn of(job_name: &str) -> Self {
        let name = job_name.to_lowercase();

        if ["priest", "acolyte", "monk", "sura", "bishop", "arch bishop", "champion"]
            .iter()
            .any(|job| name.contains(job))
        {
            Self::Support
        } else if ["mage", "wizard", "sage", "warlock", "sorcerer", "professor"]
            .iter()
            .any(|job| name.contains(job))
        {
            Self::Magic
        } else if ["archer", "hunter", "sniper", "bard", "dancer", "muse", "clown", "gypsy", "minstrel"]
            .iter()
            .any(|job| name.contains(job))
        {
            Self::Ranged
        } else {
            Self::Melee
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Melee => "melee",
            Self::Magic => "magic",
            Self::Ranged => "ranged",
            Self::Support => "support",
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Select(JobId),
    Close,
}

/// One ranked hunting target.
struct HuntRecommendation {
    job_id: JobId,
    name: String,
    level: u16,
    base_exp: u32,
    job_exp: u32,
    hp: u32,
    defense: u16,
    magic_defense: u16,
    race: String,
    element: String,
    sprite: String,
    drops: Vec<(String, u32)>,
    maps: Vec<String>,
    score: i32,
    /// Why this target fits the current job, when there is a reason.
    hint: Option<String>,
}

fn format_rate(rate: u32) -> String {
    let percent = rate as f32 / 100.0;

    match percent {
        percent if percent >= 10.0 => format!("{percent:.0}%"),
        percent if percent >= 1.0 => format!("{percent:.1}%"),
        _ => format!("{percent:.2}%"),
    }
}

impl HuntRecommendation {
    fn total_exp(&self) -> u32 {
        self.base_exp + self.job_exp
    }

    fn exp_per_hp(&self) -> f32 {
        self.total_exp() as f32 / self.hp.max(1) as f32
    }
}

pub struct HuntGuideWindow {
    database: Arc<MonsterDatabase>,
    stats: Arc<MonsterStatsDatabase>,
    sprite_loader: Arc<SpriteLoader>,
    player_level: u16,
    job_id: Option<JobId>,
    job_name: String,
}

impl HuntGuideWindow {
    pub fn new(
        database: Arc<MonsterDatabase>,
        stats: Arc<MonsterStatsDatabase>,
        sprite_loader: Arc<SpriteLoader>,
        player_level: u16,
        job_id: Option<JobId>,
        job_name: String,
    ) -> Self {
        Self {
            database,
            stats,
            sprite_loader,
            player_level,
            job_id,
            job_name,
        }
    }
}

/// Monsters merged across navigation rows with the same display name, carrying
/// the server stats of their canonical entry.
struct Candidate {
    job_id: JobId,
    name: String,
    level: u16,
    sprite: String,
    maps: Vec<String>,
    stats: MonsterStats,
}

struct HuntPanel {
    database: Arc<MonsterDatabase>,
    stats: Arc<MonsterStatsDatabase>,
    sprite_loader: Arc<SpriteLoader>,
    player_level: u16,
    job_name: String,
    hovered: RefCell<Option<Action>>,
    selected: Cell<Option<JobId>>,
    preview: RefCell<Option<(u32, Option<Arc<Texture>>)>>,
}

impl HuntPanel {
    fn new(
        database: Arc<MonsterDatabase>,
        stats: Arc<MonsterStatsDatabase>,
        sprite_loader: Arc<SpriteLoader>,
        player_level: u16,
        _job_id: Option<JobId>,
        job_name: String,
    ) -> Self {
        Self {
            database,
            stats,
            sprite_loader,
            player_level,
            job_name,
            hovered: RefCell::new(None),
            selected: Cell::new(None),
            preview: RefCell::new(None),
        }
    }

    fn candidates(&self) -> Vec<Candidate> {
        let mut groups: hashbrown::HashMap<String, Candidate> = hashbrown::HashMap::new();

        for entry in self.database.iter().filter(|entry| !entry.maps.is_empty()) {
            let Some(stats) = self.stats.get_for(entry.job_id, &entry.aegis_name) else {
                continue;
            };

            let key = entry.name.to_lowercase();
            match groups.get_mut(&key) {
                Some(candidate) => {
                    candidate.maps.extend(entry.maps.iter().cloned());
                    candidate.level = candidate.level.min(stats.level);
                }
                None => {
                    groups.insert(
                        key,
                        Candidate {
                            job_id: entry.job_id,
                            name: entry.name.clone(),
                            level: stats.level,
                            sprite: entry.sprite.clone(),
                            maps: entry.maps.clone(),
                            stats: stats.clone(),
                        },
                    );
                }
            }
        }

        groups
            .into_values()
            .map(|mut candidate| {
                candidate.maps.sort();
                candidate.maps.dedup();
                candidate
            })
            .collect()
    }

    fn recommendations(&self) -> Vec<HuntRecommendation> {
        let family = JobFamily::of(&self.job_name);
        let player_level = self.player_level.max(1);
        let candidates = self.candidates();

        // Prefer a level band around the player; widen it when the band is too
        // empty, so low-level and max-level characters still get suggestions.
        let band = |low: i32, high: i32| -> Vec<&Candidate> {
            candidates
                .iter()
                .filter(|candidate| {
                    let delta = candidate.level as i32 - player_level as i32;
                    delta >= low && delta <= high
                })
                .collect()
        };

        let mut pool = band(-12, 8);

        if pool.len() < 12 {
            pool = band(-20, 12);
        }

        if pool.len() < 8 {
            pool = candidates.iter().collect();
        }

        let mut recommendations: Vec<_> = pool
            .into_iter()
            .map(|candidate| {
                let delta = (candidate.level as i32 - player_level as i32).abs();
                let level_score = (60 - delta * 4).max(0);

                let exp = candidate.stats.base_exp + candidate.stats.job_exp;
                let exp_score = ((exp as f32 / candidate.stats.hp.max(1) as f32) * 60.0).min(60.0) as i32;

                let mut score = level_score + exp_score;
                let mut hint = None;

                match family {
                    JobFamily::Magic => {
                        let bonus = (60 - candidate.stats.magic_defense.min(60) as i32) / 3;
                        score += bonus;

                        if candidate.stats.magic_defense <= 15 {
                            hint = Some(format!("low M.DEF ({}) — magic friendly", candidate.stats.magic_defense));
                        }
                    }
                    JobFamily::Melee => {
                        let bonus = (60 - candidate.stats.defense.min(60) as i32) / 3;
                        score += bonus;

                        if candidate.stats.defense <= 15 {
                            hint = Some(format!("low DEF ({}) — melee friendly", candidate.stats.defense));
                        }
                    }
                    JobFamily::Ranged => {
                        score += (30 - candidate.stats.attack_range.min(30) as i32) / 6;
                    }
                    JobFamily::Support => {
                        if ["undead", "demon"].iter().any(|race| candidate.stats.race.to_lowercase() == *race) {
                            score += 22;
                            hint = Some(format!("{} — holy damage bonus", candidate.stats.race));
                        }
                    }
                }

                HuntRecommendation {
                    job_id: candidate.job_id,
                    name: candidate.name.clone(),
                    level: candidate.level,
                    base_exp: candidate.stats.base_exp,
                    job_exp: candidate.stats.job_exp,
                    hp: candidate.stats.hp,
                    defense: candidate.stats.defense,
                    magic_defense: candidate.stats.magic_defense,
                    race: candidate.stats.race.clone(),
                    element: candidate.stats.element_label(),
                    sprite: candidate.sprite.clone(),
                    drops: candidate
                        .stats
                        .drops
                        .iter()
                        .map(|drop| (drop.name.clone(), drop.rate))
                        .collect(),
                    maps: candidate.maps.clone(),
                    score,
                    hint,
                }
            })
            .collect();

        recommendations.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then_with(|| left.level.cmp(&right.level))
                .then_with(|| left.name.cmp(&right.name))
        });
        recommendations.truncate(ROWS_VISIBLE);

        recommendations
    }

    fn preview_texture(&self, recommendation: &HuntRecommendation) -> Option<Arc<Texture>> {
        let id = recommendation.job_id.0 as u32;

        {
            let preview = self.preview.borrow();

            if let Some((cached_id, texture)) = preview.as_ref()
                && *cached_id == id
            {
                return texture.clone();
            }
        }

        let path = format!("{}.spr", recommendation.sprite);
        let texture = self
            .sprite_loader
            .get_or_load(&path, None)
            .ok()
            .and_then(|sprite| sprite.textures.first().cloned());

        self.preview.replace(Some((id, texture.clone())));
        texture
    }

    fn paint<'a>(&'a self, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        let x = area.left;
        let y = area.top;
        let recommendations = self.recommendations();
        let family = JobFamily::of(&self.job_name);

        self.hovered.replace(None);

        let drag_area = Area {
            left: x,
            top: y,
            width: WIDTH,
            height: TITLE_HEIGHT,
        };
        if painter::hovered(drag_area, layout) {
            self.hovered.replace(Some(Action::Drag));
        }

        painter::frame(layout, x, y, WIDTH, HEIGHT, 10.0, BG, BORDER_BRIGHT);

        // Titlebar.
        painter::rect(layout, x + 1.0, y + 1.0, WIDTH - 2.0, TITLE_HEIGHT - 1.0, 9.0, RAISED);
        painter::divider(layout, x + 1.0, y + TITLE_HEIGHT, WIDTH - 2.0, BORDER);
        painter::t(layout, x + 14.0, y + 5.0, 360.0, 26.0, "Hunt Guide", F_TITLE, TEXT);
        painter::t(
            layout,
            x + 14.0,
            y + 25.0,
            520.0,
            14.0,
            &format!(
                "Recommendations for Lv {} {} ({} profile) — ranked by level fit, EXP/HP and job",
                self.player_level,
                if self.job_name.is_empty() { "Novice" } else { &self.job_name },
                family.label(),
            ),
            F_SM,
            FAINT,
        );

        let close_rect = Area {
            left: x + WIDTH - 40.0,
            top: y + 10.0,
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
            if close_hover { BG } else { SUNKEN },
            if close_hover { ACCENT } else { BORDER },
        );
        painter::tc(layout, close_rect.left, close_rect.top, close_rect.width, close_rect.height, "x", F_CAPTION, DIM);

        if close_hover {
            self.hovered.replace(Some(Action::Close));
        }

        // Table header.
        let list_x = x + 12.0;
        let list_top = y + 54.0;
        painter::rect(layout, list_x, list_top, LIST_WIDTH, HEADER_HEIGHT, 4.0, RAISED);
        painter::t(layout, list_x + 8.0, list_top, 34.0, HEADER_HEIGHT, "#", F_SM, FAINT);
        painter::t(layout, list_x + 38.0, list_top, 190.0, HEADER_HEIGHT, "MONSTER", F_SM, FAINT);
        painter::tr(layout, list_x + 228.0, list_top, 34.0, HEADER_HEIGHT, "LV", F_SM, FAINT);
        painter::tr(layout, list_x + 262.0, list_top, 52.0, HEADER_HEIGHT, "EXP", F_SM, FAINT);
        painter::tr(layout, list_x + 314.0, list_top, 48.0, HEADER_HEIGHT, "EFF", F_SM, FAINT);
        painter::t(layout, list_x + 368.0, list_top, 100.0, HEADER_HEIGHT, "BEST MAP", F_SM, FAINT);

        let rows_top = list_top + HEADER_HEIGHT;
        let selected = self.selected.get().or_else(|| recommendations.first().map(|recommendation| recommendation.job_id));

        for (index, recommendation) in recommendations.iter().enumerate() {
            let row = Area {
                left: list_x,
                top: rows_top + index as f32 * ROW_HEIGHT,
                width: LIST_WIDTH,
                height: ROW_HEIGHT,
            };
            let hover = painter::hovered(row, layout);
            let is_selected = selected == Some(recommendation.job_id);

            if hover || is_selected {
                painter::rect(layout, row.left, row.top, row.width, row.height - 1.0, 0.0, RAISED);
            }

            if hover {
                self.hovered.replace(Some(Action::Select(recommendation.job_id)));
            }

            let text_color = if is_selected { ACCENT } else { TEXT };

            painter::t(layout, row.left + 8.0, row.top, 30.0, ROW_HEIGHT, &format!("{}", index + 1), F_CAPTION, FAINT);
            painter::t(layout, row.left + 38.0, row.top, 190.0, ROW_HEIGHT, &recommendation.name, F_BODY, text_color);
            painter::tr(layout, row.left + 228.0, row.top, 34.0, ROW_HEIGHT, &format!("{}", recommendation.level), F_BODY, DIM);
            painter::tr(
                layout,
                row.left + 262.0,
                row.top,
                52.0,
                ROW_HEIGHT,
                &format!("{}", recommendation.total_exp()),
                F_BODY,
                GOOD,
            );
            painter::tr(
                layout,
                row.left + 314.0,
                row.top,
                48.0,
                ROW_HEIGHT,
                &format!("{:.0}", recommendation.exp_per_hp() * 100.0),
                F_BODY,
                GOLD,
            );
            painter::t(
                layout,
                row.left + 368.0,
                row.top,
                100.0,
                ROW_HEIGHT,
                recommendation.maps.first().map(String::as_str).unwrap_or("-"),
                F_SM,
                DIM,
            );
        }

        let hint = format!("Top {} of {} monsters with spawn data", recommendations.len(), self.database.len());
        painter::t(layout, list_x, y + HEIGHT - 18.0, 360.0, 14.0, &hint, F_SM, FAINT);

        // Detail pane.
        let detail_x = x + LIST_WIDTH + 34.0;
        let detail_y = y + 54.0;
        let detail_width = WIDTH - LIST_WIDTH - 46.0;
        painter::rect(layout, detail_x, detail_y, detail_width, HEIGHT - 76.0, 8.0, SUNKEN);
        painter::divider(layout, detail_x, detail_y + 26.0, detail_width, BORDER);

        match selected.and_then(|job_id| recommendations.iter().find(|recommendation| recommendation.job_id == job_id)) {
            Some(recommendation) => {
                painter::t(layout, detail_x + 10.0, detail_y + 4.0, detail_width - 20.0, 22.0, &recommendation.name, F_NAME, TEXT);

                // Idle sprite of the monster, like the monster guide.
                let preview_rect = Area {
                    left: detail_x + 10.0,
                    top: detail_y + 32.0,
                    width: 64.0,
                    height: 64.0,
                };
                painter::rect(layout, preview_rect.left, preview_rect.top, preview_rect.width, preview_rect.height, 6.0, BG);

                match self.preview_texture(recommendation) {
                    Some(texture) => painter::texture(layout, preview_rect, texture),
                    None => painter::tc(layout, preview_rect.left, preview_rect.top, preview_rect.width, preview_rect.height, "?", F_NAME, FAINT),
                }

                let stat_x = detail_x + 84.0;
                let stat_width = detail_width - 94.0;
                painter::t(layout, stat_x, detail_y + 34.0, stat_width, 14.0, &format!("Lv {}   {}", recommendation.level, recommendation.race), F_SM, DIM);
                painter::t(layout, stat_x, detail_y + 50.0, stat_width, 14.0, &format!("Element {}", recommendation.element), F_SM, DIM);
                painter::t(layout, stat_x, detail_y + 66.0, stat_width, 14.0, &format!("HP {}   EXP {}", recommendation.hp, recommendation.total_exp()), F_SM, DIM);
                painter::t(
                    layout,
                    stat_x,
                    detail_y + 82.0,
                    stat_width,
                    14.0,
                    &format!(
                        "DEF {}   M.DEF {}   EFF {}",
                        recommendation.defense,
                        recommendation.magic_defense,
                        (recommendation.exp_per_hp() * 100.0).round() as i32
                    ),
                    F_SM,
                    DIM,
                );

                let mut line = detail_y + 104.0;
                if let Some(hint) = &recommendation.hint {
                    painter::t(layout, detail_x + 10.0, line, detail_width - 20.0, 14.0, hint, F_SM, GOOD);
                    line += 18.0;
                }

                // Drops come from the server mob database.
                painter::divider(layout, detail_x + 10.0, line, detail_width - 20.0, BORDER);
                line += 6.0;
                painter::t(layout, detail_x + 10.0, line, detail_width - 20.0, 14.0, "DROPS", F_SM, FAINT);
                line += 16.0;

                if recommendation.drops.is_empty() {
                    painter::t(layout, detail_x + 16.0, line, detail_width - 26.0, 13.0, "No drop data", F_SM, FAINT);
                    line += 13.0;
                } else {
                    let visible = recommendation.drops.len().min(6);

                    for (name, rate) in recommendation.drops.iter().take(visible) {
                        painter::t(layout, detail_x + 16.0, line, detail_width - 80.0, 13.0, name, F_SM, TEXT);
                        painter::tr(
                            layout,
                            detail_x + detail_width - 74.0,
                            line,
                            60.0,
                            13.0,
                            &format_rate(*rate),
                            F_SM,
                            GOLD,
                        );
                        line += 13.0;
                    }

                    if recommendation.drops.len() > visible {
                        painter::t(
                            layout,
                            detail_x + 16.0,
                            line,
                            detail_width - 26.0,
                            13.0,
                            &format!("+{} more drops", recommendation.drops.len() - visible),
                            F_SM,
                            FAINT,
                        );
                        line += 13.0;
                    }
                }

                // Spawn maps below the drops.
                line += 4.0;
                painter::divider(layout, detail_x + 10.0, line, detail_width - 20.0, BORDER);
                line += 6.0;
                painter::t(layout, detail_x + 10.0, line, detail_width - 20.0, 14.0, "HUNT ON", F_SM, FAINT);
                line += 16.0;

                let remaining = (((detail_y + HEIGHT - 84.0) - line) / 13.0).floor().max(0.0) as usize;
                let visible_maps = recommendation.maps.len().min(remaining);

                for map in recommendation.maps.iter().take(visible_maps) {
                    painter::t(layout, detail_x + 16.0, line, detail_width - 26.0, 13.0, map, F_SM, TEXT);
                    line += 13.0;
                }

                if recommendation.maps.len() > visible_maps {
                    painter::t(
                        layout,
                        detail_x + 16.0,
                        line,
                        detail_width - 26.0,
                        13.0,
                        &format!("+{} more maps", recommendation.maps.len() - visible_maps),
                        F_SM,
                        FAINT,
                    );
                }
            }
            None => {
                painter::t(
                    layout,
                    detail_x + 10.0,
                    detail_y + 32.0,
                    detail_width - 20.0,
                    40.0,
                    "No hunting targets for this level yet.",
                    F_CAPTION,
                    FAINT,
                );
            }
        }

        self.finish(area, layout);
    }

    fn finish<'a>(&'a self, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);
        }
    }
}

impl ClickHandler<ClientState> for HuntPanel {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };

        match action {
            Action::Select(job_id) => self.selected.set(Some(job_id)),
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::HuntGuide }),
            Action::Close => queue.queue(InputEvent::ToggleHuntGuideWindow),
        }
    }
}

impl Element<ClientState> for HuntPanel {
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
        _: &'a State<ClientState>,
        store: ElementStore<'a>,
        area: &'a Area,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let _ = store;
        self.paint(area, layout);
    }
}

impl CustomWindow<ClientState> for HuntGuideWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::HuntGuide)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Hunt Guide",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            resizable: false,
            skinned: false,
            title_height: 0.0,
            minimum_width: WIDTH,
            maximum_width: WIDTH,
            minimum_height: HEIGHT,
            maximum_height: HEIGHT,
            elements: (HuntPanel::new(
                self.database,
                self.stats,
                self.sprite_loader,
                self.player_level,
                self.job_id,
                self.job_name,
            ),),
        }
    }
}
