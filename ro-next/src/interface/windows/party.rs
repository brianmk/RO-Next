//! Party window and party invitation prompt for the 2019 rAthena party system.
//!
//! The window has two sections:
//!
//! * the roster: a fixed 12 slot list (the 2019 server limit) fed from
//!   `state::party::Party`. Every slot shows the member name,
//!   leader/offline/dead markers and the HP bar known from
//!   `ZC_NOTIFY_HP_TO_GROUPM` (0x080E), plus the party settings (EXP share
//!   `CZ_GROUPINFO_CHANGE_V2` 0x07D7 and leader change `CZ_CHANGE_GROUP_MASTER`
//!   0x07DA), and
//! * the party-booking board ("party search" / LFG): register/search/update/
//!   delete advertisements (0x0802/0x0804/0x0806/0x0808) and show the server
//!   results (0x0803/0x0805/0x0807/0x0809/0x080A/0x080B). Incoming join
//!   requests (0x0AE7) and the leader reply (0x0AF8) are shown for servers with
//!   `PACKETVER >= 20191204`; the CondaRO 20190605 server does not send them.
//!
//! The roster is rendered by a custom element instead of a macro generated list
//! because the party size is dynamic and each row needs a text + bar layout.

use std::cell::{Cell, RefCell};

use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::id::ElementId;
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, Event, EventQueue, InputHandler};
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::{HorizontalAlignment, VerticalAlignment};
use ro_next_interface::window::{CustomWindow, Window, WindowThemePathExt};
use rust_state::{Path, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::interface::painter;
use crate::loaders::{FontSize, OverflowBehavior};
use crate::state::localization::{LocalizationPathExt, UiTextsPathExt};
use crate::state::party::{Party, PartyInvitePrompt, PartyPathExt};
use crate::state::theme::{DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};
/// Custom element that renders the text of the party invitation prompt.
pub struct PartyInviteText<A> {
    invite_path: A,
    text: String,
}

impl<A> PartyInviteText<A>
where
    A: Path<ClientState, Option<PartyInvitePrompt>>,
{
    pub fn new(invite_path: A) -> Self {
        Self {
            invite_path,
            text: String::new(),
        }
    }
}

impl<A> Element<ClientState> for PartyInviteText<A>
where
    A: Path<ClientState, Option<PartyInvitePrompt>>,
{
    type LayoutInfo = Area;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        self.text = match state.follow(self.invite_path) {
            Some(invite) => state
                .get(&client_state().localization().ui().party_invitation_text())
                .replace("{}", &invite.party_name),
            None => state.get(&client_state().localization().ui().party_no_invitation_text()).clone(),
        };

        with_single_resolver(resolvers, |resolver| resolver.with_height(34.0))
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let color = *state.get(&client_theme().window().title_color());
        let row_font_size = *state.get(&client_theme().tokens().typography().font_body_lg());

        layout.add_text(
            *layout_info,
            &self.text,
            row_font_size,
            color,
            color,
            HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
            VerticalAlignment::Center { offset: 0.0 },
            OverflowBehavior::LineBreak,
        );
    }
}

/// Dynamic list of party-booking advertisements.
///
pub struct PartyWindow {
    height: f32,
}

impl PartyWindow {
    pub fn new(member_count: usize) -> Self {
        Self {
            height: Self::height_for(member_count),
        }
    }

    /// 48 px titlebar + tabs + chips + invite row + one card per member
    /// (42 px) + open slot + 44 px actions, clamped to the screen.
    fn height_for(member_count: usize) -> f32 {
        panel_height(member_count)
    }
}

/// Window height for `member_count` roster cards, clamped to 300..620 px.
fn panel_height(member_count: usize) -> f32 {
    let content = 8.0 + 26.0 + 34.0 + member_count as f32 * 42.0 + 30.0 + 8.0;
    (48.0 + 36.0 + content + 44.0).clamp(300.0, 620.0)
}

const PARTY_WIDTH: f32 = 320.0;

