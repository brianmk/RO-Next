//! Guild window, rebuilt as an exact copy of the RO Classic Plus `Guild`
//! screen (860 × 500).
//!
//! Sidebar of five sections (Overview, Members, Ranks, Skills, Notice) with the
//! source palette and geometry. All values come from
//! [`crate::state::guild::Guild`]; the tabs write the selection back to
//! `guild.tab`, so the reopened window remembers it.
//!
//! Approximations: the emblem is a letter fallback (the texture is not painted
//! yet), sidebar icons are painted squares, and the notice is read-only (the
//! source edits it in place).

use std::cell::RefCell;
use std::sync::Arc;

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
use crate::loaders::FontSize;
use crate::state::guild::{
    GUILD_PERMISSION_EXPEL, GUILD_PERMISSION_INVITE, GUILD_PERMISSION_STORAGE, GuildPathExt, GuildTab,
};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

pub struct GuildWindow {
    emblem: Option<Arc<Texture>>,
}

impl GuildWindow {
    pub fn new(emblem: Option<Arc<Texture>>) -> Self {
        Self { emblem }
    }
}

const WIDTH: f32 = 860.0;
const HEIGHT: f32 = 500.0;
const SIDEBAR_WIDTH: f32 = 148.0;
const TITLE_HEIGHT: f32 = 44.0;
const FOOTER_HEIGHT: f32 = 34.0;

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
const F_HEADING: FontSize = FontSize(16.0);

/// 1234567 -> "1,234,567" for EXP and contribution values.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }

    out
}

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Tab(GuildTab),
    Close,
}

struct GuildPanel {
    emblem: Option<Arc<Texture>>,
    hovered: RefCell<Option<Action>>,
}

impl GuildPanel {
    fn new(emblem: Option<Arc<Texture>>) -> Self {
        Self {
            emblem,
            hovered: RefCell::new(None),
        }
    }
}

impl ClickHandler<ClientState> for GuildPanel {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };

        match action {
            Action::Tab(tab) => state.update_value_with(client_state().guild().tab(), move |current| *current = tab),
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::Guild }),
            Action::Close => queue.queue(InputEvent::ToggleGuildWindow),
        }
    }
}

impl Element<ClientState> for GuildPanel {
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

impl GuildPanel {
    fn paint<'a>(&'a self, state: &'a State<ClientState>, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        let guild = state.try_follow_any(client_state().guild());
        let tab = guild.map_or(GuildTab::Overview, |guild| guild.tab);

        self.hovered.replace(None);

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

        painter::frame(layout, x, y, WIDTH, HEIGHT, 10.0, BG, BORDER_BRIGHT);

        // --- titlebar -----------------------------------------------------
        painter::rect(layout, x + 1.0, y + 1.0, WIDTH - 2.0, 43.0, 9.0, RAISED);
        painter::rect(layout, x + 1.0, y + 24.0, WIDTH - 2.0, 20.0, 0.0, RAISED);
        painter::divider(layout, x + 1.0, y + 44.0, WIDTH - 2.0, BORDER);

        painter::t(layout, x + 14.0, y + 8.0, 220.0, 26.0, "Guild", F_HEADING, TEXT);

        if let Some(emblem) = &self.emblem {
            painter::texture(
                layout,
                Area {
                    left: x + 60.0,
                    top: y + 10.0,
                    width: 22.0,
                    height: 22.0,
                },
                emblem.clone(),
            );
        }

