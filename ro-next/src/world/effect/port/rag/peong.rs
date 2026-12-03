//! `EF_PEONG` (411) - `CRagEffect::TexturedScatterArc` +
//! `CRagEffect::WhiteLightTrail` (`RagEffect.cpp:5552-5605`, `:13451-13516`).
//!
//! The dispatch (`RagEffect.cpp:24295-24306`) runs `WhiteLightTrail` 30 times,
//! then for each quarter of the circle (0/90/180/270) calls
//! `TexturedScatterArc` for `peong1`, `peong2`, `peong3` and `peong2` again.
//! `TexturedScatterArc` launches a `PP_PEONG` (94) primitive with four
//! scattered slots on `phase == 0` (remapped to 35); lifetime 300
//! (`EffectTypes.cpp:420`).

use super::super::angles::Angles;
use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};
use super::white_light_trail;

/// `CRagEffect::TexturedScatterArc(const char* name, short angle, short phase)`
/// - `RagEffect.cpp:5552-5605`.
fn textured_scatter_arc(runtime: &mut EffectRuntime, name: &'static str, angle: i16, phase: i16) {
    let phase = match phase as i8 {
        0 => 35,
        1 => 0,
        _ => phase,
    };

    if runtime.frame != i32::from(phase) {
        return;
    }

    let angles = Angles::shared();
    let lifetime = runtime.lifetime;

    let mut draws = [(0.0f32, 0i16, 0i16); 4];

    for draw in draws.iter_mut() {
        let distance = runtime.rng.clamped_random(11) as f32 * 0.2 + 2.5;
        let direction = (runtime.rng.clamped_random(90) as i16 + angle) % 360;
        let process = -(runtime.rng.clamped_random(11) as i16);

        *draw = (distance, direction, process);
    }

    let mut heights = [[0i16; 4]; 4];
    for row in heights.iter_mut() {
        for value in row.iter_mut() {
            *value = runtime.rng.clamped_random(360) as i16;
        }
    }

    let launch = runtime.launch(PrimitiveId::Peong, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(name);
    state.size = 0.0;

    for (index, slot) in state.slots.iter_mut().enumerate() {
        let (distance, direction, process) = draws[index];

        slot.life = 1;
        slot.distance = distance;
        slot.alpha_b = 0;
        slot.process = i32::from(process);
        slot.rise_angle = direction;
        slot.max_height = 0.03;
        slot.vec_b_pre[0] = angles.cosine(i32::from(direction)) * 4.0;
        slot.vec_b_pre[2] = angles.sine(i32::from(direction)) * 4.0;
        slot.vec_b_pre[1] = 0.0;
        slot.vec_b_now[1] = -4.0;

        for (height, value) in heights[index].iter().enumerate() {
            slot.height[height] = f32::from(*value);
        }
    }
}

/// `EF_PEONG` (411) - `RagEffect.cpp:24295-24306`, lifetime 300
/// (`EffectTypes.cpp:420`).
#[derive(Debug, Default)]
pub struct Peong;

impl PortedEffect for Peong {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();

        if runtime.frame != 0 {
            return true;
        }

        for _ in 0..30 {
            white_light_trail::spawn_trail(runtime, "effect\\\\whitelight.tga", 0);
        }

        for quarter in 0..4i16 {
            let angle = quarter * 90;

            for name in [
                "effect\\\\peong1.tga",
                "effect\\\\peong2.tga",
                "effect\\\\peong3.tga",
                "effect\\\\peong2.tga",
            ] {
                textured_scatter_arc(runtime, name, angle, 0);
            }
        }

        true
    }
}
