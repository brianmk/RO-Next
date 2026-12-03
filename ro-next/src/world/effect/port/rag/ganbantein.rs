//! `EF_GANBANTEIN` (224) - `CRagEffect::TexturedCrossKind`
//! (`RagEffect.cpp:5469-5520`), used by the Sage skill Ganbantein.
//!
//! The body launches one prim 31 (`PrimWaveSpin`,
//! [`super::super::primitive::wave_spin`]) on frame 0 with four slots:
//! `fullDisplayAngle` 360, level 2 sets `maxHeight` 15 / `riseAngle` 70 (every
//! other level 25/80), `rotStart = index * 90`, `distance = index + 1` and
//! `alphaT = level`; level 3 also sets `size = 17`. Lifetime 300
//! (`EffectTypes.cpp:232`).

use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};

/// `CRagEffect::TexturedCrossKind(const char* name, char level)` -
/// `RagEffect.cpp:5469-5520`.
fn textured_cross_kind(runtime: &mut EffectRuntime, name: &'static str, level: i8) {
    runtime.copy_parent_position();

    if runtime.frame != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let index = runtime.launch(PrimitiveId::WaveSpin, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(index);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(name);
    state.size = if level == 3 { 17.0 } else { 0.0 };

    for slot_index in 0..4usize {
        let slot = &mut state.slots[slot_index];

        slot.life = 1;
        slot.process = 0;
        slot.full_display_angle = 360;

        if level == 2 {
            slot.max_height = 15.0;
            slot.rise_angle = 70;
        } else {
            slot.max_height = 25.0;
            slot.rise_angle = 80;
        }

        slot.rot_start = (slot_index * 90) as i16;
        slot.alpha_b = 0;
        slot.distance = slot_index as f32 + 1.0;
        slot.alpha_t = i16::from(level);
        slot.vec_b_now[1] = 0.0;

        for height in 0..21usize {
            slot.height[height] = 0.0;
            slot.flag1[height] = 0;
        }
    }
}

/// `EF_GANBANTEIN` (224) - `RagEffect.cpp:23503-23505`, lifetime 300
/// (`EffectTypes.cpp:232`). `TexturedCrossKind("effect\\ring_white.tga", 2)`.
#[derive(Debug, Default)]
pub struct Ganbantein;

impl PortedEffect for Ganbantein {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_cross_kind(runtime, "effect\\\\ring_white.tga", 2);
        true
    }
}
