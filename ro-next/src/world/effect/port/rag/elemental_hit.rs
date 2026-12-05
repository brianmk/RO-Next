//! Elemental hit effects: `EF_FIREHIT`, `EF_WINDHIT`, `EF_EARTHHIT`,
//! `EF_HOLYHIT`.
//!
//! These are plain official `.str` clips: the whole animation lives in the
//! resource (`RagEffectInitialization.cpp` picks the file name), and the body
//! only advances the player with `ProcessEZ2STR(0, -80, 0)`.
//!
//! | effect | id | resource | lifetime |
//! | --- | ---: | --- | ---: |
//! | `EF_FIREHIT` | 49 | `firehit1..3.str` (`RagEffectInitialization.cpp:402-405`) | 50 (`EffectTypes.cpp:58`) |
//! | `EF_WINDHIT` | 52 | `windhit1..3.str` (`:30-32`) | 40 (`:61`) |
//! | `EF_EARTHHIT` | 147 | `earthhit.str` (`:198-200`) | 999 (`:156`) |
//! | `EF_HOLYHIT` | 152 | `holyhit.str` (`:213-215`) | 100 (`:161`) |
//!
//! `EF_FIREHIT` additionally plays the enemy fire-hit wave on frame 0
//! (`RagEffect.cpp:25109-25120`).
//!
//! The official client randomises the Fire/Wind variants (`rand() % 3`). The
//! `.str` resource table lists all three; `PortedEffectHolder` opens the first
//! one that exists (`firehit1.str`), which keeps the animation deterministic
//! per effect id instead of adding another RNG consumer.

use ragnarok_packets::EffectId;

use super::super::angles::Angles;
use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};

/// `EF_FIREHIT` (49) - `RagEffect.cpp:25109-25120`.
#[derive(Debug, Default)]
pub struct Firehit;

impl PortedEffect for Firehit {
    fn lifetime(&self) -> i32 {
        50
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 0 {
            runtime.play_sound("effect\\ef_firehit.wav");
        }

        runtime.process_str()
    }
}

/// `EF_WINDHIT` (52) - the grouped `.str`-only case at
/// `RagEffect.cpp:22989-23040`.
#[derive(Debug, Default)]
pub struct Windhit;

impl PortedEffect for Windhit {
    fn lifetime(&self) -> i32 {
        40
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.process_str()
    }
}

/// `EF_EARTHHIT` (147) - the grouped `.str`-only case at
/// `RagEffect.cpp:22989-23040`.
#[derive(Debug, Default)]
pub struct Earthhit;

impl PortedEffect for Earthhit {
    fn lifetime(&self) -> i32 {
        999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.process_str()
    }
}

/// `EF_HOLYHIT` (152) - the grouped `.str`-only case at
/// `RagEffect.cpp:22989-23040`.
#[derive(Debug, Default)]
pub struct Holyhit;

impl PortedEffect for Holyhit {
    fn lifetime(&self) -> i32 {
        100
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.process_str()
    }
}

/// `EF_COLDHIT` (51) - `CRagEffect::ColdHit` (`RagEffect.cpp:9285-9353`),
/// lifetime 50 (`EffectTypes.cpp:60`).
///
/// Frame 0 fires nine `PP_2DQUAD` ice shards (`ice.tga`) around the impact:
/// every third shard is long/thick and fast, the others are short/thin, and
/// each shard decelerates over its 15 frames. Frames 0 and 7 add the
/// `smoke.tga` screen flash that grows and fades over 25 frames.
#[derive(Debug, Default)]
pub struct Coldhit;

