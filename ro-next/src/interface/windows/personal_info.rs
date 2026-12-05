//! "Rates" window for `ZC_PERSONAL_INFOMATION` (0x097B).

use ro_next_interface::prelude::ComputedSelector;
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, Selector};

use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

pub struct PersonalInfoWindow;

impl PersonalInfoWindow {
    fn text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| client_state().personal_info().follow_safe(state).summary())
    }
}

impl CustomWindow<ClientState> for PersonalInfoWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PersonalInfo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Rates",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            minimum_width: 380.0,
            maximum_width: 600.0,
            elements: text! {
                text: Self::text(),
                overflow_behavior: OverflowBehavior::LineBreak,
            },
        }
    }
}
