//! Monster guide, rebuilt from the RO Classic Plus `Hunt Guide` idea.
//!
//! One row per monster (not one row per spawn map): the list is filtered by the
//! search field over names, Aegis names and maps, and the selected monster is
//! shown with its idle sprite, server stats (HP, EXP, attack, defence, size,
//! race, element), every spawn map and its drop table.
//!
//! The stats and drops come from `data\monster_stats.ron`, exported from the
//! rAthena mob database; the spawn maps and sprite come from the client's
//! navigation table.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use ragnarok_packets::JobId;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, Event, EventQueue, InputHandler};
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
use crate::world::{MonsterDatabase, MonsterEntry};
use crate::world::MonsterStatsDatabase;

const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 620.0;
const TITLE_HEIGHT: f32 = 44.0;
const LIST_WIDTH: f32 = 400.0;
const ROW_HEIGHT: f32 = 24.0;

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

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Select(JobId),
    FocusSearch,
    Close,
}

/// One monster, merged across every job id / spawn row with the same name.
///
/// The navigation table lists some monsters once per spawn map (with different
/// job ids), so the guide groups by display name: one Poring row with all of
/// its maps, not one row per map.
#[derive(Clone)]
struct GuideMonster {
    job_id: JobId,
    name: String,
    aegis_name: String,
    level: Option<u16>,
    mvp: bool,
    maps: Vec<String>,
    sprite: String,
}

impl GuideMonster {
    fn empty(entry: &MonsterEntry) -> Self {
        Self {
            job_id: entry.job_id,
            name: entry.name.clone(),
            aegis_name: String::new(),
            level: entry.level,
            mvp: false,
            maps: Vec::new(),
            sprite: String::new(),
        }
    }

    fn merge(&mut self, entry: &MonsterEntry, has_stats: bool) {
        self.maps.extend(entry.maps.iter().cloned());
        self.mvp |= entry.mvp;
        self.level = match (self.level, entry.level) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (None, right) => right,
            (left, None) => left,
        };

        if self.aegis_name.is_empty() && !entry.aegis_name.is_empty() {
            self.aegis_name = entry.aegis_name.clone();
        }

        // Prefer the canonical job id (the one the server mob database knows)
        // for stats, sprite and drops; fall back to the first entry.
        if has_stats && self.sprite != entry.sprite {
            self.job_id = entry.job_id;
            self.sprite = entry.sprite.clone();
        } else if self.sprite.is_empty() {
            self.job_id = entry.job_id;
            self.sprite = entry.sprite.clone();
        }
    }
}

pub struct MonsterGuideWindow {
    database: Arc<MonsterDatabase>,
    stats: Arc<MonsterStatsDatabase>,
    sprite_loader: Arc<SpriteLoader>,
    player_level: u16,
}

impl MonsterGuideWindow {
    pub fn new(
        database: Arc<MonsterDatabase>,
        stats: Arc<MonsterStatsDatabase>,
        sprite_loader: Arc<SpriteLoader>,
        player_level: u16,
    ) -> Self {
        Self {
            database,
            stats,
            sprite_loader,
            player_level,
        }
    }
}

struct GuidePanel {
    database: Arc<MonsterDatabase>,
    stats: Arc<MonsterStatsDatabase>,
    sprite_loader: Arc<SpriteLoader>,
    player_level: u16,
    hovered: RefCell<Option<Action>>,
    query: RefCell<String>,
    focused: Cell<bool>,
    selected: Cell<Option<JobId>>,
    preview: RefCell<Option<(u32, Option<Arc<Texture>>)>>,
    element_id: Cell<Option<ro_next_interface::element::id::ElementId>>,
}

impl GuidePanel {
    fn new(
        database: Arc<MonsterDatabase>,
        stats: Arc<MonsterStatsDatabase>,
        sprite_loader: Arc<SpriteLoader>,
        player_level: u16,
    ) -> Self {
        Self {
            database,
            stats,
            sprite_loader,
            player_level,
            hovered: RefCell::new(None),
            query: RefCell::new(String::new()),
            focused: Cell::new(false),
            selected: Cell::new(None),
            preview: RefCell::new(None),
            element_id: Cell::new(None),
        }
    }

