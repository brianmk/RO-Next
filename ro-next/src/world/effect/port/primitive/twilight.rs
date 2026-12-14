//! `PP_TWILIGHT` (123) - `CEffectPrim::PrimTwilight`,
//! `EffectPrimitiveMotion.cpp:4353-4410`; dispatch `:9641-9642`.
//!
//! `FaceCamera` + `FollowMaster`, then per live slot: alpha ramps +5 up to
//! frame 50 and −5 after `rotStart` (the per-slot lifetime), the two angle
//! pairs drift one degree with the `SafeRandom` re-roll, `vecBNow` drifts by
//! `0.1 * sin(height[0])` / `sin(height[2])`, `height[8]` and
//! `fullDisplayAngle` wrap at 360. Renderer: `RenderFieldPanel`
//! (`EffectPrimitiveRendering.cpp:583-585`), already ported as
//! [`super::super::render_slots::SlotRenderer::FieldPanel`].

use super::super::angles::Angles;
use super::super::runtime::EffectRng;
use super::{EffectPrimitiveSlot, EffectPrimitiveState, MasterState};

/// `FaceCamera(EffectPrimitiveSlot*)` - `EffectPrimitiveMotion.cpp:100-114`.
fn face_camera(slots: &mut [EffectPrimitiveSlot; 4], master: &MasterState) {
    let yaw = master.camera_yaw as i16 as i32;
    slots[0].alpha_t = (360 - yaw) as i16;

    let pitch = master.camera_pitch as i16 as i32;
    let mut alpha_t = 360 - pitch + 90;

    if alpha_t >= 360 {
        alpha_t -= 360;
    }

    slots[1].alpha_t = alpha_t as i16;
}

/// One frame of `PrimTwilight`.
pub fn on_process(state: &mut EffectPrimitiveState, angles: &Angles, master: &MasterState, rng: &mut EffectRng) -> bool {
    face_camera(&mut state.slots, master);
    state.position = master.position;

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;

        if slot.process < 50 {
            slot.alpha_b += 5;
        }

        if slot.process > i32::from(slot.rot_start) {
            slot.alpha_b -= 5;
        }

        for axis in (0..4).step_by(2) {
            if slot.height[axis + 1] > slot.height[axis] {
                slot.height[axis] += 1.0;

                if slot.height[axis] > 359.0 {
                    slot.height[axis] = 359.0;
                }

                if slot.height[axis] > slot.height[axis + 1] {
                    slot.height[axis + 1] = rng.clamped_random(slot.height[axis] as i32) as f32;
                }
            } else {
                slot.height[axis] -= 1.0;

                if slot.height[axis] < 0.0 {
                    slot.height[axis] = 0.0;
                }

                if slot.height[axis] <= slot.height[axis + 1] {
                    slot.height[axis + 1] = (359 - rng.clamped_random(slot.height[axis] as i32)) as f32;
                }
            }
        }

        slot.vec_b_now[0] += 0.1 * angles.raw_sine(slot.height[0].max(0.0) as usize);
        slot.vec_b_now[2] += 0.1 * angles.raw_sine(slot.height[2].max(0.0) as usize);

        slot.height[8] += 1.0;

        if slot.height[8] >= 360.0 {
            slot.height[8] -= 360.0;
        }

        let full_display_angle = i32::from(slot.full_display_angle) + 1;
        slot.full_display_angle = if full_display_angle >= 360 {
            (full_display_angle - 360) as i16
        } else {
            full_display_angle as i16
        };
    }

    true
}
