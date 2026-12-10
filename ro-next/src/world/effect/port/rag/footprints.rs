//! Footprint ground decals - `EF_FOOT` (326), `EF_FOOT2` (327),
//! `EF_FOOT3` (447) and `EF_FOOT4` (448).
//!
//! The official bodies are one call to `CRagEffect::TexturedRise`
//! (`RagEffect.cpp:2916-2944`) each:
//!
//! ```c
//! case EF_FOOT:  this->TexturedRise("effect\\foot_l_b.tga", 0); break;
//! case EF_FOOT2: this->TexturedRise("effect\\foot_r_b.tga", 0); break;
//! case EF_FOOT3: this->TexturedRise("effect\\foot_l2.tga", 1); break;
//! case EF_FOOT4: this->TexturedRise("effect\\foot_r2.tga", 1); break;
//! ```
//!
//! `TexturedRise` launches primitive 67 (`RenderSizedSquare`) with the texture
//! lying flat on the ground at `height[0] = -0.2` and `alphaB = 150`; the
//! decal fades one alpha unit every second frame (`EffectPrimitiveMotion.cpp:
//! 9718-9738`). The `large` variant (`1`) uses the bigger footprint textures of
//! the run (`EF_FOOT3`/`EF_FOOT4`), the small one the walk
//! (`EF_FOOT`/`EF_FOOT2`). Lifetimes are 340 frames for all four
//! (`EffectTypes.cpp:335-336`, `:456-457`).
//!
//! The rotation comes from the launch angle the official `LaunchDummyEffect`
//! passes as its fourth argument (`CPlayer::UpdateFootprints`,
//! `RagEffect.cpp:17077-17150`); the port stores it in
//! `EffectRuntime::delta_pos2[0]`, the runtime stand-in for the effect's own
//! `state.deltaPos.x`.

use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};

/// `CRagEffect::TexturedRise(name, large)` - `RagEffect.cpp:2916-2944`.
///
/// Called once on the first frame. `large == 1` selects the 100-unit decal
/// with distance 6, `0` the 0-unit decal with distance 5.
fn textured_rise(runtime: &mut EffectRuntime, texture: &'static str, large: bool) {
    let lifetime = runtime.lifetime;
    // `this->state.deltaPos.x` - the angle the dummy-effect launch carried.
    let angle = runtime.delta_pos2[0] as i16;

    let index = runtime.launch(PrimitiveId::TexturedRise, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(index);

    // `state.renderFlag = RSF_ALPHA`.
    state.render_flag = 1;
    state.duration = lifetime;
    state.texture = Some(texture);

    for slot in &mut state.slots {
        slot.life = 0;
    }

    state.size = if large { 100.0 } else { 0.0 };
    state.slots[0].life = 1;
    state.slots[0].process = 0;
    state.slots[0].distance = if large { 6.0 } else { 5.0 };
    state.slots[0].rise_angle = 0;
    state.slots[0].rot_start = angle;
    state.slots[0].alpha_b = 150;
    state.slots[0].height[0] = -0.2;
}

macro_rules! footprint_body {
    ($name:ident, $texture:literal, $large:literal, $lifetime:literal) => {
        #[doc = concat!("`", stringify!($name), "` - `", $texture, "`, large = ", stringify!($large), ", lifetime ", stringify!($lifetime), ".")]
        #[derive(Debug, Default)]
        pub struct $name;

        impl $name {
            pub fn new() -> Self {
                Self
            }
        }

        impl PortedEffect for $name {
            fn lifetime(&self) -> i32 {
                $lifetime
            }

            fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
                if runtime.frame == 0 {
                    textured_rise(runtime, $texture, $large);
                }

                true
            }
        }
    };
}

// `EF_FOOT` (326) - the walking left foot, small decal.
footprint_body!(Foot, "effect\\foot_l_b.tga", false, 340);
// `EF_FOOT2` (327) - the walking right foot, small decal.
footprint_body!(Foot2, "effect\\foot_r_b.tga", false, 340);
// `EF_FOOT3` (447) - the running left foot, large decal.
footprint_body!(Foot3, "effect\\foot_l2.tga", true, 340);
// `EF_FOOT4` (448) - the running right foot, large decal.
footprint_body!(Foot4, "effect\\foot_r2.tga", true, 340);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::effect::port::runtime::{EffectRuntime, step};

    #[test]
    fn foot_launches_the_small_left_decal() {
        let mut effect = Foot::new();
        let mut runtime = EffectRuntime::new(340, [0.0, 0.0], 1);
        runtime.delta_pos2 = [45.0, 0.0, 0.0];

        step(&mut effect, &mut runtime);

        assert_eq!(runtime.primitives.len(), 1);

        let decal = &runtime.primitives[0].state;
        assert_eq!(decal.count, PrimitiveId::TexturedRise);
        assert_eq!(decal.texture, Some("effect\\foot_l_b.tga"));
        assert_eq!(decal.duration, 340);
        assert_eq!(decal.render_flag, 1);
        assert_eq!(decal.size, 0.0);
        assert_eq!(decal.slots[0].distance, 5.0);
        assert_eq!(decal.slots[0].rot_start, 45);
        // The decal is launched and stepped once in the same frame, so the
        // first `process % 2 == 1` fade already ran (150 -> 149).
        assert_eq!(decal.slots[0].alpha_b, 149);
        assert_eq!(decal.slots[0].process, 1);
        assert_eq!(decal.slots[0].height[0], -0.2);
    }

    #[test]
    fn foot3_launches_the_large_running_decal() {
        let mut effect = Foot3::new();
        let mut runtime = EffectRuntime::new(340, [0.0, 0.0], 1);

        step(&mut effect, &mut runtime);

        let decal = &runtime.primitives[0].state;
        assert_eq!(decal.texture, Some("effect\\foot_l2.tga"));
        assert_eq!(decal.size, 100.0);
        assert_eq!(decal.slots[0].distance, 6.0);
    }

    #[test]
    fn the_decal_fades_over_time() {
        let mut effect = Foot::new();
        let mut runtime = EffectRuntime::new(340, [0.0, 0.0], 1);

        for _ in 0..20 {
            step(&mut effect, &mut runtime);
        }

        assert!(runtime.primitives[0].state.slots[0].alpha_b < 150);
    }
}
