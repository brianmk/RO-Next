#[cfg(feature = "debug")]
use ro_next_debug::logging::{Colorize, print_debug};
use ro_next_interface::element::StateElement;
use ron::ser::PrettyConfig;
use rust_state::RustState;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, RustState, StateElement)]
pub struct GameSettings {
    pub auto_attack: bool,
    /// Battle mode (`/bm`): while the chat line is closed, printable keys are
    /// routed to the hotbar slots instead of typing into the chat.
    #[serde(default)]
    pub battle_mode: bool,
    /// Draw the remaining seconds on skill cooldown overlays (hotbar and skill
    /// tree). The sweep itself is always drawn.
    #[serde(default = "default_show_cooldown_numbers")]
    pub show_cooldown_numbers: bool,
    /// Give monster sprites a larger click/target area than their real sprite
    /// bounds. Humans, NPCs, pets and ground items keep their exact pick
    /// bounds. On by default because small or fast monsters are otherwise
    /// hard to target with the pixel-exact picker.
    #[serde(default = "default_easy_monster_picking")]
    pub easy_monster_picking: bool,
    /// Draw the official in-world damage/heal/miss numbers.
    ///
    /// This is the client's `g_msgEffectShowSpecial` switch: the official
    /// `CMsgEffect::Render` returns before drawing every number type when it
    /// is off (`MsgEffect.cpp:1586-1602`). The hit feedback sounds/effects and
    /// the target's flinch are unaffected.
    #[serde(default = "default_show_damage_numbers")]
    pub show_damage_numbers: bool,
    /// Use cel/banded lighting instead of smooth Lambert lighting.
    #[serde(default = "default_stylized_lighting")]
    pub stylized_lighting: bool,

    /// Keep the outdoor light at midday instead of running the day/night
    /// cycle. Indoors is unaffected (indoor maps keep their authored light
    /// either way). Disable this when comparing screenshots: two runs minutes
    /// apart otherwise sit at different times of day.
    #[serde(default = "default_day_night_cycle")]
    pub day_night_cycle: bool,
}

fn default_show_cooldown_numbers() -> bool {
    true
}

fn default_easy_monster_picking() -> bool {
    true
}

fn default_show_damage_numbers() -> bool {
    true
}

fn default_day_night_cycle() -> bool {
    true
}

fn default_stylized_lighting() -> bool {
    false
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            auto_attack: true,
            battle_mode: false,
            show_cooldown_numbers: true,
            easy_monster_picking: true,
            show_damage_numbers: true,
            stylized_lighting: false,
            day_night_cycle: true,
        }
    }
}

impl GameSettings {
    const FILE_NAME: &'static str = "client/game_settings.ron";

    pub fn new() -> Self {
        Self::load().unwrap_or_else(|| {
            #[cfg(feature = "debug")]
            print_debug!("failed to load game settings from {}", Self::FILE_NAME.magenta());
            Default::default()
        })
    }

    pub fn load() -> Option<Self> {
        crate::logging::log_debug!("settings: loading game settings from {}", Self::FILE_NAME);
        let result = {
            #[cfg(feature = "debug")]
            print_debug!("loading game settings from {}", Self::FILE_NAME.magenta());
            std::fs::read_to_string(Self::FILE_NAME)
                .ok()
                .and_then(|data| ron::from_str(&data).ok())
        };
        match &result {
            Some(_) => crate::logging::log_debug!("settings: loaded game settings from {}", Self::FILE_NAME),
            None => crate::logging::log_warn!(
                "settings: could not load game settings from {} (using defaults)",
                Self::FILE_NAME
            ),
        };
        result
    }

    pub fn save(&self) {
        #[cfg(feature = "debug")]
        print_debug!("saving game settings to {}", Self::FILE_NAME.magenta());

        let data = ron::ser::to_string_pretty(self, PrettyConfig::new()).unwrap();

        if let Err(_error) = std::fs::write(Self::FILE_NAME, data) {
            #[cfg(feature = "debug")]
            print_debug!(
                "failed to save game settings to {}: {:?}",
                Self::FILE_NAME.magenta(),
                _error.red()
            );
        }
    }
}

impl Drop for GameSettings {
    fn drop(&mut self) {
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `GameSettings::drop` writes `client/game_settings.ron`. The tests below
    // must not overwrite a real local settings file, so every instance is
    // forgotten instead of dropped.

    #[test]
    fn easy_monster_picking_defaults_to_on() {
        let settings = GameSettings::default();
        let enabled = settings.easy_monster_picking;
        std::mem::forget(settings);

        assert!(enabled);
    }

    #[test]
    fn config_without_the_option_defaults_to_on() {
        // A settings file written before the option existed must keep loading
        // and behave like the new default (on) instead of failing to parse.
        let settings: GameSettings = ron::from_str("(auto_attack: true)").unwrap();
        let enabled = settings.easy_monster_picking;
        std::mem::forget(settings);

        assert!(enabled);
    }

    #[test]
    fn show_damage_numbers_defaults_to_on() {
        let settings = GameSettings::default();
        let enabled = settings.show_damage_numbers;
        std::mem::forget(settings);

        assert!(enabled);
    }

    #[test]
    fn config_without_show_damage_numbers_defaults_to_on() {
        // Settings files written before the option existed must keep loading.
        let settings: GameSettings = ron::from_str("(auto_attack: true)").unwrap();
        let enabled = settings.show_damage_numbers;
        std::mem::forget(settings);

        assert!(enabled);
    }

    #[test]
    fn easy_monster_picking_round_trips_through_ron() {
        for expected in [true, false] {
            let mut settings = GameSettings::default();
            settings.easy_monster_picking = expected;

            let data = ron::ser::to_string_pretty(&settings, PrettyConfig::new()).unwrap();
            let loaded: GameSettings = ron::from_str(&data).unwrap();
            let value = loaded.easy_monster_picking;

            std::mem::forget(settings);
            std::mem::forget(loaded);

            assert_eq!(value, expected);
        }
    }
}