        painter::t(
            layout,
            x + 88.0,
            y + 14.0,
            500.0,
            18.0,
            guild.map_or("—", |guild| match guild.name.is_empty() {
                true => "—",
                false => guild.name.as_str(),
            }),
            F_BODY,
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

        // --- sidebar ------------------------------------------------------
        painter::rect(layout, x + 1.0, y + 45.0, SIDEBAR_WIDTH, HEIGHT - TITLE_HEIGHT - FOOTER_HEIGHT - 1.0, 0.0, RAISED);
        painter::rect(
            layout,
            x + SIDEBAR_WIDTH,
            y + 45.0,
            1.0,
            HEIGHT - TITLE_HEIGHT - FOOTER_HEIGHT - 1.0,
            0.0,
            BORDER,
        );

        let mut tab_y = y + 56.0;

        for tab_kind in GuildTab::ALL {
            let rect = Area {
                left: x + 8.0,
                top: tab_y,
                width: SIDEBAR_WIDTH - 16.0,
                height: 32.0,
            };
            let hover = painter::hovered(rect, layout);
            let active = tab == tab_kind;

            if active {
                painter::rect(layout, rect.left, rect.top, rect.width, rect.height, 6.0, SUNKEN);
                painter::rect(layout, rect.left, rect.top, 2.0, rect.height, 1.0, ACCENT);
            } else if hover {
                painter::rect(layout, rect.left, rect.top, rect.width, rect.height, 6.0, BG);
            }

            painter::rect(
                layout,
                rect.left + 10.0,
                rect.top + 11.0,
                10.0,
                10.0,
                2.0,
                if active { ACCENT } else { FAINT },
            );
            painter::t(
                layout,
                rect.left + 28.0,
                rect.top,
                rect.width - 34.0,
                rect.height,
                tab_kind.label(),
                F_BODY,
                if active { TEXT } else if hover { DIM } else { FAINT },
            );

            if !active && hover {
                self.hovered.replace(Some(Action::Tab(tab_kind)));
            }

            tab_y += 36.0;
        }

        // --- content ------------------------------------------------------
        let content = Area {
            left: x + SIDEBAR_WIDTH + 1.0,
            top: y + 45.0,
            width: WIDTH - SIDEBAR_WIDTH - 2.0,
            height: HEIGHT - TITLE_HEIGHT - FOOTER_HEIGHT - 1.0,
        };

        let Some(guild) = guild else {
            painter::tc(
                layout,
                content.left,
                content.top,
                content.width,
                content.height,
                "No guild information loaded.",
                F_BODY,
                FAINT,
            );
            self.finish(layout, area);
            return;
        };

        match tab {
            GuildTab::Overview => self.paint_overview(layout, content, guild),
            GuildTab::Members => self.paint_members(layout, content, guild),
            GuildTab::Ranks => self.paint_ranks(layout, content, guild),
            GuildTab::Skills => self.paint_skills(layout, content, guild),
            GuildTab::Notice => self.paint_notice(layout, content, guild),
        }

        // --- footer -------------------------------------------------------
        painter::divider(layout, x + 1.0, y + HEIGHT - FOOTER_HEIGHT, WIDTH - 2.0, BORDER);
        let hint = match guild.status_message.is_empty() {
            true => "Overview, members, ranks, skills and notice.",
            false => guild.status_message.as_str(),
        };
        painter::t(
            layout,
            x + 14.0,
            y + HEIGHT - FOOTER_HEIGHT,
            600.0,
            FOOTER_HEIGHT,
            hint,
            F_SM,
            FAINT,
        );

        self.finish(layout, area);
    }

