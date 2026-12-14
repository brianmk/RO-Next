//! `RenderSizedSquare` motion bodies - prims 26, 28, 67 and 161.
//!
//! The official renderer dispatch puts ids 26, 28, 39, 67, 88 and 161 in the
//! same `RenderSizedSquare` arm (`EffectPrimitiveRendering.cpp:416-419`); the
//! port already had 39 (`halo.rs`) and 88 (`grow_follow.rs`). This module adds
//! the remaining four motions:
//!
//! * 26 - `CRagEffect::Map_MagicZone`'s rotating magic-zone decal
//!   (`EF_MAP_MAGICZONE`, `EF_GLOW4`, `EF_GLOW_BLACK`), the inline `case 26`
//!   at `EffectPrimitiveMotion.cpp:8755-8779`.
//! * 28 - `CRagEffect::TexturedDoubleRing`'s two counter-rotating rings
//!   (`EF_LEVEL99_6`, `EF_GREEN99_6`, `EF_LEVEL99_150`), the inline `case 28`
//!   at `EffectPrimitiveMotion.cpp:8729-8753`.
//! * 67 - `CRagEffect::TexturedRise`'s fading ground decal, the footprint
//!   texture of `EF_FOOT`/`EF_FOOT2`/`EF_FOOT3`/`EF_FOOT4`, the inline
//!   `case 67` at `EffectPrimitiveMotion.cpp:9718-9738`.
//! * 161 - `CRagEffect::TexturedTwinSpin`'s twin ground rings
//!   (`EF_BEGINSPELL_N2`), `PrimTwinSpin`
//!   (`EffectPrimitiveMotion.cpp:5056-5100`).
//!
//! Every body is a direct transliteration; the primitives retire through the
//! shared `stateCnt > duration` tail because none of the four returns `false`.

use super::{EffectPrimitiveState, MasterState};

/// Advances the texture-animation cursor of the multi-texture decals
/// (`curMotion + 1`, wrapping at `totalTexture` when `repeatAnim` is set).
fn advance_texture(state: &mut EffectPrimitiveState) {
    if state.anim_speed <= 0 || state.state_cnt % state.anim_speed != 0 {
        return;
    }

    state.cur_motion = state.cur_motion.wrapping_add(1);

    if state.repeat_anim != 0 && state.total_texture > 0 {
        state.cur_motion %= state.total_texture;
    }
}

/// `case 26:` - the `Map_MagicZone` decal.
pub fn magic_zone_on_process(state: &mut EffectPrimitiveState, master: &MasterState) {
    state.position = master.position;

    let slot = &mut state.slots[0];

    if slot.height[4] == 14.0 {
        slot.rot_start -= 1;

        if slot.rot_start < 0 {
            slot.rot_start += 360;
        }
    } else {
        slot.rot_start += 1;

        if slot.rot_start >= 360 {
            slot.rot_start -= 360;
        }
    }

    advance_texture(state);
}

/// `case 28:` - the `TexturedDoubleRing` decal.
pub fn double_ring_on_process(state: &mut EffectPrimitiveState, master: &MasterState) {
    state.position = master.position;

    for slot in state.slots.iter_mut().take(2) {
        slot.rise_angle += 3;

        if slot.rise_angle >= 360 {
            slot.rise_angle -= 360;
        }
    }

    advance_texture(state);
}

/// `case 67:` - the `TexturedRise` ground decal (footprints).
///
/// Every second frame the first slot loses one alpha unit; the decal is fully
/// transparent after about 300 frames. The official has no size/position
/// animation, the quad only fades.
pub fn rise_on_process(state: &mut EffectPrimitiveState, master: &MasterState) {
    state.position = master.position;

    let slot = &mut state.slots[0];
    slot.process += 1;

    if slot.process > 0 {
        if slot.process % 2 > 0 {
            slot.alpha_b -= 1;
        }

        if slot.alpha_b < 0 {
            slot.alpha_b = 0;
        }
    }
}

/// `PrimTwinSpin` - `EffectPrimitiveMotion.cpp:5056-5100`.
///
/// The two live slots spin at `+3` degrees per frame and start draining eight
/// alpha units per frame during the last 25 frames of the effect.
pub fn twin_spin_on_process(state: &mut EffectPrimitiveState, master: &MasterState) {
    state.position = master.position;

    let fade_start = state.duration - 25;

    for slot in state.slots.iter_mut().take(2) {
        let process = slot.process + 1;
        slot.rise_angle += 3;
        slot.process = process;

        if slot.rise_angle >= 360 {
            slot.rise_angle -= 360;
        }

        if process > fade_start {
            slot.alpha_b -= 8;

            if slot.alpha_b < 0 {
                slot.alpha_b = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::effect::port::primitive::PrimitiveId;

    fn sized(count: PrimitiveId) -> EffectPrimitiveState {
        EffectPrimitiveState {
            count,
            duration: 340,
            ..Default::default()
        }
    }

    #[test]
    fn the_four_ids_are_the_official_ones() {
        assert_eq!(PrimitiveId::MagicZone.id(), 26);
        assert_eq!(PrimitiveId::DoubleRing.id(), 28);
        assert_eq!(PrimitiveId::TexturedRise.id(), 67);
        assert_eq!(PrimitiveId::TwinSpin.id(), 161);
    }

    #[test]
    fn rise_fades_alpha_every_second_frame() {
        let mut state = sized(PrimitiveId::TexturedRise);
        state.slots[0].alpha_b = 150;

        rise_on_process(&mut state, &MasterState::default());
        assert_eq!(state.slots[0].process, 1);
        assert_eq!(state.slots[0].alpha_b, 149, "odd process fades");

        rise_on_process(&mut state, &MasterState::default());
        assert_eq!(state.slots[0].alpha_b, 149, "even process keeps");
    }

    #[test]
    fn twin_spin_advances_and_drains_late() {
        let mut state = sized(PrimitiveId::TwinSpin);
        state.slots[0].life = 1;
        state.slots[0].process = 340 - 25;
        state.slots[0].alpha_b = 200;

        twin_spin_on_process(&mut state, &MasterState::default());
        assert_eq!(state.slots[0].rise_angle, 3);
        assert_eq!(state.slots[0].alpha_b, 192);
    }
}
