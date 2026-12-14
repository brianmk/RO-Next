//! `PP_TEXTURECROSS` (113) - the four-slot cross-fade motion of
//! `CRagEffect::TexturedCrossFade` (`RagEffect.cpp:5282-5313`, used by
//! `EF_GI_EXPLOSION` / Battle Angel).
//!
//! Motion: `EffectPrimitiveMotion.cpp:9948-9993`; renderer: `Render3DCasting`
//! (`EffectPrimitiveRendering.cpp:511-515`), so it reuses the shared
//! `SlotRenderer::Casting`.

use super::super::angles::Angles;
use super::{EffectPrimitiveState, MasterState};

/// One frame of prim 113's slot update.
pub fn on_process(state: &mut EffectPrimitiveState, master: &MasterState) {
    let angles = Angles::shared();
    state.position = master.position;

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;
        slot.rot_start += 4;

        if slot.rot_start > 359 {
            slot.rot_start -= 360;
        }

        if slot.process < 31 {
            slot.alpha_b += 8;

            if slot.alpha_b > 160 {
                slot.alpha_b = 160;
            }
        }

        slot.distance -= 0.2;

        for value in 0..21usize {
            if slot.flag1[value] != 0 {
                continue;
            }

            if slot.process < 91 {
                slot.height[value] = angles.sine((value * 9) as i32) * slot.max_height * angles.sine(slot.process);
            }

            let ceiling = angles.sine((value * 9) as i32) * slot.max_height;

            if ceiling < slot.height[value] {
                slot.height[value] = ceiling;
                slot.flag1[value] = 1;
            }

            if slot.height[value] < 0.0 {
                slot.height[value] = 0.0;
            }
        }
    }
}
