//! Personal EXP/death/drop rate summary from `ZC_PERSONAL_INFOMATION`
//! (0x097B), shown by the "Rates" window.
//!
//! The server only sends this packet on request from a script/atcommand on
//! this server, so the window also has a clear "not loaded yet" state.

use ragnarok_packets::PersonalInfoDetail;
use ro_next_interface::element::StateElement;
use rust_state::RustState;

#[derive(Clone, Default, RustState, StateElement)]
pub struct PersonalInfo {
    pub total_experience: u32,
    pub total_death_penalty: u32,
    pub total_drop_rate: u32,
    pub details: Vec<PersonalInfoDetail>,
    pub received: bool,
}

impl PersonalInfo {
    pub fn apply(&mut self, total_experience: u32, total_death_penalty: u32, total_drop_rate: u32, details: Vec<PersonalInfoDetail>) {
        self.total_experience = total_experience;
        self.total_death_penalty = total_death_penalty;
        self.total_drop_rate = total_drop_rate;
        self.details = details;
        self.received = true;
    }

    pub fn summary(&self) -> String {
        if !self.received {
            return "No rate information loaded. The server sends this packet on request (for example an NPC rate checker).".to_owned();
        }

        let mut text = format!(
            "Total EXP rate: {:.1}%\nDeath penalty: {:.1}%\nDrop rate: {:.1}%\n",
            self.total_experience as f32 / 1000.0,
            self.total_death_penalty as f32 / 1000.0,
            self.total_drop_rate as f32 / 1000.0,
        );

        for detail in &self.details {
            text.push_str(&format!(
                "\nSource {}: EXP {:.1}%  death {:.1}%  drop {:.1}%",
                detail.info_type,
                detail.experience_rate as f32 / 1000.0,
                detail.death_penalty as f32 / 1000.0,
                detail.drop_rate as f32 / 1000.0,
            ));
        }

        text
    }
}