// Source palette (PartyFriendsCustom): #1a1f28 base, #1f2530 raised, #8ec5ff
// accent, #e8b64c gold, red party HP. Literal on purpose, like the Stats copy.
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
const HP_RED: Color = Color::rgb_u8(208, 70, 63);

const F_SM: FontSize = FontSize(9.0);
const F_CAPTION: FontSize = FontSize(10.0);
const F_BODY: FontSize = FontSize(11.0);
const F_NAME: FontSize = FontSize(12.0);
const F_TITLE: FontSize = FontSize(13.0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PartyTab {
    Friends,
    Party,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextField {
    Create,
    Invite,
}

#[derive(Clone, Copy)]
enum Action {
    Drag,
    Tab(PartyTab),
    Lock,
    Close,
    Create,
    Invite,
    Leave,
    Setup,
    Focus(TextField),
}

struct PartyPanel {
    hovered: RefCell<Option<Action>>,
    tab: Cell<PartyTab>,
    locked: Cell<bool>,
    focused_field: Cell<Option<TextField>>,
    element_id: Cell<Option<ElementId>>,
    create_text: RefCell<String>,
    invite_text: RefCell<String>,
}

impl PartyPanel {
    fn new() -> Self {
        Self {
            hovered: RefCell::new(None),
            tab: Cell::new(PartyTab::Party),
            locked: Cell::new(false),
            focused_field: Cell::new(None),
            element_id: Cell::new(None),
            create_text: RefCell::new(String::new()),
            invite_text: RefCell::new(String::new()),
        }
    }

    fn submit(&self, queue: &mut EventQueue<ClientState>, field: TextField) {
        match field {
            TextField::Create => {
                let name = self.create_text.borrow().trim().to_owned();
                if !name.is_empty() {
                    queue.queue(InputEvent::CreateParty { name });
                    self.create_text.borrow_mut().clear();
                }
            }
            TextField::Invite => {
                let name = self.invite_text.borrow().trim().to_owned();
                if !name.is_empty() {
                    queue.queue(InputEvent::InviteToParty { name });
                    self.invite_text.borrow_mut().clear();
                }
            }
        }

        self.focused_field.set(None);
        queue.queue(Event::Unfocus);
    }
}

impl ClickHandler<ClientState> for PartyPanel {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let Some(action) = *self.hovered.borrow() else {
            return;
        };


        match action {
            Action::Tab(tab) => self.tab.set(tab),
            Action::Lock => self.locked.set(!self.locked.get()),
            Action::Drag => queue.queue(InputEvent::BeginWindowDrag { class: WindowClass::Party }),
            Action::Close => queue.queue(InputEvent::TogglePartyWindow),
            Action::Leave => queue.queue(InputEvent::LeaveParty),
            Action::Setup => queue.queue(InputEvent::TogglePartySettingsWindow),
            Action::Create => self.submit(queue, TextField::Create),
            Action::Invite => self.submit(queue, TextField::Invite),
            Action::Focus(field) => {
                self.focused_field.set(Some(field));

                if let Some(element_id) = self.element_id.get() {
                    queue.queue(Event::FocusElementPost { element_id });
                }
            }
        }
    }
}

impl InputHandler<ClientState> for PartyPanel {
    fn handle_character(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, character: char) {
        let Some(field) = self.focused_field.get() else {
            return;
        };


        let text = match field {
            TextField::Create => &self.create_text,
            TextField::Invite => &self.invite_text,
        };

        match character {
            '\r' => self.submit(queue, field),
            '\x1b' => {
                self.focused_field.set(None);
                queue.queue(Event::Unfocus);
            }
            '\x08' => {
                text.borrow_mut().pop();
            }
            character if !character.is_control() => text.borrow_mut().push(character),
            _ => {}
        }
    }
}

impl Element<ClientState> for PartyPanel {
    type LayoutInfo = Area;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        let members = state
            .try_follow_any(client_state().party())
            .map_or(1, |party| party.members.len().max(1));

        with_single_resolver(resolvers, |resolver| resolver.with_height(panel_height(members)))
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        area: &'a Area,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        self.element_id.set(Some(store.get_element_id()));
        self.paint(state, area, layout);
    }
}