    fn finish<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, area: &Area) {
        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);
        }
    }

    fn paint_overview<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        guild: &crate::state::guild::Guild,
    ) {
        let left = content.left + 20.0;
        let top = content.top + 16.0;

        // Emblem: the 24 × 24 guild emblem stretched to 72 px. Nothing is
        // painted while the emblem download has not arrived yet (the frame
        // below stays empty instead of showing a placeholder letter).
        painter::frame(layout, left, top, 72.0, 72.0, 8.0, SUNKEN, BORDER_BRIGHT);

        if let Some(emblem) = &self.emblem {
            painter::texture(
                layout,
                Area {
                    left: left + 12.0,
                    top: top + 12.0,
                    width: 48.0,
                    height: 48.0,
                },
                emblem.clone(),
            );
        }

        // Identity. The emblem sits next to both the guild name and the
        // guild master's character name, as in the source client.
        let name_x = left + 88.0;

        if let Some(emblem) = &self.emblem {
            painter::texture(
                layout,
                Area {
                    left: name_x,
                    top: top + 2.0,
                    width: 22.0,
                    height: 22.0,
                },
                emblem.clone(),
            );
        }

        let name_text_x = name_x + if self.emblem.is_some() { 24.0 } else { 0.0 };
        painter::t(
            layout,
            name_text_x,
            top,
            420.0,
            24.0,
            match guild.name.is_empty() {
                true => "—",
                false => guild.name.as_str(),
            },
            F_HEADING,
            TEXT,
        );
        if let Some(emblem) = &self.emblem {
            painter::texture(
                layout,
                Area {
                    left: name_x,
                    top: top + 24.0,
                    width: 22.0,
                    height: 22.0,
                },
                emblem.clone(),
            );
        }

        painter::t(
            layout,
            name_text_x,
            top + 24.0,
            420.0,
            16.0,
            &format!(
                "Level {} · Master {}",
                guild.level,
                match guild.master_name.is_empty() {
                    true => "—",
                    false => guild.master_name.as_str(),
                }
            ),
            F_SM,
            FAINT,
        );

        let chips = [
            format!("Members {}/{}", guild.members.len(), guild.max_members),
            format!("{} online", guild.online_members),
            format!("Avg Lv {}", guild.average_level),
        ];
        let mut chip_x = name_x;

        for (index, chip) in chips.iter().enumerate() {
            let width = chip.len() as f32 * 5.0 + 18.0;
            painter::frame(layout, chip_x, top + 44.0, width, 18.0, 9.0, SUNKEN, BORDER);
            if index == 1 {
                painter::rect(layout, chip_x + 6.0, top + 51.0, 5.0, 5.0, 2.5, GOOD);
                painter::tc(layout, chip_x + 14.0, top + 44.0, width - 18.0, 18.0, chip, F_SM, DIM);
            } else {
                painter::tc(layout, chip_x, top + 44.0, width, 18.0, chip, F_SM, DIM);
            }
            chip_x += width + 6.0;
        }

        // Stat cards.
        let cards = [
            ("Territory", if guild.manage_land.is_empty() { "—".to_owned() } else { guild.manage_land.clone() }),
            ("Guild EXP", format!("{} / {}", thousands(guild.experience as u64), thousands(guild.max_experience as u64))),
            ("Tax points", guild.points.to_string()),
        ];
        let card_y = top + 84.0;
        let card_w = (content.width - 40.0 - 16.0) / 3.0;

        for (index, (label, value)) in cards.iter().enumerate() {
            let card_x = left + index as f32 * (card_w + 8.0);
            painter::frame(layout, card_x, card_y, card_w, 46.0, 6.0, SUNKEN, BORDER);
            painter::t(layout, card_x + 10.0, card_y + 6.0, card_w - 20.0, 14.0, label, F_SM, FAINT);
            painter::t(layout, card_x + 10.0, card_y + 22.0, card_w - 20.0, 18.0, value, F_NAME, TEXT);
        }

        // Relations.
        let rel_y = card_y + 60.0;
        let rel_w = (content.width - 40.0 - 8.0) / 2.0;

        for (index, (title, hostile)) in [("Allies", false), ("Enemies", true)].iter().enumerate() {
            let rel_x = left + index as f32 * (rel_w + 8.0);
            painter::frame(layout, rel_x, rel_y, rel_w, 152.0, 6.0, SUNKEN, BORDER);
            painter::t(layout, rel_x + 10.0, rel_y + 6.0, rel_w - 20.0, 16.0, title, F_BODY, TEXT);
            painter::t(
                layout,
                rel_x + 10.0,
                rel_y + 22.0,
                rel_w - 20.0,
                13.0,
                "Right-click to change.",
                F_SM,
                FAINT,
            );

            let names: Vec<&str> = guild
                .alliances
                .iter()
                .filter(|alliance| alliance.antagonist == *hostile)
                .map(|alliance| alliance.name.as_str())
                .collect();

            if names.is_empty() {
                painter::t(layout, rel_x + 10.0, rel_y + 44.0, rel_w - 20.0, 16.0, "None", F_SM, FAINT);
            } else {
                let mut row_y = rel_y + 42.0;
                for name in names.iter().take(5) {
                    painter::t(layout, rel_x + 10.0, row_y, rel_w - 20.0, 16.0, name, F_SM, DIM);
                    row_y += 18.0;
                }
            }
        }
    }

    fn paint_members<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        guild: &crate::state::guild::Guild,
    ) {
        let left = content.left + 20.0;
        let top = content.top + 12.0;
        let width = content.width - 40.0;

        painter::t(
            layout,
            left,
            top,
            width,
            16.0,
            "Right-click a member for whisper, leave, or kick.",
            F_SM,
            FAINT,
        );

        let head_y = top + 22.0;
        let columns = [
            ("Member", 0.0, 220.0),
            ("Rank", 220.0, 120.0),
            ("Job", 340.0, 130.0),
            ("Lv", 470.0, 40.0),
            ("Contribution", 510.0, 120.0),
        ];

        for (label, dx, w) in columns {
            painter::t(layout, left + dx, head_y, w, 14.0, label, F_SM, FAINT);
        }
        painter::divider(layout, left, head_y + 16.0, width, BORDER);

        let mut row_y = head_y + 22.0;

        for member in guild.members.iter().take(14) {
            if row_y + 22.0 > content.top + content.height - 12.0 {
                break;
            }

            let rank = guild
                .positions
                .iter()
                .find(|position| position.position_id == member.position_id as u32)
                .map(|position| position.name.as_str())
                .unwrap_or("—");

            painter::t(
                layout,
                left,
                row_y,
                220.0,
                20.0,
                &member.display_name(),
                F_BODY,
                if member.online { TEXT } else { FAINT },
            );
            painter::t(layout, left + 220.0, row_y, 120.0, 20.0, rank, F_SM, DIM);
            painter::t(layout, left + 340.0, row_y, 130.0, 20.0, &crate::state::guild::job_name(member.job_id), F_SM, FAINT);
            painter::t(layout, left + 470.0, row_y, 40.0, 20.0, &member.level.to_string(), F_SM, DIM);
            painter::tr(
                layout,
                left + 510.0,
                row_y,
                120.0,
                20.0,
                &thousands(member.contribution_exp as u64),
                F_SM,
                GOLD,
            );

            painter::divider(layout, left, row_y + 21.0, width, BORDER);
            row_y += 22.0;
        }
    }

    fn paint_ranks<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        guild: &crate::state::guild::Guild,
    ) {
        let left = content.left + 20.0;
        let top = content.top + 12.0;
        let width = content.width - 40.0;

        painter::t(
            layout,
            left,
            top,
            width,
            16.0,
            "Ranks control who can invite, kick, and use the guild storage.",
            F_SM,
            FAINT,
        );

        let head_y = top + 22.0;
        let columns = [
            ("#", 0.0, 30.0),
            ("Title", 30.0, 220.0),
            ("Invite", 250.0, 80.0),
            ("Kick", 330.0, 80.0),
            ("Storage", 410.0, 90.0),
            ("Tax %", 500.0, 60.0),
        ];

        for (label, dx, w) in columns {
            painter::t(layout, left + dx, head_y, w, 14.0, label, F_SM, FAINT);
        }
        painter::divider(layout, left, head_y + 16.0, width, BORDER);

        let mut row_y = head_y + 22.0;

        for position in guild.positions.iter().take(14) {
            let yes = |bit| if position.mode & bit != 0 { "Yes" } else { "No" };

            painter::t(layout, left, row_y, 30.0, 20.0, &position.position_id.to_string(), F_SM, FAINT);
            painter::t(layout, left + 30.0, row_y, 220.0, 20.0, &position.name, F_BODY, TEXT);
            painter::t(layout, left + 250.0, row_y, 80.0, 20.0, yes(GUILD_PERMISSION_INVITE), F_SM, DIM);
            painter::t(layout, left + 330.0, row_y, 80.0, 20.0, yes(GUILD_PERMISSION_EXPEL), F_SM, DIM);
            painter::t(layout, left + 410.0, row_y, 90.0, 20.0, yes(GUILD_PERMISSION_STORAGE), F_SM, DIM);
            painter::tr(layout, left + 500.0, row_y, 60.0, 20.0, &format!("{}%", position.pay_rate), F_SM, GOLD);

            painter::divider(layout, left, row_y + 21.0, width, BORDER);
            row_y += 22.0;
        }
    }

    fn paint_skills<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        guild: &crate::state::guild::Guild,
    ) {
        let left = content.left + 20.0;
        let top = content.top + 12.0;
        let width = content.width - 40.0;

        painter::t(
            layout,
            left,
            top,
            width,
            16.0,
            &format!("Skill points {}", guild.skill_points),
            F_SM,
            DIM,
        );
        painter::divider(layout, left, top + 20.0, width, BORDER);

        let mut row_y = top + 28.0;

        for skill in guild.skills.iter().take(14) {
            painter::t(layout, left, row_y, 360.0, 22.0, &skill.name, F_BODY, TEXT);
            painter::tr(layout, left, row_y, width - 120.0, 22.0, &format!("Lv {}", skill.level), F_SM, GOLD);
            painter::tr(
                layout,
                left,
                row_y,
                width,
                22.0,
                &format!("{} SP", skill.spell_point_cost),
                F_SM,
                FAINT,
            );
            painter::divider(layout, left, row_y + 23.0, width, BORDER);
            row_y += 24.0;
        }

        if guild.skills.is_empty() {
            painter::t(layout, left, row_y, width, 18.0, "No guild skills learned.", F_SM, FAINT);
        }
    }

    fn paint_notice<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        guild: &crate::state::guild::Guild,
    ) {
        let left = content.left + 20.0;
        let top = content.top + 14.0;
        let width = content.width - 40.0;

        painter::t(layout, left, top, 60.0, 14.0, "Title", F_SM, FAINT);
        painter::frame(layout, left, top + 16.0, width, 30.0, 5.0, SUNKEN, BORDER);
        painter::t(
            layout,
            left + 8.0,
            top + 16.0,
            width - 16.0,
            30.0,
            &guild.notice_subject,
            F_BODY,
            TEXT,
        );

        painter::t(layout, left, top + 58.0, 80.0, 14.0, "Message", F_SM, FAINT);
        painter::frame(layout, left, top + 74.0, width, content.height - 110.0, 6.0, SUNKEN, BORDER);
        painter::paragraph(
            layout,
            Area {
                left: left + 8.0,
                top: top + 8.0 + 74.0,
                width: width - 16.0,
                height: content.height - 126.0,
            },
            &guild.notice,
            F_BODY,
            DIM,
        );
    }
}

impl CustomWindow<ClientState> for GuildWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Guild)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Guild",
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
            elements: (GuildPanel::new(self.emblem),),
        }
    }
}
