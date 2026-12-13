//! Internal state of the skill tree window.
//!
//! The window itself is painted in `interface/windows/skill_window.rs`; this
//! module only keeps the UI state that the rest of the client reads (pending
//! points, selected tab, highlighted skill and chosen levels).

use hashbrown::HashMap;
use ragnarok_packets::{SkillId, SkillLevel};
use ro_next_interface::element::StateElement;
use rust_state::RustState;

/// Internal state of the skill tree window.
#[derive(Default, RustState, StateElement)]
pub struct SkillTreeWindowState {
    currently_skilling: bool,
    /// List of pending skill points. Each new point gets appended to this list,
    /// meaning the same skill id can be in the list multiple times. The
    /// total count of each skill id defines how many points to raise the
    /// skill level by.
    pending_skill_points: Vec<SkillId>,
    selected_tab: usize,
    highlighted_skill: Option<SkillId>,
    /// Map of skills that are not selected at their highest learned level. Only
    /// contains skills that have this property.
    #[hidden_element]
    chosen_skill_level: HashMap<SkillId, SkillLevel>,
}
