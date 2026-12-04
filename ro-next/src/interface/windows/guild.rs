//! Guild window for the 2019 rAthena guild system.
//!
//! The layout follows the classic guild window: basic information at the top,
//! the notice, the member list with position/grade names, the position rights
//! and the alliance list. The window is read-mostly and is driven entirely by
//! [`crate::state::guild::Guild`].
//!
//! The 2019 member list packet (`ZC_MEMBERMGR_INFO`, 0x0AA5) does not contain
//! names, so the state module requests them with `CZ_REQNAME_BYGID` (0x094C)
//! and the rows show `Unknown (#id)` until the answer arrives.
//!
//! Actions:
//! * create (0x0165) — enabled while not in a guild and a name was entered,
//! * accept/decline an invitation (0x016B) — enabled by `ZC_REQ_JOIN_GUILD`,
//! * invite (0x0916) — enabled with `GUILD_PERM_INVITE` or as guild master,
//! * expel (0x015B) — enabled with `GUILD_PERM_EXPEL` or as guild master,
//! * leave (0x0159) — enabled while the local ids and guild id are known,
//! * notice edit (0x016E) — enabled for the guild master (0x80 menu flag).
//!
//! Position editing (0x0161 / 0x0155) is intentionally not offered: the 2019
//! layout is a variable-length array of 40-byte rows and changing it is not
//! required for a usable guild window.

use std::sync::Arc;

use ro_next_interface::components::text_box::DefaultHandler;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::Element;
use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::ComputedSelector;
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, Selector, State};

use crate::graphics::Texture;
use crate::renderer::LayoutExt;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::guild::GuildPathExt;
use crate::state::theme::{DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType, TypographyTokensPathExt};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};

const GUILD_EMBLEM_SIZE: f32 = 48.0;

/// The 24x24 guild emblem, drawn at 2x in the guild window.
struct GuildEmblemElement {
    texture: Option<Arc<Texture>>,
}

impl Element<ClientState> for GuildEmblemElement {
    type LayoutInfo = Area;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| resolver.with_height(GUILD_EMBLEM_SIZE))
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        area: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        use ro_next_interface::prelude::*;

        match &self.texture {
            Some(texture) => layout.add_texture(*area, texture.clone(), crate::graphics::Color::WHITE, true),
            None => {
                layout.add_rectangle(
                    *area,
                    crate::graphics::CornerDiameter::uniform(4.0),
                    crate::graphics::Color::rgba(0.12, 0.12, 0.12, 0.7),
                    crate::graphics::Color::rgba(0.5, 0.5, 0.5, 0.8),
                    crate::graphics::ShadowPadding::uniform(0.0),
                );
                layout.add_text(
                    *area,
                    "No emblem",
                    *state.get(&client_theme().tokens().typography().font_sm()),
                    crate::graphics::Color::WHITE,
                    crate::graphics::Color::BLACK,
                    ro_next_interface::layout::alignment::HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    ro_next_interface::layout::alignment::VerticalAlignment::Center { offset: 0.0 },
                    OverflowBehavior::Shrink,
                );
            }
        }
    }
}

pub struct GuildWindow {
    emblem: Option<Arc<Texture>>,
}

impl GuildWindow {
    pub fn new(emblem: Option<Arc<Texture>>) -> Self {
        Self { emblem }
    }

