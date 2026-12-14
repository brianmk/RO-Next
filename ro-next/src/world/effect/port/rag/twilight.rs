//! `EF_TWILIGHT1/2/3` (497-499) - `CRagEffect::ScatterItemIcons`
//! (`RagEffect.cpp:8680-8749`).
//!
//! Frame 0 launches one `PP_TWILIGHT` (123) primitive with four item-icon
//! slots scattered in a 160×160 box around the caster, each at a random drop
//! below the caster's feet (up to 66 units) and rising with `PrimTwilight`'s
//! drift. The icon is chosen by `kind`: 0 = white herb, 1 = white slim potion,
//! 2 = a random one of flame bottle / acid bottle / alcohol. Lifetime 300
//! (`EffectTypes.cpp:582-584`).

use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};

/// `CRagEffect::ScatterItemIcons(char kind)` - `RagEffect.cpp:8680-8749`.
fn scatter_item_icons(runtime: &mut EffectRuntime, kind: i8) {
    runtime.copy_parent_position();

    if runtime.frame != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let position = runtime.position;

    let texture = match kind {
        0 => "유저인터페이스\\\\item\\\\하얀허브.bmp",
        1 => "유저인터페이스\\\\item\\\\화이트슬림포션.bmp",
        _ => {
            let pick = runtime.rng.clamped_random(3);

            match pick {
                0 => "유저인터페이스\\\\item\\\\화염병.bmp",
                1 => "유저인터페이스\\\\item\\\\염산병.bmp",
                _ => "유저인터페이스\\\\item\\\\알코올.bmp",
            }
        }
    };

    let mut draws = [(0i16, 0.0f32, 0.0f32, 0.0f32, f32::from(0i16)); 4];

    for draw in draws.iter_mut() {
        let display_angle = runtime.rng.clamped_random(360) as i16;
        let offset_x = (runtime.rng.clamped_random(160) - 80) as f32;
        let offset_z = (runtime.rng.clamped_random(160) - 80) as f32;
        let drop = runtime.rng.clamped_random(66) as f32;

        *draw = (display_angle, offset_x, offset_z, drop, 0.0);
    }

    let mut heights = [[0i16; 4]; 4];
    let mut distances = [0.0f32; 4];
    let mut height8 = [0i16; 4];

    for index in 0..4usize {
        for value in heights[index].iter_mut() {
            *value = runtime.rng.clamped_random(360) as i16;
        }

        distances[index] = runtime.rng.clamped_random(11) as f32 * 0.1 + 3.0;
        height8[index] = runtime.rng.clamped_random(360) as i16;
    }

    let launch = runtime.launch(PrimitiveId::Twilight, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(texture);

    for (index, slot) in state.slots.iter_mut().enumerate() {
        let (display_angle, offset_x, offset_z, drop, _) = draws[index];

        slot.life = 1;
        slot.process = 0;
        slot.height[7] = 3.0;
        slot.full_display_angle = display_angle;
        slot.alpha_b = 0;
        slot.flag1[0] = 0;
        slot.rot_start = (lifetime - 50) as i16;
        slot.vec_b_now[0] = position[0] + offset_x;
        slot.vec_b_now[2] = position[2] + offset_z;
        slot.vec_b_now[1] = position[1] - 5.0 - drop;

        for (value, height) in slot.height.iter_mut().take(4).enumerate() {
            *height = f32::from(heights[index][value]);
        }

        slot.distance = distances[index];
        slot.height[8] = f32::from(height8[index]);
        slot.flag1[2] = 7;
    }
}

/// One of the three Twilight ammunition effects.
#[derive(Debug, Default)]
pub struct Twilight {
    kind: i8,
}

impl Twilight {
    pub const fn new(kind: i8) -> Self {
        Self { kind }
    }
}

impl PortedEffect for Twilight {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        scatter_item_icons(runtime, self.kind);
        true
    }
}