impl PartyPanel {
    fn paint<'a>(&'a self, state: &'a State<ClientState>, area: &'a Area, layout: &mut WindowLayout<'a, ClientState>) {
        let party = state.try_follow_any(client_state().party());
        let in_party = party.is_some_and(|party| party.is_in_party());
        let tab = self.tab.get();
        let locked = self.locked.get();
        let friends = state.follow(client_state().friend_list());
        let friend_online = state.follow(client_state().friend_online());
        let element_id = self.element_id.get();

        self.hovered.replace(None);

        let x = area.left;
        let y = area.top;

        // Dragging: painted windows have no framework title area, so the
        // painted title bar starts the window move itself. Buttons painted
        // below overwrite this action when they are hovered.
        let drag_area = Area {
            left: x,
            top: y,
            width: PARTY_WIDTH,
            height: 48.0,
        };
        if painter::hovered(drag_area, layout) {
            self.hovered.replace(Some(Action::Drag));
        }
        let height = area.height;

        painter::frame(layout, x, y, PARTY_WIDTH, height, 10.0, BG, BORDER);

        // --- titlebar -----------------------------------------------------
        painter::rect(layout, x + 1.0, y + 1.0, PARTY_WIDTH - 2.0, 47.0, 9.0, RAISED);
        painter::rect(layout, x + 1.0, y + 26.0, PARTY_WIDTH - 2.0, 22.0, 0.0, RAISED);
        painter::divider(layout, x + 1.0, y + 48.0, PARTY_WIDTH - 2.0, BORDER);

        let title = match (tab, party) {
            (PartyTab::Friends, _) => "Friends".to_owned(),
            (PartyTab::Party, Some(party)) if !party.name.is_empty() => format!("Party  {}", party.name),
            _ => "Party".to_owned(),
        };
        let subtitle = match tab {
            PartyTab::Friends => format!("{}/40 friends", friends.len()),
            PartyTab::Party => format!("{}/12 members", party.map_or(0, |party| party.members.len())),
        };

        painter::t(layout, x + 12.0, y + 7.0, 190.0, 18.0, &title, F_TITLE, TEXT);
        painter::t(layout, x + 12.0, y + 25.0, 190.0, 14.0, &subtitle, F_SM, FAINT);

        // Lock.
        let lock_rect = Area {
            left: x + PARTY_WIDTH - 96.0,
            top: y + 13.0,
            width: 46.0,
            height: 22.0,
        };
        let lock_hover = painter::hovered(lock_rect, layout);
        painter::frame(
            layout,
            lock_rect.left,
            lock_rect.top,
            lock_rect.width,
            lock_rect.height,
            5.0,
            if lock_hover { RAISED } else { SUNKEN },
            if locked { ACCENT } else { BORDER },
        );
        painter::tc(
            layout,
            lock_rect.left,
            lock_rect.top,
            lock_rect.width,
            lock_rect.height,
            if locked { "Unlock" } else { "Lock" },
            F_SM,
            if locked { ACCENT } else { DIM },
        );
        if lock_hover {
            self.hovered.replace(Some(Action::Lock));
        }