    fn header_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);

            if !guild.has_info {
                return "No guild information loaded. You are not in a guild, or the server has not answered yet.".to_owned();
            }

            let name = if guild.name.trim().is_empty() {
                format!("Guild #{}", guild.guild_id)
            } else {
                guild.name.clone()
            };

            format!(
                "{name}   Level {}   Members {} / {}   EXP {} / {}   Points {}",
                guild.level, guild.online_members, guild.max_members, guild.experience, guild.max_experience, guild.points
            )
        })
    }

    fn master_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);

            if !guild.has_info {
                return String::new();
            }

            let mut text = format!("Guild master: {}", guild.master_display_name());

            if !guild.manage_land.trim().is_empty() {
                text.push_str(&format!("   Territory: {}", guild.manage_land));
            }

            if guild.max_members > 0 {
                text.push_str(&format!("   Emblem version: {}", guild.emblem_id));
            }

            text
        })
    }

    fn notice_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);

            if !guild.has_info {
                return String::new();
            }

            if guild.notice.trim().is_empty() && guild.notice_subject.trim().is_empty() {
                return "Notice: none".to_owned();
            }

            match guild.notice_subject.trim() {
                "" => format!("Notice:\n{}", guild.notice),
                subject => format!("Notice: {subject}\n{}", guild.notice),
            }
        })
    }

    fn member_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| client_state().guild().follow_safe(state).member_list_text())
    }

    fn position_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| client_state().guild().follow_safe(state).position_list_text())
    }

    fn alliance_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| client_state().guild().follow_safe(state).alliance_list_text())
    }

    fn skill_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| client_state().guild().follow_safe(state).skill_list_text())
    }

    fn status_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| client_state().guild().follow_safe(state).status_message.clone())
    }

    fn invite_disabled() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);
            !guild.can_invite() || guild.invite_name_input.trim().is_empty()
        })
    }

    fn expel_disabled() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);
            !guild.can_expel() || guild.expel_name_input.trim().is_empty()
        })
    }

    fn leave_disabled() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);
            !guild.is_in_guild() || guild.local_account_id.is_none() || guild.local_character_id.is_none()
        })
    }

    fn not_in_guild() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| !client_state().guild().follow_safe(state).is_in_guild())
    }

    fn create_disabled() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| !client_state().guild().follow_safe(state).can_create_guild())
    }

    fn create_disabled_tooltip() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);

            if guild.is_in_guild() {
                "You are already in a guild.".to_owned()
            } else {
                "Enter a guild name.".to_owned()
            }
        })
    }

    fn has_pending_invite() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| client_state().guild().follow_safe(state).has_pending_invite())
    }

    fn pending_invite_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);

            match guild.pending_invite.as_ref() {
                Some(invite) if !invite.guild_name.trim().is_empty() => format!("Guild invitation: {}", invite.guild_name),
                Some(invite) => format!("Guild invitation: Guild #{}", invite.guild_id),
                None => String::new(),
            }
        })
    }

    fn notice_disabled() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| !client_state().guild().follow_safe(state).can_edit_notice())
    }

    fn emblem_upload_disabled() -> impl Selector<ClientState, bool> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);
            !guild.is_in_guild() || !guild.is_master()
        })
    }

    fn emblem_hint_text() -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(|state: &ClientState| {
            let guild = client_state().guild().follow_safe(state);

            match guild.is_in_guild() {
                true => format!(
                    "Emblem (24x24, current version {}): the guild master can upload a BMP/PNG. Transparent areas become magenta.",
                    guild.emblem_id
                ),
                false => "Emblem: join a guild to see its emblem.".to_owned(),
            }
        })
    }
}

/// Opens the platform file picker for a guild emblem.
///
/// This blocks the interface while the native dialog is open, which is the
/// same behaviour as the official client's modal emblem picker.
fn pick_emblem_file() -> Result<Option<std::path::PathBuf>, String> {
    #[cfg(target_os = "linux")]
    {
        let output = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--title=Select a guild emblem (24x24)",
                "--file-filter=Images | *.bmp *.png *.jpg *.jpeg *.webp *.gif",
            ])
            .output();

        match output {
            Ok(output) if output.status.success() => {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();

                if path.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(std::path::PathBuf::from(path)))
                }
            }
            Ok(_) => Ok(None),
            Err(_) => {
                // KDE environments may not ship zenity.
                let output = std::process::Command::new("kdialog")
                    .args(["--getopenfilename", ".", "Images (*.bmp *.png *.jpg *.jpeg *.webp *.gif)"])
                    .output()
                    .map_err(|error| format!("no file dialog available ({error})"))?;

                if !output.status.success() {
                    return Ok(None);
                }

                let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();

                match path.is_empty() {
                    true => Ok(None),
                    false => Ok(Some(std::path::PathBuf::from(path))),
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("osascript")
            .args(["-e", "POSIX path of (choose file with prompt \"Select a guild emblem\")"])
            .output()
            .map_err(|error| format!("could not open the file dialog: {error}"))?;

        if !output.status.success() {
            return Ok(None);
        }

        let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();

        match path.is_empty() {
            true => Ok(None),
            false => Ok(Some(std::path::PathBuf::from(path))),
        }
    }

    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = \"Images|*.bmp;*.png;*.jpg;*.jpeg;*.webp;*.gif\"; if ($d.ShowDialog() -eq 'OK') { $d.FileName }";
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .map_err(|error| format!("could not open the file dialog: {error}"))?;

        if !output.status.success() {
            return Ok(None);
        }

        let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();

        match path.is_empty() {
            true => Ok(None),
            false => Ok(Some(std::path::PathBuf::from(path))),
        }
    }
}

