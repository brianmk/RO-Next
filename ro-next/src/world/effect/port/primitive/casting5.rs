//! `PP_3DCASTING_5` (107) - the four-slot rising ring of
//! `CRagEffect::TexturedRisingRing` (`EF_BLACKDEVIL`, Sage's Black Devil /
//! `EF_BOTTOM_HERMODE`-style fields).
//!
//! Motion: `CEffectPrim::Prim3DCasting5` (`EffectPrimitiveMotion.cpp:390-432`);
//! renderer: `Render3DCasting` (`EffectPrimitiveRendering.cpp:505-515`), so it
//! reuses the shared `SlotRenderer::Casting`.

use super::{EffectPrimitiveState, MasterState};

/// One frame of prim 107's slot update.
pub fn on_process(state: &mut EffectPrimitiveState, master: &MasterState) -> bool {
    state.position = master.position;

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;
        slot.distance += 0.1;

        if slot.distance >= 13.0 {
            slot.distance = 3.0;
            slot.alpha_b = 0;

            if slot.process > 50 {
                slot.life = 0;
            }
        }

        slot.max_height = slot.distance - 3.0;

        if slot.max_height > 5.0 {
            slot.max_height = 10.0 - slot.max_height;

            if slot.alpha_b > 0 {
                slot.alpha_b -= 2;
            }
        } else {
            slot.alpha_b += 2;
        }

        slot.max_height *= 2.0;
        slot.rise_angle = (90.0 - (slot.distance - 3.0) * 5.0) as i16;

        for height in 0..21usize {
            if slot.flag1[height] == 0 {
                slot.height[height] = slot.max_height;

                if slot.height[height] < 0.0 {
                    slot.height[height] = 0.0;
                }
            }
        }
    }

    true
}
