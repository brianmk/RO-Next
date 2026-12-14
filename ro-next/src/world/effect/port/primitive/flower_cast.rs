//! prim 108 (`PP_FLOWERCAST`) - `CEffectPrim::PrimFlowerCast`,
//! `EffectPrimitiveMotion.cpp:3459-3522`, dispatch `:8371-8372`.
//!
//! The four-slot flower rings of `CRagEffect::TexturedSlashAir`
//! (`RagEffect.cpp:16885-16965`), used by `EF_FLOWERCAST` (488). Drawn by the
//! shared `Render3DCasting` (`EffectPrimitiveRendering.cpp:510`).
//!
//! Each live slot raises a 21-sample height profile sampled from `maxHeight`
//! and a sine wave; the alpha ramps up for 20 frames, holds, then drains after
//! frame 110.

use super::{Angles, EffectPrimitiveState, MasterState};

/// One frame of `PrimFlowerCast`.
pub fn on_process(state: &mut EffectPrimitiveState, angles: &Angles, master: &MasterState) {
    // `FollowMaster(*this)`.
    state.position = master.position;

    // `const int middle = (21 - 1) / 2; const int m2 = 90 / middle;`
    const MIDDLE: i32 = 10;
    const M2: i32 = 9;

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;

        if slot.rot_start >= 360 {
            slot.rot_start -= 360;
        }

        let sinwave = angles.sine((slot.process % 90) * 4) * 2.5;
        slot.max_height = slot.vec_t_now[1] + sinwave;

        if slot.rise_angle >= 360 {
            slot.rise_angle -= 360;
        }

        if slot.rise_angle < 0 {
            slot.rise_angle += 360;
        }

        if slot.process > 110 {
            slot.alpha_b -= 1;

            if slot.alpha_b < 0 {
                slot.alpha_b = 0;
            }
        } else if slot.process < 20 {
            slot.alpha_b += 5;

            if slot.alpha_b > 180 {
                slot.alpha_b = 180;
            }
        }

        for value in 0..21usize {
            if slot.flag1[value] != 0 {
                continue;
            }

            let sin_limit = 90 + (value as i32 - MIDDLE) * M2;

            slot.height[value] = if slot.process <= 90 {
                slot.max_height * angles.sine(sin_limit) * angles.sine(slot.process)
            } else {
                slot.max_height * angles.sine(sin_limit)
            };

            let maximum = slot.max_height * angles.sine(sin_limit);

            if slot.height[value] > maximum {
                slot.height[value] = maximum;
                slot.flag1[value] = 1;
            }

            if slot.height[value] < 0.0 {
                slot.height[value] = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::effect::port::primitive::{EffectPrimitiveSlot, PrimitiveId};

    fn flower() -> EffectPrimitiveState {
        let mut state = EffectPrimitiveState {
            count: PrimitiveId::FlowerCast,
            duration: 400,
            size: 4.0,
            ..Default::default()
        };
        state.slots[0] = EffectPrimitiveSlot {
            life: 1,
            max_height: 27.0,
            vec_t_now: [85.0, 27.0, 0.0],
            ..Default::default()
        };
        state
    }

    #[test]
    fn flower_cast_is_primitive_108() {
        assert_eq!(PrimitiveId::FlowerCast.id(), 108);
    }

    #[test]
    fn the_alpha_ramps_up_then_holds() {
        let angles = Angles::new();
        let mut state = flower();

        on_process(&mut state, &angles, &MasterState::default());
        assert_eq!(state.slots[0].alpha_b, 5);

        for _ in 0..4 {
            on_process(&mut state, &angles, &MasterState::default());
        }
        assert_eq!(state.slots[0].alpha_b, 25);
    }

    #[test]
    fn the_height_profile_follows_the_sine_wave() {
        let angles = Angles::new();
        let mut state = flower();
        state.slots[0].process = 90;

        on_process(&mut state, &angles, &MasterState::default());

        // Middle sample (value 10) uses sin(90 deg) = 1 on both sides.
        assert!((state.slots[0].height[10] - state.slots[0].max_height).abs() < 1e-4);
        assert!(state.slots[0].height[0] < state.slots[0].height[10]);
    }
}
