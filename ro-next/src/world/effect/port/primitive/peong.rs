//! `PP_PEONG` (94) - `CEffectPrim::PrimPeong`,
//! `EffectPrimitiveMotion.cpp:2392-2436`; dispatch at `:8854-8856`.
//!
//! `FaceCamera` orients the slots; each live slot accumulates a rising
//! `vecBPre` (cos/sin of `riseAngle` times `maxHeight`), then bounces its
//! height with `sin(process * 2) * maxHeight * 50`. The alpha ramps up 2/frame
//! for the first 25 frames and down 1/frame after frame 70.
//!
//! The renderer is [`super::super::render_slots::render_peong`]. The body that
//! spawns it is `CRagEffect::TexturedScatterArc` (see `rag/peong.rs`).

use super::super::angles::Angles;
use super::{EffectPrimitiveState, MasterState};

/// `FaceCamera(EffectPrimitiveSlot*)` - `EffectPrimitiveMotion.cpp:100-114`
/// (identical to the one in `peong_up.rs`, kept local like the original).
fn face_camera(slots: &mut [super::EffectPrimitiveSlot; 4], master: &MasterState) {
    let yaw = master.camera_yaw as i16 as i32;
    slots[0].alpha_t = (360 - yaw) as i16;

    let pitch = master.camera_pitch as i16 as i32;
    let mut alpha_t = 360 - pitch + 90;

    if alpha_t >= 360 {
        alpha_t -= 360;
    }

    slots[1].alpha_t = alpha_t as i16;
}

/// One frame of `PrimPeong`.
pub fn on_process(state: &mut EffectPrimitiveState, angles: &Angles, master: &MasterState) -> bool {
    face_camera(&mut state.slots, master);

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;

        if slot.process <= 0 {
            continue;
        }

        if slot.process <= 90 {
            let cosine = angles.cosine(slot.rise_angle as i32);
            let sine = angles.sine(slot.rise_angle as i32);

            slot.vec_b_pre[0] += cosine * slot.max_height;
            slot.vec_b_pre[2] += sine * slot.max_height;

            let mut angle = slot.process * 2;

            if angle >= 360 {
                angle -= 360;
            }

            slot.vec_b_pre[1] = slot.vec_b_now[1] - angles.sine(angle) * slot.max_height * 50.0;
        }

        if slot.process <= 25 {
            slot.alpha_b += 2;
        }

        if slot.process > 70 {
            slot.alpha_b -= 1;
        }

        if slot.alpha_b < 0 {
            slot.alpha_b = 0;
        }
    }

    true
}
