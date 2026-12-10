//! `EF_FLOWERCAST` (488) - `RagEffect.cpp:23605-23619`.
//!
//! The "comfort" (Angelus-like) flower rings of the Star Gladiator skills
//! `SG_SUN_WARM` (428) / `SG_MOON_WARM` (429) / `SG_STAR_WARM` (430) in the
//! 2019 client table (`EF_FLOWERCAST = 488`, `skilleffectinfolist`), and the
//! shared soul-link/kaizel case family in the decompilation. The body:
//!
//! * plays `effect\T_안락한마법.wav` on frame 5,
//! * requests the `0x800` outline flag with the official
//!   `outlineAlpha = stateCnt` ramp (0..200, then 400-stateCnt), and
//! * spawns two `TexturedSlashAir("effect\ring_blue.tga", 4, phase)`
//!   primitives (`RagEffect.cpp:16885-16965`) on frame 0.
//!
//! Lifetime 400 (`EffectTypes.cpp:497`).

use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};

/// One `TexturedSlashAir(name, size, phase)` slot layout
/// (`RagEffect.cpp:16885-16965`, primitive 108).
fn launch_slash_air(runtime: &mut EffectRuntime, phase: u8) {
    let lifetime = runtime.lifetime;
    let index = runtime.launch(PrimitiveId::FlowerCast, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(index);

    // `state.renderFlag = RSF_ALPHA | RSF_CUSTOM_BLEND`.
    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some("effect\\ring_blue.tga");
    state.size = 4.0;

    let (distance, rise_angle, max_height, rot_start): ([f32; 4], [i16; 4], [f32; 4], [i16; 4]) = if phase == 0 {
        (
            [4.5, 5.0, 5.5, 5.0],
            [85, 80, 70, 75],
            [27.0, 28.0, 29.0, 30.0],
            [0, 90, 180, 270],
        )
    } else {
        (
            [5.5, 6.0, 6.5, 6.0],
            [50, 55, 65, 60],
            [30.0, 29.0, 28.0, 27.0],
            [90, 180, 270, 0],
        )
    };

    for slot_index in 0..4usize {
        let slot = &mut state.slots[slot_index];

        slot.life = 1;
        slot.process = 0;
        slot.full_display_angle = 315;
        slot.alpha_b = 0;
        slot.vec_b_now = [0.0, 0.0, 0.0];
        slot.distance = distance[slot_index];
        slot.rise_angle = rise_angle[slot_index];
        slot.max_height = max_height[slot_index];
        slot.rot_start = rot_start[slot_index];
        slot.vec_t_now = [f32::from(rise_angle[slot_index]), max_height[slot_index], 0.0];
        slot.height = [0.0; 21];
        slot.flag1 = [0; 21];
    }
}

#[derive(Debug, Default)]
pub struct Flowercast;

impl Flowercast {
    pub fn new() -> Self {
        Self
    }
}

impl PortedEffect for Flowercast {
    fn lifetime(&self) -> i32 {
        400
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();

        if runtime.frame == 5 {
            runtime.play_sound("effect\\T_안락한마법.wav");
        }

        if runtime.frame == 0 {
            launch_slash_air(runtime, 0);
            launch_slash_air(runtime, 1);
        }

        // `if ((flags & 0x800) == 0) { flags += 0x800; ... }` - the actor
        // clears its flags every frame, so the ramp is written every frame.
        if runtime.parent_flags & 0x800 == 0 {
            runtime.add_parent_flags(0x800);

            let alpha = if runtime.frame < 200 {
                runtime.frame.clamp(0, 255) as u8
            } else if runtime.frame < 400 {
                (400 - runtime.frame).clamp(0, 255) as u8
            } else {
                0
            };

            runtime.set_parent_outline_alpha(alpha);
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::effect::port::runtime::{EffectRuntime, step};

    #[test]
    fn flowercast_launches_the_two_flower_rings() {
        let mut effect = Flowercast::new();
        let mut runtime = EffectRuntime::new(400, [0.0, 0.0], 1);

        step(&mut effect, &mut runtime);

        assert_eq!(runtime.primitives.len(), 2);

        let first = &runtime.primitives[0].state;
        assert_eq!(first.count, PrimitiveId::FlowerCast);
        assert_eq!(first.texture, Some("effect\\ring_blue.tga"));
        assert_eq!(first.render_flag, 5);
        assert_eq!(first.size, 4.0);
        assert_eq!(first.slots[0].distance, 4.5);
        assert_eq!(first.slots[1].rot_start, 90);
        // The primitive motion already ran one step in the same frame, so
        // `maxHeight` is the `vecTNow.y` base plus the first sine wave.
        assert!((first.slots[2].vec_t_now[1] - 29.0).abs() < 1e-6);
        assert!((first.slots[2].max_height - 29.0).abs() < 3.0);

        let second = &runtime.primitives[1].state;
        assert_eq!(second.slots[0].distance, 5.5);
        assert_eq!(second.slots[0].rot_start, 90);
    }

    #[test]
    fn flowercast_ramps_the_outline_and_plays_its_sound() {
        let mut effect = Flowercast::new();
        let mut runtime = EffectRuntime::new(400, [0.0, 0.0], 1);

        for _ in 0..6 {
            step(&mut effect, &mut runtime);
        }

        assert_eq!(runtime.parent_flags & 0x800, 0x800);
        assert_eq!(runtime.parent_outline_alpha, Some(5));
        assert!(runtime.sounds.iter().any(|sound| sound.contains("T_안락한마법")));
    }
}
