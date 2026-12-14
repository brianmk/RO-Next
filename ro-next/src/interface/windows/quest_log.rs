//! Quest log, rebuilt from the RO Classic Plus `QuestV1` menu.
//!
//! Layout: titlebar, a left menu (Active / Inactive / All) and the quest list
//! on the right. Each row shows the quest id and one line per objective with
//! its kill count and a thin progress bar.
//!
//! The server's `ZC_QUEST_LIST` carries objective names, not quest titles, so
//! the row title stays `Quest #<id>` (same data limit as the previous window).

use std::cell::{Cell, RefCell};

use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::State;

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::painter;
use crate::interface::windows::WindowClass;
use crate::loaders::FontSize;
use crate::state::quest_log::QuestLog;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const WIDTH: f32 = 520.0;
const HEIGHT: f32 = 380.0;
const TITLE_HEIGHT: f32 = 44.0;
const MENU_WIDTH: f32 = 128.0;
const FOOTER_HEIGHT: f32 = 32.0;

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
const F_HEADING: FontSize = FontSize(15.0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    Active,
    Inactive,
    All,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Inactive => "Inactive",
            Self::All => "All",
        }
    }

    fn from_index(index: u8) -> Self {
        match index {
            1 => Self::Inactive,
            2 => Self::All,
            _ => Self::Active,
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Filter(Filter),
    Close,
}

pub struct QuestWindow;

struct QuestPanel {
    hovered: RefCell<Option<Action>>,
    filter: Cell<u8>,
}

impl QuestPanel {
    fn new() -> Self {
        Self {
            hovered: RefCell::new(None),
            filter: Cell::new(0),
        }
    }
}

impl ClickHandler<ClientState> for QuestPanel {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };

        match action {
            Action::Filter(filter) => self.filter.set(match filter {
                Filter::Active => 0,
                Filter::Inactive => 1,
                Filter::All => 2,
            }),
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::Quest }),
            Action::Close => queue.queue(InputEvent::ToggleQuestWindow),
        }
    }
}

impl Element<ClientState> for QuestPanel {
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

impl QuestPanel {
    fn paint<'a>(&'a self, state: &'a State<ClientState>, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        let log: &QuestLog = state.follow(client_state().quest_log());
        let filter = Filter::from_index(self.filter.get());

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
            height: 44.0,
        };
        if painter::hovered(drag_area, layout) {
            self.hovered.replace(Some(Action::Drag));
        }

        painter::frame(layout, x, y, WIDTH, HEIGHT, 10.0, BG, BORDER_BRIGHT);

        // Titlebar.
        painter::rect(layout, x + 1.0, y + 1.0, WIDTH - 2.0, TITLE_HEIGHT - 1.0, 9.0, RAISED);
        painter::rect(layout, x + 1.0, y + 26.0, WIDTH - 2.0, 18.0, 0.0, RAISED);
        painter::divider(layout, x + 1.0, y + TITLE_HEIGHT, WIDTH - 2.0, BORDER);

        painter::t(layout, x + 14.0, y + 8.0, 260.0, 26.0, "Quests", F_HEADING, TEXT);
        painter::t(layout, x + 92.0, y + 14.0, 220.0, 18.0, "Quest log", F_CAPTION, FAINT);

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

        // Left menu.
        painter::rect(
            layout,
            x + 1.0,
            y + TITLE_HEIGHT + 1.0,
            MENU_WIDTH,
            HEIGHT - TITLE_HEIGHT - FOOTER_HEIGHT - 2.0,
            0.0,
            RAISED,
        );
        painter::rect(
            layout,
            x + MENU_WIDTH,
            y + TITLE_HEIGHT + 1.0,
            1.0,
            HEIGHT - TITLE_HEIGHT - FOOTER_HEIGHT - 2.0,
            0.0,
            BORDER,
        );

        let counts = [log.active().count(), log.inactive().count(), log.all().count()];
        let mut item_y = y + TITLE_HEIGHT + 12.0;

        for (index, filter_kind) in [Filter::Active, Filter::Inactive, Filter::All].iter().enumerate() {
            let rect = Area {
                left: x + 8.0,
                top: item_y,
                width: MENU_WIDTH - 16.0,
                height: 32.0,
            };
            let hover = painter::hovered(rect, layout);
            let active = filter == *filter_kind;

            if active {
                painter::rect(layout, rect.left, rect.top, rect.width, rect.height, 6.0, SUNKEN);
                painter::rect(layout, rect.left, rect.top, 2.0, rect.height, 1.0, ACCENT);
            } else if hover {
                painter::rect(layout, rect.left, rect.top, rect.width, rect.height, 6.0, BG);
            }

            painter::t(
                layout,
                rect.left + 12.0,
                rect.top,
                rect.width - 40.0,
                rect.height,
                filter_kind.label(),
                F_BODY,
                if active { TEXT } else if hover { DIM } else { FAINT },
            );
            painter::tr(
                layout,
                rect.left,
                rect.top,
                rect.width - 12.0,
                rect.height,
                &counts[index].to_string(),
                F_SM,
                if active { GOLD } else { FAINT },
            );

            if !active && hover {
                self.hovered.replace(Some(Action::Filter(*filter_kind)));
            }

            item_y += 36.0;
        }

