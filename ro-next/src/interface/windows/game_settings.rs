use ro_next_interface::window::{CustomWindow, Window};
use rust_state::Path;

use crate::interface::windows::WindowClass;
use crate::settings::{GameSettings, GameSettingsPathExt};
use crate::state::localization::{LocalizationPathExt, QolTextsPathExt};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

#[derive(Default)]
pub struct GameSettingsWindow<A> {
    game_settings_path: A,
}

impl<A> GameSettingsWindow<A> {
    pub fn new(game_settings_path: A) -> Self {
        Self { game_settings_path }
    }
}

impl<A> CustomWindow<ClientState> for GameSettingsWindow<A>
where
    A: Path<ClientState, GameSettings>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GameSettings)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: client_state().localization().game_settings_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            elements: (
                state_button! {
                    text: client_state().localization().auto_attack_button_text(),
                    state: self.game_settings_path.auto_attack(),
                    event: Toggle(self.game_settings_path.auto_attack()),
                },
                state_button! {
                    text: client_state().localization().qol().easy_monster_picking_button_text(),
                    state: self.game_settings_path.easy_monster_picking(),
                    event: Toggle(self.game_settings_path.easy_monster_picking()),
                },
                state_button! {
                    text: client_state().localization().qol().battle_mode_button_text(),
                    state: self.game_settings_path.battle_mode(),
                    event: Toggle(self.game_settings_path.battle_mode()),
                },
                state_button! {
                    text: client_state().localization().qol().cooldown_numbers_button_text(),
                    state: self.game_settings_path.show_cooldown_numbers(),
                    event: Toggle(self.game_settings_path.show_cooldown_numbers()),
                },
                state_button! {
                    text: client_state().localization().qol().damage_numbers_button_text(),
                    state: self.game_settings_path.show_damage_numbers(),
                    event: Toggle(self.game_settings_path.show_damage_numbers()),
                },
                state_button! {
                    text: client_state().localization().qol().day_night_cycle_button_text(),
                    state: self.game_settings_path.day_night_cycle(),
                    event: Toggle(self.game_settings_path.day_night_cycle()),
                },
            ),
        }
    }
}