    fn results(&self) -> Vec<GuideMonster> {
        let query = self.query.borrow().trim().to_lowercase();
        let mut groups: hashbrown::HashMap<String, GuideMonster> = hashbrown::HashMap::new();

        // NPCs are not in the server mob database; requiring an entry there
        // keeps the guide to actual monsters (the navigation table also lists
        // NPCs and other non-monster spawn rows).
        for entry in self.database.iter().filter(|entry| !entry.maps.is_empty()) {
            let has_stats = self.stats.get_for(entry.job_id, &entry.aegis_name).is_some();

            if !has_stats {
                continue;
            }
            let key = entry.name.to_lowercase();

            match groups.get_mut(&key) {
                Some(group) => group.merge(entry, has_stats),
                None => {
                    let mut group = GuideMonster::empty(entry);
                    group.merge(entry, has_stats);
                    groups.insert(key, group);
                }
            }
        }

        let mut results: Vec<_> = groups
            .into_values()
            .filter(|monster| {
                query.is_empty()
                    || monster.name.to_lowercase().contains(&query)
                    || monster.aegis_name.to_lowercase().contains(&query)
                    || monster.maps.iter().any(|map| map.to_lowercase().contains(&query))
            })
            .collect();

        results.sort_by(|left, right| {
            left.level
                .cmp(&right.level)
                .then_with(|| left.name.cmp(&right.name))
        });

        for monster in &mut results {
            monster.maps.sort();
            monster.maps.dedup();
        }

        results
    }