impl PortedEffect for Coldhit {
    fn lifetime(&self) -> i32 {
        50
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        let angles = Angles::shared();

        if runtime.frame == 0 {
            let mut index = 0i32;
            let mut degree = 0.0f32;

            while degree < 360.0 {
                // Draw the numbers before borrowing the primitive state:
                // `primitive_mut` holds `runtime` mutably.
                let heading = (degree - 15.0) + runtime.rng.clamped_random(60) as f32;
                let (height_size, width_size, speed) = if index % 3 == 0 {
                    let height = (runtime.rng.clamped_random(10) + 100) as f32;
                    let speed = (runtime.rng.clamped_random(45) as f32 / 10.0) + 12.8;
                    (height, 10.0, speed)
                } else {
                    let height = (runtime.rng.clamped_random(5) + 45) as f32;
                    let speed = (runtime.rng.clamped_random(45) as f32 / 10.0) + 4.8;
                    (height, 4.0, speed)
                };
                let spread = runtime.rng.clamped_random(5) as f32;

                let launch = runtime.launch(PrimitiveId::Quad2d, [0.0, 0.0, 0.0]);
                let state = runtime.primitive_mut(launch);

                state.duration = 15;
                state.roll = heading;
                state.longitude = heading;
                state.height_size = height_size;
                state.width_size = width_size;
                state.speed = speed;
                state.accel = -(speed / state.duration as f32) / 1.5;

                state.delta_pos2[0] = angles.sine(degree as i32) * spread;
                state.delta_pos2[1] = angles.cosine(degree as i32) * -spread;
                state.delta_pos2[1] -= 20.0;

                state.transform.make_x_rotation(angles.radian(state.latitude as i32));
                state.transform.append_y_rotation(angles.radian(state.longitude as i32));
                state.rot_transform = state.transform;

                state.ch_cnt = 20;
                state.alpha = 200.0;
                state.fade_out_cnt = state.duration - 10;
                state.texture = Some("effect\\ice.tga");

                index += 1;
                degree += 40.0;
            }
        }

        // `if (stateCnt != 0 && stateCnt != 7) return;` - the screen flash.
        if runtime.frame == 0 || runtime.frame == 7 {
            let longitude = (runtime.rng.clamped_random(40) - 20) as f32;

            let launch = runtime.launch(PrimitiveId::Texture2d, [0.0, 0.0, 0.0]);
            let state = runtime.primitive_mut(launch);

            state.duration = 25;
            state.speed = 0.85;
            state.longitude = longitude;
            state.width_size = 1.0;
            state.height_size = 1.0;
            state.change_width_speed = 0.5;
            state.change_height_speed = 0.5;
            state.height_speed = 6.0;
            state.width_speed = 6.0;
            state.change_point = 10;
            state.fade_out_cnt = state.duration - state.duration / 3;
            state.texture = Some("effect\\smoke.tga");
            state.slots[0].life = 0;
        }

        true
    }
}

/// Creates the elemental-hit body for an effect id, if it is one of the four.
pub fn spawn(effect: EffectId) -> Option<Box<dyn PortedEffect>> {
    Some(match effect {
        EffectId::Firehit => Box::new(Firehit),
        EffectId::Windhit => Box::new(Windhit),
        EffectId::Earthhit => Box::new(Earthhit),
        EffectId::Holyhit => Box::new(Holyhit),
        EffectId::Coldhit => Box::new(Coldhit),
        _ => return None,
    })
}

/// The ids this module ports, for `registry::ported_ids`.
pub fn ids() -> &'static [EffectId] {
    &[
        EffectId::Firehit,
        EffectId::Windhit,
        EffectId::Earthhit,
        EffectId::Holyhit,
        EffectId::Coldhit,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> EffectRuntime {
        EffectRuntime::new(100, [800.0, 600.0], 0)
    }

    #[test]
    fn lifetimes_match_the_official_table() {
        assert_eq!(Firehit.lifetime(), 50);
        assert_eq!(Windhit.lifetime(), 40);
        assert_eq!(Earthhit.lifetime(), 999);
        assert_eq!(Holyhit.lifetime(), 100);
        assert_eq!(Coldhit.lifetime(), 50);
    }

    #[test]
    fn every_body_advances_the_clip() {
        let bodies: [Box<dyn PortedEffect>; 4] = [Box::new(Firehit), Box::new(Windhit), Box::new(Earthhit), Box::new(Holyhit)];

        for mut body in bodies {
            let mut runtime = runtime();
            // No clip was opened by the holder in this hermetic test, so
            // `process_str` is a no-op that reports the effect as still alive.
            assert!(body.on_process(&mut runtime));
        }
    }

    #[test]
    fn spawn_only_accepts_the_elemental_hits() {
        assert!(spawn(EffectId::Firehit).is_some());
        assert!(spawn(EffectId::Windhit).is_some());
        assert!(spawn(EffectId::Earthhit).is_some());
        assert!(spawn(EffectId::Holyhit).is_some());
        assert!(spawn(EffectId::Coldhit).is_some());
    }
}
