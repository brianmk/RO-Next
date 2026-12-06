//! Homunculus window: status, skills and the 2019 command buttons.
//!
//! The server sends the skill list (`ZC_HOSKILLINFO_LIST` 0x0235) and updates
//! (`ZC_HOSKILLINFO_UPDATE` 0x0239); the skill ids are dispatched to the
//! homunculus by the map server, so a click here only has to start the normal
//! skill use path. Commands use the 2019 homunculus packets (attack, recall,
//! rename, feed, vaporize).

use ragnarok_packets::{SkillId, SkillLevel, SkillType};
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::components::text_box::DefaultHandler;
use ro_next_interface::element::Element;
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::MouseButton;
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::{ComputedSelector, HorizontalAlignment, VerticalAlignment};
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, Selector, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::companion::CompanionPathExt;
use crate::state::theme::{
    ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt,
};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};

const ROW_HEIGHT: f32 = 22.0;

fn status_text() -> impl Selector<ClientState, String> {
    ComputedSelector::<_, String>::new_default(|state: &ClientState| {
        let companion = client_state().companion().follow_safe(state);
        let Some(homunculus) = &companion.homunculus else {
            return "No homunculus information received. The server only sends ZC_PROPERTY_HOMUN (0x09F7) for the local player's own \
                    homunculus."
                .to_owned();
        };

        format!(
            "{}   Lv {}\nHP: {}   SP: {}\nHunger: {}   Intimacy: {}\nEXP: {} / {}   Skill points: {}\n{}",
            homunculus.name,
            homunculus.level,
            homunculus.health_text(),
            homunculus.spell_text(),
            homunculus.hunger,
            homunculus.intimacy,
            homunculus.experience,
            homunculus.maximum_experience,
            homunculus.skill_points,
            if homunculus.dead {
                "Status: dead"
            } else if homunculus.vaporized {
                "Status: vaporized"
            } else {
                "Status: active"
            },
        )
    })
}

/// One clickable row of the homunculus skill list.
struct HomunculusSkillRow {
    area: Area,
    skill_id: SkillId,
    skill_type: SkillType,
    level: SkillLevel,
    text: String,
}

struct HomunculusSkillListLayout {
    rows: Vec<HomunculusSkillRow>,
}

/// Dynamic skill list (the packet carries any number of entries).
#[derive(Default)]
struct HomunculusSkillList {
    click_handlers: Vec<HomunculusSkillClick>,
}

impl Element<ClientState> for HomunculusSkillList {
    type LayoutInfo = HomunculusSkillListLayout;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        let companion = state.follow(client_state().companion());
        let skill_count = companion.homunculus_skills.len().max(1);
        let height = skill_count as f32 * ROW_HEIGHT;

        with_single_resolver(resolvers, |resolver| {
            let area = resolver.with_height(height);
            let rows: Vec<HomunculusSkillRow> = companion
                .homunculus_skills
                .iter()
                .enumerate()
                .map(|(index, skill)| HomunculusSkillRow {
                    area: Area {
                        left: area.left,
                        top: area.top + index as f32 * ROW_HEIGHT,
                        width: area.width,
                        height: ROW_HEIGHT,
                    },
                    skill_id: skill.skill_id,
                    skill_type: skill.skill_type,
                    level: skill.level,
                    text: format!("{}  Lv {}   SP {}   Range {}", skill.name, skill.level.0, skill.spell_point_cost, skill.attack_range.0),
                })
                .collect();

            self.click_handlers = rows
                .iter()
                .map(|row| HomunculusSkillClick {
                    skill_id: row.skill_id,
                    skill_type: row.skill_type,
                    level: row.level,
                })
                .collect();

            HomunculusSkillListLayout { rows }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let color = *state.get(&client_theme().tokens().color().text_primary());
        let outline = Color::BLACK;
        let font_size = *state.get(&client_theme().tokens().typography().font_body());

        if layout_info.rows.is_empty() {
            layout.add_text(
                Area {
                    left: 0.0,
                    top: 0.0,
                    width: 0.0,
                    height: ROW_HEIGHT,
                },
                "No homunculus skills received.",
                font_size,
                color,
                outline,
                HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );
            return;
        }

        for (index, row) in layout_info.rows.iter().enumerate() {
            layout.add_text(
                row.area,
                &row.text,
                font_size,
                color,
                outline,
                HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );

            if row.area.check().run(layout)
                && let Some(click_handler) = self.click_handlers.get(index)
            {
                layout.register_click_handler(MouseButton::Left, click_handler);
            }
        }
    }
}

struct HomunculusSkillClick {
    skill_id: SkillId,
    skill_type: SkillType,
    level: SkillLevel,
}

impl ClickHandler<ClientState> for HomunculusSkillClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::UseHomunculusSkill {
            skill_id: self.skill_id,
            skill_type: self.skill_type,
            level: self.level,
        });
    }
}

pub struct HomunculusWindow;

impl CustomWindow<ClientState> for HomunculusWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::CompanionInfo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        struct RenameTextBox;

        let rename_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.follow(client_state().companion()).homunculus_rename_text.clone();
            if !name.trim().is_empty() {
                queue.queue(InputEvent::HomunculusRename { name });
            }
        };

        window! {
            title: "Homunculus",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            minimum_width: 360.0,
            maximum_width: 520.0,
            maximum_height: 620.0,
            elements: (
                text! {
                    text: status_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                scroll_view! {
                    scroll_bar: true,
                    fit_content_height: true,
                    children: (
                        HomunculusSkillList::default(),
                    ),
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        text_box! {
                            ghost_text: "New name",
                            state: client_state().companion().homunculus_rename_text(),
                            input_handler: DefaultHandler::<_, _, 24>::new(
                                client_state().companion().homunculus_rename_text(),
                                rename_action,
                            ),
                            focus_id: RenameTextBox,
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        button! {
                            text: "Rename",
                            height: 20.0,
                            event: move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                                let name = state.follow(client_state().companion()).homunculus_rename_text.clone();
                                if !name.trim().is_empty() {
                                    queue.queue(InputEvent::HomunculusRename { name });
                                }
                            },
                        },
                    ),
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        button! { text: "Follow", height: 20.0, event: InputEvent::HomunculusMoveToMaster },
                        button! { text: "Attack", height: 20.0, event: InputEvent::BeginHomunculusAttack },
                        button! { text: "Feed", height: 20.0, event: InputEvent::HomunculusFeed },
                        button! { text: "Vaporize", height: 20.0, event: InputEvent::HomunculusVaporize },
                    ),
                },
            ),
        }
    }
}
