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

        let _ = self.networking_system.homunculus_rename(name.to_owned());
        self.client_state
            .follow_mut(client_state().companion())
            .homunculus_rename_text
            .clear();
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
