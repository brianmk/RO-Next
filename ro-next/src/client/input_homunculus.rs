//! Input handlers for the homunculus window and its commands.
//!
//! The server routes homunculus skills by skill id (`SKILL_CHK_HOMUN` in
//! `clif_parse_UseSkillToId`), so the skill window sends the ordinary
//! `CZ_USE_SKILL` packets. The dedicated commands use the 2019 packets:
//! `CZ_HOMUN_ATTACK` 0x0233, `CZ_REQUEST_MOVETOOWNER` 0x0234,
//! `CZ_CHANGE_HOMUN_NAME` 0x0231 and `CZ_COMMAND_MER` 0x022D.

use crate::*;

impl Client {
    /// `InputEvent::UseHomunculusSkill`.
    pub(crate) fn handle_input_use_homunculus_skill(&mut self, event: InputEvent, _input_report: &InputReport, client_tick: ClientTick) {
        let InputEvent::UseHomunculusSkill {
            skill_id,
            skill_type,
            level,
        } = event
        else {
            unreachable!("handle_input_use_homunculus_skill called with a different event variant");
        };

        self.use_homunculus_skill(skill_id, skill_type, level, client_tick);
    }

    /// `InputEvent::HomunculusMoveToMaster`.
    pub(crate) fn handle_input_homunculus_move_to_master(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::HomunculusMoveToMaster = event else {
            unreachable!("handle_input_homunculus_move_to_master called with a different event variant");
        };

        if let Some(entity_id) = self.homunculus_entity_id() {
            let _ = self.networking_system.homunculus_move_to_master(entity_id);
        } else {
            self.push_localized_chat(client_state().localization().chat_skill_no_target(), &[]);
        }
    }

    /// `InputEvent::HomunculusFeed`.
    pub(crate) fn handle_input_homunculus_feed(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::HomunculusFeed = event else {
            unreachable!("handle_input_homunculus_feed called with a different event variant");
        };

        let _ = self.networking_system.homunculus_command(1);
    }

    /// `InputEvent::HomunculusVaporize`.
    pub(crate) fn handle_input_homunculus_vaporize(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::HomunculusVaporize = event else {
            unreachable!("handle_input_homunculus_vaporize called with a different event variant");
        };

        let _ = self.networking_system.homunculus_command(2);
    }

    /// `InputEvent::HomunculusRename`.
    pub(crate) fn handle_input_homunculus_rename(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::HomunculusRename { name } = event else {
            unreachable!("handle_input_homunculus_rename called with a different event variant");
        };

        let name = name.trim();
        if name.is_empty() {
            return;
        }

        // Official client rejects names longer than 23 letters (msgstringtable
        // 938) before sending the packet.
        if name.chars().count() > 23 {
            self.push_chat_warning("The homunculus name must not be longer than 23 letters.".to_owned());
            return;
        }

        let _ = self.networking_system.homunculus_rename(name.to_owned());
        self.client_state
            .follow_mut(client_state().companion())
            .homunculus_rename_text
            .clear();
    }

    /// `InputEvent::OpenHomunculusSkillWindow`.
    pub(crate) fn handle_input_open_homunculus_skill_window(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::OpenHomunculusSkillWindow = event else {
            unreachable!("handle_input_open_homunculus_skill_window called with a different event variant");
        };

        self.interface.close_window_with_class(WindowClass::HomunculusSkill);

        // The info window is centered, so open the skill list to its right
        // instead of directly on top of it.
        let window_size = *self.client_state.follow(client_state().window_size());
        let position = crate::graphics::ScreenPosition {
            left: (window_size.width / 2.0 + 20.0).min(window_size.width - 320.0).max(20.0),
            top: (window_size.height / 2.0 - 120.0).max(20.0),
        };
        self.interface.open_window_at(HomunculusSkillWindow, position);
    }

