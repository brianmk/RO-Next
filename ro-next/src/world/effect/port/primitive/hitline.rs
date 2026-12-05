//! Prim 70 `PP_HITLINE` - the 21-sample white spark trail of
//! `CRagEffect::WhiteSparks` (`EF_HITLINE2`).
//!
//! Motion: `EffectPrimitiveMotion.cpp:8431-8457`; renderer: `RenderHitLine`
//! (`EffectPrimitiveRendering.cpp:1999-2119`, dispatch `:437-439`).
//!
//! Each live slot advances its process counter, fades after frame 35, pushes
//! `height[0]` forward by 8 degrees per frame (wrapping at 180 with a
//! `flag1[0]` increment) and shifts the 21-sample history down one step.

use super::{EffectPrimitiveState, MasterState};

/// One frame of the official `case PP_HITLINE`.
pub fn on_process(state: &mut EffectPrimitiveState, _master: &MasterState) -> bool {
    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;

        if slot.process <= 0 {
            continue;
        }

        if slot.process > 35 {
            slot.alpha_b -= 5;
        }

        if slot.alpha_b < 0 {
            slot.alpha_b = 0;
        }

        slot.height[0] += 8.0;

        if slot.height[0] > 180.0 {
            slot.height[0] -= 180.0;
            slot.flag1[0] += 1;
        }

        for value in (1..=20usize).rev() {
            slot.height[value] = slot.height[value - 1];
            slot.flag1[value] = slot.flag1[value - 1];
        }
    }

    true
}
