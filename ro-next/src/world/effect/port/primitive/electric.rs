//! `PP_ELECTRIC` (101) - `CRagEffect::ElectricRingLate`'s expanding electric
//! rings (`EF_ELECTRIC`, Star Gladiator Feel).
//!
//! Motion: `EffectPrimitiveMotion.cpp:8489-8533`; renderer:
//! `RenderLightningArc` (`EffectPrimitiveRendering.cpp:1818-1860`, dispatch
//! `:446-448`).

use super::{EffectPrimitiveState, MasterState};

/// One frame of the official `case PP_ELECTRIC`.
pub fn on_process(state: &mut EffectPrimitiveState, master: &MasterState) -> bool {
    state.position = master.position;

    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;
        let process = slot.process;

        if process <= 0 {
            continue;
        }

        slot.distance += 0.4;

        if slot.distance > 15.0 {
            slot.alpha_b -= 2;
        }

        if process <= 25 {
            let roll = sync_rand(process as u32, index as u32, 17) % 4;
            slot.alpha_b += (roll + 5) as i16;
        }

        if slot.alpha_b < 0 {
            slot.alpha_b = 0;
        }

        if process == 1 {
            let segments = slot.vec_t_now[1] as usize;

            for _ in 0..21usize {
                slot.height[0] += 9.0;

                if slot.height[0] > 180.0 {
                    slot.height[0] = 180.0;
                } else if segments >= 1 {
                    let mut value = segments;
                    while value >= 1 {
                        slot.height[value] = slot.height[value - 1];
                        slot.flag1[value] = slot.flag1[value - 1];
                        value -= 1;
                    }
                }
            }
        }
    }

    true
}

/// Deterministic stand-in for the official `rand() % 4` call (the renderer is
/// free of RNG state, so the motion derives its rolls from the frame).
fn sync_rand(process: u32, index: u32, salt: u32) -> i32 {
    let mut hash = process
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(index.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(salt.wrapping_mul(0xC2B2_AE35));
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0x27D4_EB2D);
    hash ^= hash >> 15;
    (hash % 4) as i32
}

/// One frame of the official `case PP_ELECTRIC2` - `PrimElectric2`
/// (`EffectPrimitiveMotion.cpp:3403-3453`).
pub fn on_process2(state: &mut EffectPrimitiveState, _master: &MasterState) -> bool {
    for index in 0..4usize {
        let slot = &mut state.slots[index];

        if slot.life != 1 {
            continue;
        }

        slot.process += 1;
        let process = slot.process;

        if process <= 0 {
            continue;
        }

        slot.distance += 0.6;

        if process <= 10 {
            let boost = sync_rand(process as u32, index as u32, 29).clamp(0, 5);
            slot.alpha_b += (boost + 15) as i16;
        }

        if process > 20 {
            slot.alpha_b -= 5;
        }

        if slot.alpha_b < 0 {
            slot.alpha_b = 0;
        }

        if process == 1 {
            for _ in 0..21usize {
                slot.height[0] += 18.0;

                if slot.height[0] >= 360.0 {
                    slot.height[0] -= 360.0;
                    continue;
                }

                let mut value = slot.vec_t_now[1] as usize;
                while value >= 1 {
                    slot.height[value] = slot.height[value - 1];
                    value -= 1;
                }
            }
        } else {
            let segments = slot.vec_t_now[1] as usize;

            for value in 0..=segments.min(20) {
                slot.height[value] += 8.0;

                if slot.height[value] >= 360.0 {
                    slot.height[value] -= 360.0;
                }

                if slot.height[value] < 0.0 {
                    slot.height[value] += 360.0;
                }
            }
        }
    }

    true
}
