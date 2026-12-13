//! Aura picker window.
//!
//! RO-Next has two kinds of aura styles:
//!
//! * **local** styles (`AuraStyle`: auto/off/cyan/violet/blue/gold/green).
//!   They are a client setting, persisted in the interface settings, and can be
//!   changed with `/aura <style>` or from this window.
//! * **premade** community styles (ids 7..32). They are assigned per character
//!   by the server (`ZC_RO_NEXT_AURA`) and only rendered on characters the
//!   server sends a style for; the client cannot force them locally.
//!
//! The window replaces the discoverability gap of the `/aura` command and the
//! small dropdown in the interface settings: it lists the local styles as
//! one-click buttons and the server styles as a read-only catalogue with their
//! asset names, so players can see what exists without trial and error.

use ro_next_interface::prelude::ComputedSelector;
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, Selector, State};

use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::settings::{AuraStyle, InterfaceSettingsPathExt};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

pub struct AuraWindow;

/// Display label of a local aura style.
fn local_style_name(style: AuraStyle) -> &'static str {
    match style {
        AuraStyle::Auto => "Auto (tier default)",
        AuraStyle::Off => "Off",
        AuraStyle::Cyan => "Cyan",
        AuraStyle::Violet => "Violet",
        AuraStyle::Blue => "Blue",
        AuraStyle::Gold => "Gold",
        AuraStyle::Green => "Green",
    }
}

/// All premade server styles in id order, as catalogue text.
fn premade_catalogue() -> String {
    let mut text = String::from(
        "Server aura styles (ids 7-32). These are assigned per character by the server's aura stylist; the client only renders what \
         the server sends.\n",
    );

    for id in 7..=32 {
        let Some(style) = crate::world::premade_aura_style(id) else {
            continue;
        };

        text.push_str(&format!("\n{:02}  {}", style.id, style.name));

        if let Some(ring) = style.ring {
            text.push_str(&format!("\n     {ring}"));
        }
    }

    text
}

/// Label of a local style button, bracketed while it is the active style.
fn style_label(style: AuraStyle) -> impl Selector<ClientState, String> {
    ComputedSelector::new_default(move |state: &ClientState| {
        let current = client_state().interface_settings().level_99_aura_style().follow_safe(state);
        let label = local_style_name(style);

        match *current == style {
            true => format!("[{label}]"),
            false => label.to_owned(),
        }
    })
}

fn header_text() -> impl Selector<ClientState, String> {
    ComputedSelector::new_default(|state: &ClientState| {
        let current = client_state().interface_settings().level_99_aura_style().follow_safe(state);

        format!(
            "Local aura: {}. Auto picks cyan for level 99, violet for transcendent 99, blue for level 100+ and gold for level 175+. \
             Changes are saved immediately.",
            local_style_name(*current)
        )
    })
}

impl CustomWindow<ClientState> for AuraWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Aura)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let header = header_text();
        let catalogue = premade_catalogue();

        let local_button = |style: AuraStyle| {
            button! {
                text: style_label(style),
                event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                    queue.queue(InputEvent::SetAuraStyle { style });
                },
            }
        };

        window! {
            title: "Auras",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            minimum_width: 520.0,
            maximum_width: 760.0,
            maximum_height: 720.0,
            elements: scroll_view! {
                scroll_bar: true,
                fit_content_height: true,
                children: (
                    text! {
                        text: header,
                        overflow_behavior: OverflowBehavior::LineBreak,
                    },
                    split! {
                        gaps: theme().window().gaps(),
                        children: (
                            local_button(AuraStyle::Auto),
                            local_button(AuraStyle::Off),
                            local_button(AuraStyle::Cyan),
                            local_button(AuraStyle::Violet),
                        ),
                    },
                    split! {
                        gaps: theme().window().gaps(),
                        children: (
                            local_button(AuraStyle::Blue),
                            local_button(AuraStyle::Gold),
                            local_button(AuraStyle::Green),
                        ),
                    },
                    text! {
                        text: catalogue,
                        overflow_behavior: OverflowBehavior::LineBreak,
                    },
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::AuraStyle;

    use super::{local_style_name, premade_catalogue};

    #[test]
    fn catalogue_lists_every_server_style() {
        let catalogue = premade_catalogue();

        // One block per premade style (ids 7..=32), each with its asset path.
        let blocks = catalogue.matches("\n     ").count();
        assert_eq!(blocks, 26, "every premade style should list its ring asset");

        assert!(catalogue.contains("07  Golden Wings"));
        assert!(catalogue.contains("32  Mandalas Violet"));
        assert!(catalogue.contains("effect\\ro_next\\auras\\07\\ring.tga"));
    }

    #[test]
    fn local_styles_have_distinct_labels() {
        let labels: Vec<&str> = AuraStyle::OPTIONS.iter().map(|style| local_style_name(*style)).collect();

        assert_eq!(labels.len(), 7);
        assert!(labels.contains(&"Auto (tier default)"));

        for (index, label) in labels.iter().enumerate() {
            assert!(!label.is_empty(), "label {index} is empty");

            for other in &labels[index + 1..] {
                assert_ne!(label, other, "duplicate aura label");
            }
        }
    }
}