        // Close.
        let close_rect = Area {
            left: x + PARTY_WIDTH - 42.0,
            top: y + 13.0,
            width: 22.0,
            height: 22.0,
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
        let tabs = [(PartyTab::Friends, "Friends"), (PartyTab::Party, "Party")];
        let mut tab_x = x + 12.0;

        for (kind, label) in tabs {
            let rect = Area {
                left: tab_x,
                top: y + 53.0,
                width: 90.0,
                height: 26.0,
            };
            let hover = painter::hovered(rect, layout);
            let active = tab == kind;

            if active {
                painter::rect(layout, rect.left, rect.top, rect.width, rect.height, 5.0, RAISED);
                painter::rect(layout, rect.left, rect.top, rect.width, 2.0, 0.0, ACCENT);
            }

            painter::tc(
                layout,
                rect.left,
                rect.top,
                rect.width,
                rect.height,
                label,
                F_BODY,
                if active { TEXT } else if hover { DIM } else { FAINT },
            );

            if !active && hover {
                self.hovered.replace(Some(Action::Tab(kind)));
            }

            tab_x += 96.0;
        }

        // --- content ------------------------------------------------------
        let content = Area {
            left: x + 1.0,
            top: y + 84.0,
            width: PARTY_WIDTH - 2.0,
            height: height - 84.0 - 44.0,
        };

        match tab {
            PartyTab::Friends => self.paint_friends(layout, content, friends, friend_online),
            PartyTab::Party => self.paint_party(layout, content, party, in_party, element_id),
        }

        // --- actions ------------------------------------------------------
        painter::divider(layout, x + 1.0, y + height - 44.0, PARTY_WIDTH - 2.0, BORDER);

        let mut button_x = x + 12.0;

        if tab == PartyTab::Party && in_party {
            for (label, action) in [("Leave", Action::Leave), ("Party setup", Action::Setup)] {
                let width = match action {
                    Action::Setup => 92.0,
                    _ => 62.0,
                };
                let rect = Area {
                    left: button_x,
                    top: y + height - 36.0,
                    width,
                    height: 28.0,
                };
                let hover = painter::hovered(rect, layout);

                painter::frame(
                    layout,
                    rect.left,
                    rect.top,
                    rect.width,
                    rect.height,
                    5.0,
                    if hover { RAISED } else { BG },
                    if hover { ACCENT } else { BORDER },
                );
                painter::tc(
                    layout,
                    rect.left,
                    rect.top,
                    rect.width,
                    rect.height,
                    label,
                    F_SM,
                    DIM,
                );

                if hover {
                    self.hovered.replace(Some(action));
                }

                button_x += width + 6.0;
            }
        }

        if painter::consume_hover(*area, layout) {
            layout.register_click_handler(MouseButton::Left, self);

            if element_id.is_some_and(|element_id| layout.is_element_focused(element_id)) {
                layout.register_input_handler(self);
            }
        }
    }