    fn preview_texture(&self, entry: &GuideMonster) -> Option<Arc<Texture>> {
        let id = entry.job_id.0 as u32;

        {
            let preview = self.preview.borrow();

            if let Some((cached_id, texture)) = preview.as_ref()
                && *cached_id == id
            {
                return texture.clone();
            }
        }

        let path = format!("{}.spr", entry.sprite);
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
        let results = self.results();

        self.hovered.replace(None);

        // Dragging: painted windows have no framework title area, so the
        // painted title bar starts the window move itself. Buttons painted
        // below overwrite this action when they are hovered.
        let drag_area = Area {
            left: x,
            top: y,
            width: WIDTH,
            height: 44.0,
        };
        if painter::hovered(drag_area, layout) {
            self.hovered.replace(Some(Action::Drag));
        }

        painter::frame(layout, x, y, WIDTH, HEIGHT, 10.0, BG, BORDER_BRIGHT);

        // Titlebar.
        painter::rect(layout, x + 1.0, y + 1.0, WIDTH - 2.0, 43.0, 9.0, RAISED);
        painter::divider(layout, x + 1.0, y + TITLE_HEIGHT, WIDTH - 2.0, BORDER);
        painter::t(layout, x + 14.0, y + 6.0, 420.0, 26.0, "Monster Guide", F_TITLE, TEXT);
        painter::t(
            layout,
            x + 14.0,
            y + 26.0,
            520.0,
            14.0,
            &format!(
                "{} monsters with spawn data",
                self.database
                    .iter()
                    .filter(|entry| !entry.maps.is_empty() && self.stats.get_for(entry.job_id, &entry.aegis_name).is_some())
                    .map(|entry| entry.name.to_lowercase())
                    .collect::<hashbrown::HashSet<_>>()
                    .len()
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

        // Search field.
        let search_rect = Area {
            left: x + 12.0,
            top: y + 52.0,
            width: WIDTH - 24.0,
            height: 26.0,
        };
        let search_hover = painter::hovered(search_rect, layout);

        painter::frame(
            layout,
            search_rect.left,
            search_rect.top,
            search_rect.width,
            search_rect.height,
            5.0,
            SUNKEN,
            if self.focused.get() { ACCENT } else if search_hover { BORDER_BRIGHT } else { BORDER },
        );

        let query = self.query.borrow();

        if query.is_empty() {
            painter::t(layout, search_rect.left + 10.0, search_rect.top, search_rect.width - 20.0, 26.0, "Search a monster, map or Aegis name…", F_BODY, FAINT);
        } else {
            painter::t(layout, search_rect.left + 10.0, search_rect.top, search_rect.width - 20.0, 26.0, &query, F_BODY, TEXT);
        }

        if self.focused.get() {
            let width = query.chars().count() as f32 * 6.0;
            painter::rect(layout, search_rect.left + 11.0 + width.min(search_rect.width - 30.0), search_rect.top + 5.0, 1.0, 16.0, 0.0, ACCENT);
        }

        if search_hover {
            self.hovered.replace(Some(Action::FocusSearch));
        }

        // Result list.
        let list_top = y + 90.0;
        let list_height = HEIGHT - 102.0;
        painter::frame(layout, x + 12.0, list_top, LIST_WIDTH, list_height, 6.0, SUNKEN, BORDER);

        let visible_rows = (list_height / ROW_HEIGHT).floor() as usize;
        let query = self.query.borrow().trim().to_lowercase();
        let selected_entry = self
            .selected
            .get()
            .and_then(|selected| results.iter().find(|entry| entry.job_id == selected))
            // A search for an exact name shows that monster first (`Poring`
            // selects Poring, not Elusive Poring).
            .or_else(|| results.iter().find(|entry| entry.name.to_lowercase() == query))
            .or_else(|| results.first());

        if results.is_empty() {
            painter::tc(layout, x + 12.0, list_top, LIST_WIDTH, list_height, "No monster matches the search.", F_BODY, FAINT);
        } else {
            for (index, entry) in results.iter().take(visible_rows).enumerate() {
                let row = Area {
                    left: x + 14.0,
                    top: list_top + 2.0 + index as f32 * ROW_HEIGHT,
                    width: LIST_WIDTH - 4.0,
                    height: ROW_HEIGHT - 2.0,
                };
                let hover = painter::hovered(row, layout);
                let selected = selected_entry.is_some_and(|selected| selected.job_id == entry.job_id);

                if selected {
                    painter::rect(layout, row.left, row.top, row.width, row.height, 4.0, RAISED);
                    painter::rect(layout, row.left, row.top, 2.0, row.height, 1.0, ACCENT);
                } else if hover {
                    painter::rect(layout, row.left, row.top, row.width, row.height, 4.0, BG);
                }

                painter::t(layout, row.left + 10.0, row.top, 220.0, row.height, &entry.name, F_BODY, if selected { TEXT } else { DIM });

                let level = match entry.level {
                    Some(level) => format!("Lv {level}"),
                    None => "Lv ?".to_owned(),
                };
                painter::t(layout, row.left + 240.0, row.top, 70.0, row.height, &level, F_SM, FAINT);

                if entry.mvp {
                    painter::t(layout, row.left + 300.0, row.top, 40.0, row.height, "MVP", F_SM, GOLD);
                }

                painter::tr(
                    layout,
                    row.left,
                    row.top,
                    row.width - 10.0,
                    row.height,
                    &format!("{} map{}", entry.maps.len(), if entry.maps.len() == 1 { "" } else { "s" }),
                    F_SM,
                    FAINT,
                );

                if hover {
                    self.hovered.replace(Some(Action::Select(entry.job_id)));
                }
            }

            if results.len() > visible_rows {
                painter::tr(
                    layout,
                    x + 12.0,
                    list_top + list_height - 18.0,
                    LIST_WIDTH - 10.0,
                    16.0,
                    &format!("+{} more, refine the search", results.len() - visible_rows),
                    F_SM,
                    FAINT,
                );
            }
        }

        painter::t(
            layout,
            x + 12.0,
            y + HEIGHT - 18.0 + 12.0,
            280.0,
            14.0,
            &format!("{}/{} shown", results.len().min(visible_rows), results.len()),
            F_SM,
            FAINT,
        );

        // Detail pane.
        let Some(entry) = selected_entry else {
            self.finish(area, layout);
            return;
        };

        let detail_x = x + 424.0;
        let detail_w = WIDTH - 424.0 - 12.0;

        // Preview.
        let preview = Area {
            left: detail_x,
            top: y + 92.0,
            width: 140.0,
            height: 140.0,
        };
        painter::frame(layout, preview.left, preview.top, preview.width, preview.height, 6.0, SUNKEN, BORDER);

        match self.preview_texture(entry) {
            Some(texture) => {
                let size = texture.get_size();
                let scale = (preview.width - 8.0) / size.width.max(1) as f32;
                let scale = scale.min((preview.height - 8.0) / size.height.max(1) as f32).min(2.0);
                let width = size.width as f32 * scale;
                let height = size.height as f32 * scale;

                painter::texture(
                    layout,
                    Area {
                        left: preview.left + (preview.width - width) * 0.5,
                        top: preview.top + (preview.height - height) * 0.5,
                        width,
                        height,
                    },
                    texture,
                );
            }
            None => {
                painter::tc(layout, preview.left, preview.top, preview.width, preview.height, "no sprite", F_SM, FAINT);
            }
        }

        painter::t(layout, detail_x + 152.0, y + 94.0, detail_w - 152.0, 24.0, &entry.name, F_TITLE, TEXT);

        let mut subtitle = match entry.level {
            Some(level) => format!("Level {level}"),
            None => "Level unknown".to_owned(),
        };

        if entry.mvp {
            subtitle.push_str("  •  MVP");
        }

        if !entry.aegis_name.is_empty() {
            subtitle.push_str(&format!("  •  {}", entry.aegis_name));
        }

        painter::t(layout, detail_x + 152.0, y + 122.0, detail_w - 152.0, 16.0, &subtitle, F_CAPTION, DIM);

        let stats = self.stats.get_for(entry.job_id, &entry.aegis_name);

        if let Some(stats) = stats {
            painter::t(
                layout,
                detail_x + 152.0,
                y + 144.0,
                detail_w - 152.0,
                16.0,
                &format!("HP {}   EXP {} / {}", stats.hp, stats.base_exp, stats.job_exp),
                F_CAPTION,
                GOOD,
            );
            painter::t(
                layout,
                detail_x + 152.0,
                y + 164.0,
                detail_w - 152.0,
                16.0,
                &format!("ATK {}   DEF {}   MDEF {}", stats.attack_label(), stats.defense, stats.magic_defense),
                F_CAPTION,
                DIM,
            );
            painter::t(
                layout,
                detail_x + 152.0,
                y + 184.0,
                detail_w - 152.0,
                16.0,
                &format!("{}   {}   {}", stats.size, stats.race, stats.element_label()),
                F_CAPTION,
                DIM,
            );
        } else {
            painter::t(
                layout,
                detail_x + 152.0,
                y + 144.0,
                detail_w - 152.0,
                16.0,
                "Stats: not in data\\monster_stats.ron",
                F_CAPTION,
                FAINT,
            );
        }

        // Maps.
        let maps_card = Area {
            left: detail_x,
            top: y + 242.0,
            width: detail_w * 0.46,
            height: HEIGHT - 242.0 - 14.0,
        };
        painter::frame(layout, maps_card.left, maps_card.top, maps_card.width, maps_card.height, 6.0, SUNKEN, BORDER);
        painter::t(layout, maps_card.left + 10.0, maps_card.top + 6.0, maps_card.width - 20.0, 18.0, "Maps", F_BODY, TEXT);

        if entry.maps.is_empty() {
            painter::t(layout, maps_card.left + 10.0, maps_card.top + 28.0, maps_card.width - 20.0, 16.0, "No spawn map in the navigation data.", F_SM, FAINT);
        } else {
            let visible = ((maps_card.height - 34.0) / 16.0).floor() as usize;

            for (index, map) in entry.maps.iter().take(visible).enumerate() {
                painter::t(
                    layout,
                    maps_card.left + 10.0,
                    maps_card.top + 28.0 + index as f32 * 16.0,
                    maps_card.width - 20.0,
                    16.0,
                    map,
                    F_SM,
                    DIM,
                );
            }

            if entry.maps.len() > visible {
                painter::tr(
                    layout,
                    maps_card.left,
                    maps_card.top + maps_card.height - 18.0,
                    maps_card.width - 10.0,
                    16.0,
                    &format!("+{} more", entry.maps.len() - visible),
                    F_SM,
                    FAINT,
                );
            }
        }

        // Drops.
        let drops_card = Area {
            left: detail_x + detail_w * 0.48,
            top: y + 242.0,
            width: detail_w * 0.52,
            height: HEIGHT - 242.0 - 14.0,
        };
        painter::frame(layout, drops_card.left, drops_card.top, drops_card.width, drops_card.height, 6.0, SUNKEN, BORDER);
        painter::t(layout, drops_card.left + 10.0, drops_card.top + 6.0, drops_card.width - 20.0, 18.0, "Drops", F_BODY, TEXT);

        match stats {
            Some(stats) if !stats.drops.is_empty() => {
                let visible = ((drops_card.height - 34.0) / 16.0).floor() as usize;

                for (index, drop) in stats.drops.iter().take(visible).enumerate() {
                    let row_y = drops_card.top + 28.0 + index as f32 * 16.0;
                    painter::t(layout, drops_card.left + 10.0, row_y, drops_card.width - 70.0, 16.0, &drop.name, F_SM, DIM);
                    painter::tr(
                        layout,
                        drops_card.left,
                        row_y,
                        drops_card.width - 10.0,
                        16.0,
                        &format_rate(drop.rate),
                        F_SM,
                        if drop.rate >= 1000 { GOOD } else { FAINT },
                    );
                }

                if stats.drops.len() > visible {
                    painter::tr(
                        layout,
                        drops_card.left,
                        drops_card.top + drops_card.height - 18.0,
                        drops_card.width - 10.0,
                        16.0,
                        &format!("+{} more", stats.drops.len() - visible),
                        F_SM,
                        FAINT,
                    );
                }
            }
            _ => {
                painter::t(layout, drops_card.left + 10.0, drops_card.top + 28.0, drops_card.width - 20.0, 16.0, "No drop data.", F_SM, FAINT);
            }
        }

        // Reference the player level so the field is not dead; the header uses
        // it to note that the guide is independent of the ranking.
        let _ = self.player_level;

        self.finish(area, layout);
    }

    fn finish<'a>(&'a self, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);

            if self.element_id.get().is_some_and(|element_id| layout.is_element_focused(element_id)) {
                layout.register_input_handler(self);
            }
        }
    }
}

