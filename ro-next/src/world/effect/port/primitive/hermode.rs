//! `PP_HERMODE` (114) - the slot motion of `CRagEffect::TexturedSpin`
//! (`EF_BOTTOM_HERMODE`, Hermode's Song).
//!
//! Motion: `EffectPrimitiveMotion.cpp:9698-9717`; renderer: `RenderHermode`
//! (`EffectPrimitiveRendering.cpp:1824-1868`, dispatch `:427-429`).
//!
//! Only slot 0 is used: its alpha ramps to 140, `riseAngle` and `rotStart`
//! rotate one degree per frame. The renderer builds the six quad bands from
//! `distance`, `height[0]` and `flag1[0]`.

use super::EffectPrimitiveState;

/// One frame of the official `case PP_HERMODE`.
pub fn on_process(state: &mut EffectPrimitiveState) {
    let slot = &mut state.slots[0];

    if slot.alpha_b < 140 {
        slot.alpha_b += 2;
    }

    slot.rise_angle += 1;
    if slot.rise_angle > 359 {
        slot.rise_angle -= 360;
    }

    slot.rot_start += 1;
    if slot.rot_start > 359 {
        slot.rot_start -= 360;
    }
}