    /// `InputEvent::ToggleHomunculusAutoFeed`.
    pub(crate) fn handle_input_toggle_homunculus_auto_feed(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::ToggleHomunculusAutoFeed = event else {
            unreachable!("handle_input_toggle_homunculus_auto_feed called with a different event variant");
        };

        let enabled = !self.client_state.follow(client_state().companion()).homunculus_auto_feed;
        self.client_state
            .follow_mut(client_state().companion())
            .set_homunculus_auto_feed(enabled);
        // CONFIG_HOMUNCULUS_AUTOFEED = 3 (rAthena `e_config_type`).
        let _ = self.networking_system.set_configuration(3, enabled);
    }

    /// `InputEvent::OpenHomunculusFeedConfirm`.
    pub(crate) fn handle_input_open_homunculus_feed_confirm(&mut self, event: InputEvent, _: &InputReport, _: ClientTick) {
        let InputEvent::OpenHomunculusFeedConfirm = event else {
            unreachable!("handle_input_open_homunculus_feed_confirm called with a different event variant");
        };
        self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
        self.interface
            .open_window(HomunculusConfirmWindow::new(HomunculusConfirmKind::Feed));
    }

    /// `InputEvent::OpenHomunculusDeleteConfirm`.
    pub(crate) fn handle_input_open_homunculus_delete_confirm(&mut self, event: InputEvent, _: &InputReport, _: ClientTick) {
        let InputEvent::OpenHomunculusDeleteConfirm = event else {
            unreachable!("handle_input_open_homunculus_delete_confirm called with a different event variant");
        };
        self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
        self.interface
            .open_window(HomunculusConfirmWindow::new(HomunculusConfirmKind::Delete));
    }

    /// `InputEvent::ConfirmHomunculusFeed`.
    pub(crate) fn handle_input_confirm_homunculus_feed(&mut self, event: InputEvent, _: &InputReport, _: ClientTick) {
        let InputEvent::ConfirmHomunculusFeed = event else {
            unreachable!("handle_input_confirm_homunculus_feed called with a different event variant");
        };
        self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
        let _ = self.networking_system.homunculus_command(1);
    }

    /// `InputEvent::ConfirmHomunculusDelete`.
    pub(crate) fn handle_input_confirm_homunculus_delete(&mut self, event: InputEvent, _: &InputReport, _: ClientTick) {
        let InputEvent::ConfirmHomunculusDelete = event else {
            unreachable!("handle_input_confirm_homunculus_delete called with a different event variant");
        };
        self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
        self.interface.close_window_with_class(WindowClass::Homunculus);
        self.interface.close_window_with_class(WindowClass::HomunculusSkill);
        let _ = self.networking_system.homunculus_command(2);
    }

    /// `InputEvent::CancelHomunculusConfirm`.
    pub(crate) fn handle_input_cancel_homunculus_confirm(&mut self, event: InputEvent, _: &InputReport, _: ClientTick) {
        let InputEvent::CancelHomunculusConfirm = event else {
            unreachable!("handle_input_cancel_homunculus_confirm called with a different event variant");
        };
        self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
    }

    /// `InputEvent::BeginHomunculusAttack`.
    pub(crate) fn handle_input_begin_homunculus_attack(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::BeginHomunculusAttack = event else {
            unreachable!("handle_input_begin_homunculus_attack called with a different event variant");
        };

        if self.homunculus_entity_id().is_some() {
            self.interface.set_mouse_mode(MouseMode::Custom {
                mode: MouseInputMode::HomunculusAttack,
            });
        }
    }

    /// `InputEvent::HomunculusAttack`.
    pub(crate) fn handle_input_homunculus_attack(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::HomunculusAttack { target_entity_id } = event else {
            unreachable!("handle_input_homunculus_attack called with a different event variant");
        };

        if let Some(entity_id) = self.homunculus_entity_id() {
            let _ = self.networking_system.homunculus_attack(entity_id, target_entity_id);
        }
    }
}
