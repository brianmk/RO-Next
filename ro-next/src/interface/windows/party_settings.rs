//! Party settings window (opened from the party window's "Settings" button).
//!
//! Holds the leader-only controls that used to live inline in the roster window:
//! EXP sharing (`CZ_GROUPINFO_CHANGE_V2` 0x07D7), the item pickup/sharing rules
//! and the leader transfer (`CZ_CHANGE_GROUP_MASTER` 0x07DA).

use ragnarok_packets::NAME_LENGTH;
use ro_next_interface::components::text_box::DefaultHandler;
use ro_next_interface::prelude::ComputedSelector;
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, Selector, State};

use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::party::PartyPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

fn settings_disabled() -> impl Selector<ClientState, bool> {
    ComputedSelector::<_, bool>::new_default(|state: &ClientState| {
        let player_name = client_state().player_name().follow_safe(state);
        let party = client_state().party().follow_safe(state);
        !party.is_leader(player_name)
    })
}

fn experience_text() -> impl Selector<ClientState, String> {
    ComputedSelector::<_, String>::new_default(
        |state: &ClientState| match client_state().party().follow_safe(state).experience_option {
            1 => "EXP sharing: even share".to_owned(),
            2 => "EXP sharing: fixed by the server".to_owned(),
            _ => "EXP sharing: each take".to_owned(),
        },
    )
}

fn item_pickup_text() -> impl Selector<ClientState, String> {
    ComputedSelector::<_, String>::new_default(
        |state: &ClientState| match client_state().party().follow_safe(state).item_pickup {
            true => "Item pickup: even share".to_owned(),
            false => "Item pickup: each take".to_owned(),
        },
    )
}

fn item_share_text() -> impl Selector<ClientState, String> {
    ComputedSelector::<_, String>::new_default(
        |state: &ClientState| match client_state().party().follow_safe(state).item_share {
            true => "Item sharing: on".to_owned(),
            false => "Item sharing: off".to_owned(),
        },
    )
}

pub struct PartySettingsWindow;

impl CustomWindow<ClientState> for PartySettingsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartySettings)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let leader_input_path = client_state().party().leader_name_input();

        let leader_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.get(&leader_input_path).trim().to_owned();

            if !name.is_empty() {
                state.update_value_with(leader_input_path, |input: &mut String| input.clear());
                queue.queue(InputEvent::ChangePartyLeader { name });
            }
        };

        let exp_even_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let party = state.follow(client_state().party());
            queue.queue(InputEvent::ChangePartyOption {
                experience_option: 1,
                item_pickup: party.item_pickup,
                item_share: party.item_share,
            });
        };

        let exp_each_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let party = state.follow(client_state().party());
            queue.queue(InputEvent::ChangePartyOption {
                experience_option: 0,
                item_pickup: party.item_pickup,
                item_share: party.item_share,
            });
        };

        let item_pickup_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let party = state.follow(client_state().party());
            queue.queue(InputEvent::ChangePartyOption {
                experience_option: party.experience_option,
                item_pickup: !party.item_pickup,
                item_share: party.item_share,
            });
        };

        let item_share_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let party = state.follow(client_state().party());
            queue.queue(InputEvent::ChangePartyOption {
                experience_option: party.experience_option,
                item_pickup: party.item_pickup,
                item_share: !party.item_share,
            });
        };

        struct LeaderName;

        window! {
            title: "Party settings",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            minimum_width: 340.0,
            maximum_width: 340.0,
            elements: (
                text! {
                    text: experience_text(),
                },
                split! {
                    gaps: 8.0,
                    children: (
                        button! {
                            text: "Even share",
                            disabled: settings_disabled(),
                            disabled_tooltip: "Only the party leader can change the EXP sharing rule.",
                            event: exp_even_action,
                        },
                        button! {
                            text: "Each take",
                            disabled: settings_disabled(),
                            disabled_tooltip: "Only the party leader can change the EXP sharing rule.",
                            event: exp_each_action,
                        },
                    ),
                },
                text! {
                    text: item_pickup_text(),
                },
                button! {
                    text: "Toggle item pickup rule",
                    disabled: settings_disabled(),
                    disabled_tooltip: "Only the party leader can change the item rules.",
                    event: item_pickup_action,
                },
                text! {
                    text: item_share_text(),
                },
                button! {
                    text: "Toggle item sharing",
                    disabled: settings_disabled(),
                    disabled_tooltip: "Only the party leader can change the item rules.",
                    event: item_share_action,
                },
                text! {
                    text: "Change party leader",
                },
                text_box! {
                    ghost_text: "New leader name",
                    state: leader_input_path,
                    input_handler: DefaultHandler::<_, _, NAME_LENGTH>::new(leader_input_path, leader_action),
                    focus_id: LeaderName,
                    overflow_behavior: OverflowBehavior::Shrink,
                },
                button! {
                    text: "Make leader",
                    disabled: settings_disabled(),
                    disabled_tooltip: "Only the current party leader can transfer leadership.",
                    event: leader_action,
                },
            ),
        }
    }
}