impl CustomWindow<ClientState> for GuildWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Guild)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let invite_path = client_state().guild().invite_name_input();
        let create_path = client_state().guild().create_name_input();
        let expel_path = client_state().guild().expel_name_input();
        let notice_subject_path = client_state().guild().notice_subject_input();
        let notice_path = client_state().guild().notice_input();
        let invite_text_path = invite_path;
        let create_text_path = create_path;
        let expel_text_path = expel_path;
        let notice_subject_save_path = notice_subject_path;
        let notice_save_path = notice_path;

        let invite_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.get(&invite_text_path).trim().to_owned();

            if !name.is_empty() {
                state.update_value_with(invite_path, |input: &mut String| input.clear());
                queue.queue(InputEvent::InviteToGuild { name });
            }
        };

        let create_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.get(&create_text_path).trim().to_owned();

            if !name.is_empty() {
                state.update_value_with(create_path, |input: &mut String| input.clear());
                queue.queue(InputEvent::CreateGuild { name });
            }
        };

        let accept_invite_action = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::ReplyGuildInvite { accept: true });
        };

        let decline_invite_action = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::ReplyGuildInvite { accept: false });
        };

        let expel_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.get(&expel_text_path).trim().to_owned();

            if !name.is_empty() {
                state.update_value_with(expel_path, |input: &mut String| input.clear());
                queue.queue(InputEvent::ExpelGuildMember { name });
            }
        };

        let leave_action = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::LeaveGuild);
        };

        let change_emblem_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if !state.get(&client_state().guild()).is_master() {
                return;
            }

            match pick_emblem_file().and_then(|path| match path {
                Some(path) => crate::world::guild_emblem::encode_emblem_file(&path).map(Some),
                None => Ok(None),
            }) {
                Ok(Some(emblem_data)) => queue.queue(InputEvent::ChangeGuildEmblem { emblem_data }),
                Ok(None) => {}
                Err(error) => crate::logging::log_warn!("guild emblem upload: {error}"),
            }
        };

        let refresh_skills_action = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::RequestGuildSkills);
        };

        let save_notice_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let subject = state.get(&notice_subject_save_path).trim().to_owned();
            let notice = state.get(&notice_save_path).trim().to_owned();

            queue.queue(InputEvent::SaveGuildNotice { subject, notice });
        };

        struct InviteName;
        struct CreateGuildName;
        struct ExpelName;
        struct NoticeSubject;
        struct NoticeBody;

        window! {
            title: "Guild",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            minimum_width: 440.0,
            maximum_width: 700.0,
            maximum_height: 720.0,
            // A 2019 guild can have many members; the whole window scrolls so
            // the action controls stay reachable below a long member list.
            elements: scroll_view! {
                scroll_bar: true,
                fit_content_height: true,
                children: (
                GuildEmblemElement { texture: self.emblem.clone() },
                text! {
                    text: Self::header_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                text! {
                    text: Self::master_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        text! {
                            text: Self::emblem_hint_text(),
                            overflow_behavior: OverflowBehavior::LineBreak,
                        },
                        button! {
                            text: "Change emblem...",
                            disabled: Self::emblem_upload_disabled(),
                            disabled_tooltip: "Only the guild master can change the guild emblem.",
                            event: change_emblem_action,
                        },
                    ),
                },
                text! {
                    text: Self::notice_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                text! {
                    text: Self::member_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                text! {
                    text: Self::position_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                text! {
                    text: Self::alliance_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                text! {
                    text: Self::skill_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                button! {
                    text: "Refresh guild skills",
                    event: refresh_skills_action,
                },
                text! {
                    text: Self::status_text(),
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                either! {
                    selector: Self::not_in_guild(),
                    on_true: fragment! {
                        gaps: theme().window().gaps(),
                        children: (
                            text! {
                                text: "Create a guild",
                            },
                            text! {
                                text: "Creating a guild consumes one Emperium.",
                                overflow_behavior: OverflowBehavior::LineBreak,
                            },
                            split! {
                                gaps: theme().window().gaps(),
                                children: (
                                    text_box! {
                                        ghost_text: "Guild name",
                                        state: create_path,
                                        input_handler: DefaultHandler::<_, _, 24>::new(create_path, create_action),
                                        focus_id: CreateGuildName,
                                        overflow_behavior: OverflowBehavior::Shrink,
                                    },
                                    button! {
                                        text: "Create guild",
                                        disabled: Self::create_disabled(),
                                        disabled_tooltip: Self::create_disabled_tooltip(),
                                        event: create_action,
                                    },
                                ),
                            },
                        ),
                    },
                    on_false: EmptyElement,
                },
                either! {
                    selector: Self::has_pending_invite(),
                    on_true: fragment! {
                        gaps: theme().window().gaps(),
                        children: (
                            text! {
                                text: Self::pending_invite_text(),
                                overflow_behavior: OverflowBehavior::LineBreak,
                            },
                            split! {
                                gaps: theme().window().gaps(),
                                children: (
                                    button! {
                                        text: "Accept",
                                        event: accept_invite_action,
                                    },
                                    button! {
                                        text: "Decline",
                                        event: decline_invite_action,
                                    },
                                ),
                            },
                        ),
                    },
                    on_false: EmptyElement,
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        text_box! {
                            ghost_text: "Invite character",
                            state: invite_path,
                            input_handler: DefaultHandler::<_, _, 24>::new(invite_path, invite_action),
                            focus_id: InviteName,
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        button! {
                            text: "Invite",
                            disabled: Self::invite_disabled(),
                            disabled_tooltip: "Requires the guild invite permission.",
                            event: invite_action,
                        },
                    ),
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        text_box! {
                            ghost_text: "Expel character",
                            state: expel_path,
                            input_handler: DefaultHandler::<_, _, 24>::new(expel_path, expel_action),
                            focus_id: ExpelName,
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        button! {
                            text: "Expel",
                            disabled: Self::expel_disabled(),
                            disabled_tooltip: "Requires the guild expulsion permission.",
                            event: expel_action,
                        },
                        button! {
                            text: "Leave guild",
                            disabled: Self::leave_disabled(),
                            disabled_tooltip: "You are not in a guild.",
                            event: leave_action,
                        },
                    ),
                },
                text! {
                    text: "Edit notice (guild master only)",
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        text_box! {
                            ghost_text: "Subject",
                            state: notice_subject_path,
                            input_handler: DefaultHandler::<_, _, 60>::new(notice_subject_path, save_notice_action),
                            focus_id: NoticeSubject,
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        text_box! {
                            ghost_text: "Notice",
                            state: notice_path,
                            input_handler: DefaultHandler::<_, _, 120>::new(notice_path, save_notice_action),
                            focus_id: NoticeBody,
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        button! {
                            text: "Save notice",
                            disabled: Self::notice_disabled(),
                            disabled_tooltip: "Only the guild master can change the notice.",
                            event: save_notice_action,
                        },
                    ),
                },
                ),
            },
        }
    }
}