fn format_rate(rate: u32) -> String {
    let percent = rate as f32 / 100.0;

    match percent {
        percent if percent >= 10.0 => format!("{percent:.0}%"),
        percent if percent >= 1.0 => format!("{percent:.1}%"),
        _ => format!("{percent:.2}%"),
    }
}

impl ClickHandler<ClientState> for GuidePanel {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };

        match action {
            Action::Select(job_id) => self.selected.set(Some(job_id)),
            Action::FocusSearch => {
                self.focused.set(true);

                if let Some(element_id) = self.element_id.get() {
                    queue.queue(Event::FocusElementPost { element_id });
                }
            }
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::MonsterDatabase }),
            Action::Close => queue.queue(InputEvent::ToggleMonsterDatabaseWindow),
        }
    }
}

impl InputHandler<ClientState> for GuidePanel {
    fn handle_character(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, character: char) {
        if !self.focused.get() {
            return;
        }

        match character {
            '\r' => {
                if let Some(first) = self.results().first() {
                    self.selected.set(Some(first.job_id));
                }
            }
            '\x1b' => {
                self.focused.set(false);
                queue.queue(Event::Unfocus);
            }
            '\x08' => {
                self.query.borrow_mut().pop();
            }
            character if !character.is_control() => self.query.borrow_mut().push(character),
            _ => {}
        }
    }
}

impl Element<ClientState> for GuidePanel {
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
        self.element_id.set(Some(store.get_element_id()));
        self.paint(area, layout);
    }
}

impl CustomWindow<ClientState> for MonsterGuideWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MonsterDatabase)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Monster Guide",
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
            elements: (GuidePanel::new(self.database, self.stats, self.sprite_loader, self.player_level),),
        }
    }
}