        // Right list.
        let list = Area {
            left: x + MENU_WIDTH + 1.0,
            top: y + TITLE_HEIGHT + 1.0,
            width: WIDTH - MENU_WIDTH - 2.0,
            height: HEIGHT - TITLE_HEIGHT - FOOTER_HEIGHT - 2.0,
        };

        let entries: Vec<_> = match filter {
            Filter::Active => log.active().collect(),
            Filter::Inactive => log.inactive().collect(),
            Filter::All => log.all().collect(),
        };

        if entries.is_empty() {
            painter::tc(
                layout,
                list.left,
                list.top,
                list.width,
                list.height,
                match filter {
                    Filter::Active => "No active quests.",
                    Filter::Inactive => "No finished quests.",
                    Filter::All => "No quests.",
                },
                F_BODY,
                FAINT,
            );
        } else {
            layout.with_clip(list, |layout| {
                let mut row_y = list.top + 8.0;

                for entry in &entries {
                    let row_height = 26.0 + entry.objectives.len().max(1) as f32 * 16.0;

                    if row_y + row_height > list.top + list.height - 4.0 {
                        break;
                    }

                    painter::frame(
                        layout,
                        list.left + 8.0,
                        row_y,
                        list.width - 16.0,
                        row_height,
                        6.0,
                        SUNKEN,
                        BORDER,
                    );

                    painter::t(
                        layout,
                        list.left + 18.0,
                        row_y + 3.0,
                        list.width - 100.0,
                        18.0,
                        &format!("Quest #{}", entry.quest_id),
                        F_NAME,
                        if entry.active { TEXT } else { DIM },
                    );
                    painter::tr(
                        layout,
                        list.left + 8.0,
                        row_y + 3.0,
                        list.width - 30.0,
                        18.0,
                        if entry.active { "Active" } else { "Done" },
                        F_SM,
                        if entry.active { GOOD } else { FAINT },
                    );

                    let mut line_y = row_y + 22.0;

                    for objective in &entry.objectives {
                        let fraction = match objective.total {
                            0 => 0.0,
                            total => (objective.current as f32 / total as f32).clamp(0.0, 1.0),
                        };

                        painter::t(
                            layout,
                            list.left + 18.0,
                            line_y,
                            list.width - 120.0,
                            14.0,
                            &objective.name,
                            F_SM,
                            DIM,
                        );
                        painter::tr(
                            layout,
                            list.left + 18.0,
                            line_y,
                            list.width - 36.0,
                            14.0,
                            &format!("{}/{}", objective.current, objective.total),
                            F_SM,
                            FAINT,
                        );
                        painter::rect(
                            layout,
                            list.left + 18.0,
                            line_y + 13.0,
                            list.width - 36.0,
                            3.0,
                            1.5,
                            BG,
                        );
                        painter::rect(
                            layout,
                            list.left + 18.0,
                            line_y + 13.0,
                            (list.width - 36.0) * fraction,
                            3.0,
                            1.5,
                            ACCENT,
                        );
                        line_y += 16.0;
                    }

                    if entry.objectives.is_empty() {
                        painter::t(
                            layout,
                            list.left + 18.0,
                            row_y + 22.0,
                            list.width - 36.0,
                            14.0,
                            "No objectives",
                            F_SM,
                            FAINT,
                        );
                    }

                    row_y += row_height + 6.0;
                }
            });
        }

        // Footer.
        painter::divider(layout, x + 1.0, y + HEIGHT - FOOTER_HEIGHT, WIDTH - 2.0, BORDER);
        painter::t(
            layout,
            x + 14.0,
            y + HEIGHT - FOOTER_HEIGHT,
            WIDTH - 28.0,
            FOOTER_HEIGHT,
            "Quest titles are not sent by the server; rows show the quest id.",
            F_SM,
            FAINT,
        );

        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);
        }
    }
}

impl CustomWindow<ClientState> for QuestWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Quest)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Quests",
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
            elements: (QuestPanel::new(),),
        }
    }
}
