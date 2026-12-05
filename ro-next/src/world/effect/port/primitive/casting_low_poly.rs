//! `PP_3DCASTING_LOWPOLY` (36) - the slot motion shared by
//! `CRagEffect::TexturedFlare` (`RagEffect.cpp:4803-4835`).
//!
//! `EffectPrimitiveMotion.cpp:8924-8959` advances up to four slots: each slot
//! drifts outwards (`distance += 0.04`), its `riseAngle` decays to 10 (then the
//! slot fades), its alpha ramps up below `distance 2.5` and down above it, and
//! its 21 height samples are rebuilt from two sine terms. The renderer is
//! `Render3DCasting_LowPolygon`
//! (`render_slots::render_3d_casting_low_polygon`).

use super::super::angles::Angles;
use super::EffectPrimitiveState;

/// One frame of prim 36's slot update.
pub fn on_process(state: &mut EffectPrimitiveState, master: &super::MasterState) {
    let angles = Angles::shared();
    state.position = master.position;

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;
        slot.distance += 0.04;
        slot.rise_angle -= 1;

        if slot.rise_angle < 10 {
            slot.rise_angle = 10;
            slot.alpha_b = 0;
        }

        if slot.distance < 2.5 {
            slot.alpha_b += 20;
        } else {
            slot.alpha_b -= 2;

            if slot.alpha_b < 1 {
                slot.alpha_b = 0;
                slot.distance = 2.14;
                slot.rise_angle = 74;
            }
        }

        for sample in 0..21usize {
            // `index * 45 < 90` - slots 0 and 1 use the plain process angle,
            // slots 2 and 3 double it.
            let angle = if index * 45 < 90 {
                slot.process + index as i32 * 90
            } else {
                (slot.process + index as i32 * 45) * 2
            };

            slot.height[sample] =
                slot.max_height + slot.max_height * angles.sine((sample * 9) as i32) * 0.3 * angles.sine(angle.rem_euclid(360));
        }
    }
}