    fn paint_friends<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        friends: &[ragnarok_packets::Friend],
        online: &[bool],
    ) {
        if friends.is_empty() {
            painter::tc(
                layout,
                content.left,
                content.top + 40.0,
                content.width,
                40.0,
                "No friends yet",
                F_BODY,
                FAINT,
            );
            return;
        }

        let mut row_y = content.top + 12.0;

        layout.with_clip(content, |layout| {
            for (index, friend) in friends.iter().enumerate() {
                if row_y + 26.0 > content.top + content.height {
                    break;
                }

                let is_online = online.get(index).copied().unwrap_or(false);
                let row = Area {
                    left: content.left + 10.0,
                    top: row_y,
                    width: content.width - 20.0,
                    height: 24.0,
                };

                painter::rect(layout, row.left, row.top, row.width, row.height, 4.0, SUNKEN);
                painter::rect(
                    layout,
                    row.left + 6.0,
                    row.top + 9.0,
                    5.0,
                    5.0,
                    2.5,
                    if is_online { ACCENT } else { FAINT },
                );
                painter::t(
                    layout,
                    row.left + 16.0,
                    row.top,
                    row.width - 24.0,
                    row.height,
                    &friend.name,
                    F_BODY,
                    if is_online { TEXT } else { FAINT },
                );

                row_y += 28.0;
            }
        });
    }

    fn paint_party<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        content: Area,
        party: Option<&'a Party>,
        in_party: bool,
        element_id: Option<ElementId>,
    ) {
        let party = party.filter(|party| in_party);
        let mut top = content.top + 8.0;

        if let Some(party) = party {
            let chips = [
                match party.experience_option {
                    1 => "EXP: Even".to_owned(),
                    _ => "EXP: Each".to_owned(),
                },
                format!("Loot: {}", if party.item_pickup { "Each" } else { "Solo" }),
                format!("Split: {}", if party.item_share { "Party" } else { "Solo" }),
            ];

            let mut chip_x = content.left + 10.0;

            for chip in chips {
                let width = chip.len() as f32 * 5.2 + 14.0;
                painter::frame(layout, chip_x, top, width, 18.0, 9.0, SUNKEN, BORDER);
                painter::tc(layout, chip_x, top, width, 18.0, &chip, F_SM, DIM);
                chip_x += width + 5.0;
            }

            top += 26.0;

            // Invite field.
            self.paint_text_field(
                layout,
                Area {
                    left: content.left + 10.0,
                    top,
                    width: content.width - 86.0,
                    height: 26.0,
                },
                "Invite name…",
                &self.invite_text,
                TextField::Invite,
                element_id,
            );

            let invite_rect = Area {
                left: content.left + content.width - 70.0,
                top,
                width: 58.0,
                height: 26.0,
            };
            let hover = painter::hovered(invite_rect, layout);
            painter::frame(
                layout,
                invite_rect.left,
                invite_rect.top,
                invite_rect.width,
                invite_rect.height,
                5.0,
                if hover { RAISED } else { BG },
                if hover { ACCENT } else { BORDER },
            );
            painter::tc(
                layout,
                invite_rect.left,
                invite_rect.top,
                invite_rect.width,
                invite_rect.height,
                "Invite",
                F_SM,
                DIM,
            );
            if hover {
                self.hovered.replace(Some(Action::Invite));
            }

            top += 34.0;

            // Member cards.
            let list = Area {
                left: content.left,
                top,
                width: content.width,
                height: content.top + content.height - top - 8.0,
            };

            layout.with_clip(list, |layout| {
                let mut row_y = top + 2.0;

                for member in &party.members {
                    if row_y + 40.0 > list.top + list.height + 40.0 {
                        break;
                    }

                    painter::frame(
                        layout,
                        list.left + 10.0,
                        row_y,
                        list.width - 20.0,
                        38.0,
                        6.0,
                        SUNKEN,
                        BORDER,
                    );

                    painter::t(
                        layout,
                        list.left + 18.0,
                        row_y + 3.0,
                        list.width - 90.0,
                        16.0,
                        &match member.online {
                            true => member.name.clone(),
                            false => format!("{} (offline)", member.name),
                        },
                        F_NAME,
                        if member.dead || !member.online { FAINT } else { TEXT },
                    );
                    painter::tr(
                        layout,
                        list.left + 10.0,
                        row_y + 3.0,
                        list.width - 36.0,
                        16.0,
                        &format!("Lv {}", member.base_level),
                        F_CAPTION,
                        GOLD,
                    );

                    let fraction = member.health_fraction().unwrap_or(0.0);
                    let bar = Area {
                        left: list.left + 18.0,
                        top: row_y + 30.0,
                        width: list.width - 36.0,
                        height: 5.0,
                    };

                    painter::rect(layout, bar.left, bar.top, bar.width, bar.height, 2.5, BG);
                    painter::rect(
                        layout,
                        bar.left,
                        bar.top,
                        (bar.width * fraction).max(if fraction > 0.0 { 5.0 } else { 0.0 }),
                        bar.height,
                        2.5,
                        HP_RED,
                    );

                    if let (Some(hp), Some(max_hp)) = (member.health_points, member.maximum_health_points) {
                        painter::tr(
                            layout,
                            list.left + 10.0,
                            row_y + 18.0,
                            list.width - 32.0,
                            11.0,
                            &format!("{hp}/{max_hp}"),
                            F_SM,
                            DIM,
                        );
                    }

                    row_y += 42.0;
                }

                // One open slot, like the source's dashed placeholder.
                painter::frame(
                    layout,
                    list.left + 10.0,
                    row_y,
                    list.width - 20.0,
                    30.0,
                    5.0,
                    BG,
                    BORDER,
                );
                painter::tc(
                    layout,
                    list.left + 10.0,
                    row_y,
                    list.width - 20.0,
                    30.0,
                    "open slot",
                    F_SM,
                    FAINT,
                );
            });

            return;
        }

        // Not in a party: name field + create button.
        self.paint_text_field(
            layout,
            Area {
                left: content.left + 10.0,
                top,
                width: content.width - 86.0,
                height: 26.0,
            },
            "Party name…",
            &self.create_text,
            TextField::Create,
            element_id,
        );

        let create_rect = Area {
            left: content.left + content.width - 70.0,
            top,
            width: 60.0,
            height: 26.0,
        };
        let hover = painter::hovered(create_rect, layout);
        painter::frame(
            layout,
            create_rect.left,
            create_rect.top,
            create_rect.width,
            create_rect.height,
            5.0,
            if hover { RAISED } else { BG },
            if hover { ACCENT } else { BORDER },
        );
        painter::tc(
            layout,
            create_rect.left,
            create_rect.top,
            create_rect.width,
            create_rect.height,
            "Create",
            F_SM,
            ACCENT,
        );
        if hover {
            self.hovered.replace(Some(Action::Create));
        }

        painter::t(
            layout,
            content.left + 10.0,
            top + 34.0,
            content.width - 20.0,
            30.0,
            "Create a party or wait for an invitation.",
            F_SM,
            FAINT,
        );
    }

    fn paint_text_field<'a>(
        &'a self,
        layout: &mut WindowLayout<'a, ClientState>,
        area: Area,
        ghost: &str,
        text: &RefCell<String>,
        field: TextField,
        element_id: Option<ElementId>,
    ) {
        let focused = self.focused_field.get() == Some(field)
            && element_id.is_some_and(|element_id| layout.is_element_focused(element_id));
        let hover = painter::hovered(area, layout);

        painter::frame(
            layout,
            area.left,
            area.top,
            area.width,
            area.height,
            5.0,
            SUNKEN,
            if focused || hover { ACCENT } else { BORDER },
        );

        let value = text.borrow();
        painter::t(
            layout,
            area.left + 8.0,
            area.top,
            area.width - 16.0,
            area.height,
            if value.is_empty() { ghost } else { value.as_str() },
            F_BODY,
            if value.is_empty() { FAINT } else { TEXT },
        );
        drop(value);

        if hover || focused {
            self.hovered.replace(Some(Action::Focus(field)));
        }
    }
}

impl CustomWindow<ClientState> for PartyWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Party)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Party",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            resizable: false,
            skinned: false,
            title_height: 0.0,
            minimum_width: PARTY_WIDTH,
            maximum_width: PARTY_WIDTH,
            minimum_height: 300.0,
            maximum_height: 620.0,
            elements: (PartyPanel::new(),),
        }
    }
}

/// Prompt that asks the player to accept or reject a party invitation.
pub struct PartyInviteWindow<A> {
    invite_path: A,
}

impl<A> PartyInviteWindow<A> {
    pub fn new(invite_path: A) -> Self {
        Self { invite_path }
    }
}

impl<A> CustomWindow<ClientState> for PartyInviteWindow<A>
where
    A: Path<ClientState, Option<PartyInvitePrompt>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyInvite)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let invite_path = self.invite_path;

        let accept_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some(invite) = state.get(&invite_path) {
                queue.queue(InputEvent::AcceptPartyInvite { party_id: invite.party_id });
            }
        };

        let reject_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some(invite) = state.get(&invite_path) {
                queue.queue(InputEvent::RejectPartyInvite { party_id: invite.party_id });
            }
        };

        window! {
            title: client_state().localization().party_invitation_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            minimum_width: 380.0,
            maximum_width: 380.0,
            elements: (
                PartyInviteText::new(invite_path),
                split! {
                    gaps: 8.0,
                    children: (
                        button! {
                            text: client_state().localization().accept_button_text(),
                            event: accept_action,
                        },
                        button! {
                            text: client_state().localization().reject_button_text(),
                            event: reject_action,
                        },
                    ),
                },
            ),
        }
    }
}
