//! Functional ports for the effects that only had their shake wired up.
//!
//! These bodies use the already-ported primitive families for the visible
//! parts that map cleanly (`CVolcanoEffect` ground rings, `LineStreakLayered`
//! bars and `Magnum2` waves). The original particle systems for Acid
//! Demonstration, Meteor Storm and Lord of Vermilion are not particle-for-
//! particle copies yet; these are the decomp-scheduled shake frames plus the
//! closest ported geometry, so the skills no longer play without any visual.

use ragnarok_packets::EffectId;

use super::super::angles::Angles;
use super::super::primitive::PrimitiveId;
use super::super::runtime::{EffectRuntime, PortedEffect};
use super::bottom_music::BottomMusic;
use super::ganbantein::Ganbantein;
use super::peong::Peong;
use super::twilight::Twilight;

fn ring(runtime: &mut EffectRuntime, texture: &'static str) {
    super::volcano::shockwave(runtime, texture);
}

/// `EF_SCREEN_QUAKE` - `RagEffect.cpp:21737-21742`.
#[derive(Debug, Default)]
pub struct ScreenQuake;

impl PortedEffect for ScreenQuake {
    fn lifetime(&self) -> i32 {
        200
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame < 100 && runtime.frame % 5 == 0 {
            runtime.quake();
        }

        true
    }
}

/// `EF_ACIDDEMON` - `RagEffect.cpp:21396-21401`.
#[derive(Debug, Default)]
pub struct AcidDemon;

impl PortedEffect for AcidDemon {
    fn lifetime(&self) -> i32 {
        200
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 5 {
            runtime.quake();
        }

        if runtime.frame == 0 {
            runtime.copy_parent_position();
            runtime.play_sound("effect\\EF_FireWall.wav");

            let lifetime = runtime.lifetime;
            let index = runtime.launch(PrimitiveId::AcidDemon, [0.0, 0.0, 0.0]);
            let state = runtime.primitive_mut(index);

            state.render_flag = 1 | 4;
            state.duration = lifetime;
            state.total_texture = 1;
            state.texture = Some("effect\\ring_black.tga");
            state.size = 13.0;

            for slot_index in 0..4usize {
                let slot = &mut state.slots[slot_index];

                slot.life = 1;
                slot.process = 0;
                slot.full_display_angle = if slot_index == 3 { 360 } else { 315 };
                slot.max_height = [25.0, 22.0, 19.0, 30.0][slot_index];
                slot.rot_start = [0, 90, 180, 0][slot_index];
                slot.alpha_b = 0;
                slot.distance = [2.4, 2.7, 3.0, 2.2][slot_index];
                slot.rise_angle = [70, 57, 45, 90][slot_index];
                slot.vec_b_now[1] = 0.0;

                for height in 0..21usize {
                    slot.height[height] = 0.0;
                    slot.flag1[height] = 0;
                }
            }
        }

        true
    }
}

/// `EF_CHEMICAL2` - `RagEffect.cpp:10419-10433`.
#[derive(Debug, Default)]
pub struct Chemical2;

impl PortedEffect for Chemical2 {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 40 {
            // `this->SlashFan(0); this->SlashFan(1);`
            slash_fan(runtime, false);
            slash_fan(runtime, true);
        }

        if runtime.frame == 44 {
            runtime.quake();
            runtime.copy_parent_position();
            runtime.play_sound("effect\\연주붕격.wav");
        }

        true
    }
}

/// `CRagEffect::SlashFan` - `RagEffect.cpp:4144-4183`.
fn slash_fan(runtime: &mut EffectRuntime, reverse: bool) {
    runtime.copy_parent_position();
    let target = EffectRuntime::official_position(runtime.target_offset);
    let position = EffectRuntime::official_position(runtime.position);

    let lifetime = runtime.lifetime;
    let rise_angle = runtime.get_angle(target[0] - position[0], target[2] - position[2]);
    let index = runtime.launch(PrimitiveId::SlashFan, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(index);

    state.render_flag |= 0x200;
    state.duration = lifetime;
    state.texture = Some("effect\\slash01.tga");

    for slot_index in 0..4usize {
        let slot = &mut state.slots[slot_index];

        slot.life = 1;
        slot.process = 0;
        slot.distance = 100.0;
        slot.max_height = 1.0;
        slot.height[0] = if reverse {
            slot_index as f32 * 2.5 + 15.0
        } else {
            -15.0 - slot_index as f32 * 2.5
        };
        slot.rise_angle = rise_angle;

        if slot.rise_angle >= 360 {
            slot.rise_angle -= 360;
        }

        slot.alpha_b = 0;
    }
}

/// `EF_CHEMICAL2DASH` / `EF_CHEMICAL2DASH2` - `RagEffect.cpp:21489-21505`,
/// `:19847-19861`.
#[derive(Debug)]
pub struct ChemicalDash {
    dash2: bool,
}

impl ChemicalDash {
    pub const fn new(dash2: bool) -> Self {
        Self { dash2 }
    }
}

impl PortedEffect for ChemicalDash {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        for _ in 0..4 {
            super::line_streak::line_streak_layered(runtime, 10);
            super::line_streak::line_streak_layered(runtime, 11);
        }

        if runtime.frame == 44 {
            runtime.quake();
            runtime.copy_parent_position();

            if !self.dash2 {
                runtime.play_sound("effect\\연주붕격.wav");
            }
        }

        true
    }
}

/// `EF_DRAGONFEAR` - `RagEffect.cpp:21940-21948`.
#[derive(Debug, Default)]
pub struct DragonFear;

impl PortedEffect for DragonFear {
    fn lifetime(&self) -> i32 {
        28
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 1 {
            runtime.copy_parent_position();
            runtime.play_sound("effect\\dragonfear.wav");
            runtime.quake();
        }

        runtime.process_str()
    }
}

/// `EF_SUI_EXPLOSION` - `RagEffect.cpp:25178-25190`.
#[derive(Debug, Default)]
pub struct SuiExplosion;

impl PortedEffect for SuiExplosion {
    fn lifetime(&self) -> i32 {
        9999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 0 {
            // `this->Hit2(1);` - the impact shards are a real primitive layer
            // under the screen clip.
            super::hit::Hit2::new(1).on_process(runtime);
        }

        if matches!(runtime.frame, 3 | 7 | 9) {
            runtime.quake();
        }

        runtime.process_str()
    }
}

/// `EF_TETRA_GROUND` - `RagEffect.cpp:20190-20202`.
#[derive(Debug, Default)]
pub struct TetraGround;

/// `CRagEffect::TetraVortexPillar(4)` - `RagEffect.cpp:8335-8430`.
fn tetra_vortex_pillar(runtime: &mut EffectRuntime) {
    runtime.copy_parent_position();

    let frame = runtime.frame;

    if frame < 100 && frame % 20 == 0 {
        match frame {
            0 => {
                runtime.play_sound_at_height("effect\\wizard_meteo.wav", 0.0);
                runtime.play_sound("effect\\hunter_blastmine.wav");
            }
            10 | 20 | 50 | 80 => runtime.play_sound_at_height("effect\\wl_tetravortex.wav", 0.0),
            _ => {}
        }
    }

    if frame > 80 || frame % 25 != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let position = EffectRuntime::official_position(runtime.position);
    let target = EffectRuntime::official_position(runtime.target_offset);
    let rot_start = runtime.rng.clamped_random(360) as i16;

    let index = runtime.launch(PrimitiveId::FrameFade, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(index);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.total_texture = 8;
    state.texture = Some("effect\\tv-1.bmp");
    state.texture_frames = vec![
        "effect\\tv-1.bmp",
        "effect\\tv-2.bmp",
        "effect\\tv-3.bmp",
        "effect\\tv-4.bmp",
        "effect\\tv-5.bmp",
        "effect\\tv-6.bmp",
        "effect\\tv-7.bmp",
        "effect\\tv-8.bmp",
    ];
    state.size = 0.0;

    for slot in &mut state.slots {
        slot.life = 0;
    }

    let slot = &mut state.slots[0];
    slot.life = 1;
    slot.process = 0;
    slot.distance = 30.0;
    slot.vec_b_pre[1] = position[1] - 10.0;
    slot.flag1[2] = 19;
    slot.full_display_angle = 120;
    slot.height[8] = 0.0;
    slot.height[10] = 1.0;
    slot.alpha_b = 200;
    slot.vec_b_now[0] = target[0];
    slot.vec_b_now[2] = target[2];
    slot.vec_b_now[1] = target[1] - 35.0;
    slot.rot_start = rot_start;
    slot.flag1[0] = 0;
}

impl PortedEffect for TetraGround {
    fn lifetime(&self) -> i32 {
        600
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if matches!(runtime.frame, 0 | 40 | 80) {
            runtime.quake();
        }

        tetra_vortex_pillar(runtime);

        if runtime.frame == 0 {
            // `for (int index = 0; index < 7; ++index)
            //  this->TexturedSpread("effect\ring_red.tga", 10);`
            for _ in 0..7 {
                super::spread_flat::spawn_one(runtime, "effect\\ring_red.tga", 10);
            }
        }

        true
    }
}

/// `EF_GRAVITATION` - `RagEffect.cpp:14550-14560`.
#[derive(Debug, Default)]
pub struct Gravitation;

impl PortedEffect for Gravitation {
    fn lifetime(&self) -> i32 {
        2000
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame != 0 {
            return true;
        }

        runtime.quake();

        let angles = super::super::angles::Angles::shared();
        let origin = EffectRuntime::official_position(runtime.position);

        for z in (-10..15).step_by(5) {
            for x in (-10..15).step_by(5) {
                for i in 0..4usize {
                    let index = runtime.launch(PrimitiveId::QuadHorn2, [0.0, 0.0, 0.0]);

                    let angle = runtime.rng.clamped_random(360);
                    runtime.rng.discard();
                    let _ = angles.sine(angle);
                    let _ = angles.cosine(angle);

                    let size = (runtime.rng.clamped_random(50) + 300) as f32 / 100.0;
                    let longitude = runtime.rng.clamped_random(360) as f32;
                    let latitude = (runtime.rng.clamped_random(40) + 60) as f32;

                    let state = runtime.primitive_mut(index);

                    state.pattern = 1;
                    state.delta_pos2 = [x as f32, 10.0, z as f32];
                    state.duration = 250;
                    state.size = size;
                    state.height_size = 18.0;
                    state.longitude = longitude;
                    state.latitude = latitude;
                    state.transform.make_x_rotation(angles.radian(latitude as i32));
                    state.transform.append_y_rotation(angles.radian(longitude as i32));
                    state.rot_transform = state.transform;
                    state.speed = 1.0;
                    state.accel = 0.01;
                    state.alpha = 20.0;
                    state.ch_cnt = 15;
                    state.change_point = 12;
                    state.change_speed = -1.2;
                    state.change_accel = 0.0;
                    state.fade_out_cnt = state.duration - 10;
                    state.texture = Some(if i < 2 { "effect\\stone.bmp" } else { "effect\\ice.tga" });
                    state.position = origin;
                }
            }
        }

        true
    }
}

/// `EF_FIREPILLARBOMB` - `RagEffect.cpp:24977-25010`.
#[derive(Debug, Default)]
pub struct FirePillarBomb;

impl PortedEffect for FirePillarBomb {
    fn lifetime(&self) -> i32 {
        9999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 0 {
            runtime.play_sound("effect\\wizard_fire_pillar_b.wav");
        }

        runtime.process_str()
    }
}

/// `EF_METEORSTORM` - `RagEffect.cpp:24950-24960`.
#[derive(Debug, Default)]
pub struct MeteorStorm;

impl PortedEffect for MeteorStorm {
    fn lifetime(&self) -> i32 {
        9999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 0 {
            runtime.play_sound("effect\\wizard_meteor.wav");
        }

        if runtime.frame == 40 {
            runtime.quake();
        }

        runtime.process_str()
    }
}

/// `EF_LORD` - `RagEffect.cpp:24905-24948`.
#[derive(Debug, Default)]
pub struct Lord;

const LORD_SOUND_FRAMES: &[i32] = &[0, 10, 20, 50, 80, 100, 130, 140, 180, 200];

impl PortedEffect for Lord {
    fn lifetime(&self) -> i32 {
        9999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if LORD_SOUND_FRAMES.contains(&runtime.frame) {
            // The official body plays a positional wave; the port records the
            // ordinary sound request (the runtime's positional sink is for the
            // explicit PlayEffectWaveAt call sites).
            runtime.play_sound("effect\\wizard_meteo.wav");
        }

        if runtime.frame >= 50 && runtime.frame < 300 && runtime.frame % 50 == 0 {
            runtime.quake();
        }

        runtime.process_str()
    }
}

// `EffectId` -> one of the bodies above.

/// `EF_BOTTOM_GOSPEL` (370) - `RagEffect.cpp:10384-10386`, lifetime 19999
/// (`EffectTypes.cpp:379`).
///
/// A `Bottom_Music("effect\cross_old.bmp", 9)` ground field: the ported
/// `BottomMusic` body already implements that helper, so this body only owns
/// the official texture/kind/lifetime triple.
#[derive(Debug)]
pub struct BottomGospel {
    music: BottomMusic,
}

impl BottomGospel {
    pub fn new() -> Self {
        Self {
            music: BottomMusic::new("effect\\cross_old.bmp", 9, 19999),
        }
    }
}

impl Default for BottomGospel {
    fn default() -> Self {
        Self::new()
    }
}

impl PortedEffect for BottomGospel {
    fn lifetime(&self) -> i32 {
        19999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        self.music.on_process(runtime)
    }
}

/// `EF_CLOAKING` (120) - `CRagEffect::AssassinCloaking`
/// (`RagEffect.cpp:9723-9732`), lifetime 250 (`EffectTypes.cpp:129`).
///
/// Frame 0 plays `assasin_cloaking.wav`; every frame the parent body gets the
/// official `SetColor(50, -1, -1, -1)` alpha write. The official
/// `shadowVisible = 0` is not recorded by the port's caster-state bridge.
#[derive(Debug, Default)]
pub struct AssassinCloaking;

impl PortedEffect for AssassinCloaking {
    fn lifetime(&self) -> i32 {
        250
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 0 {
            runtime.play_sound("effect\\assasin_cloaking.wav");
        }

        runtime.set_parent_color(50, -1, -1, -1);

        true
    }
}

/// `CRagEffect::TexturedFlare` - `RagEffect.cpp:4803-4835`.
///
/// One `PP_3DCASTING_LOWPOLY` (36) primitive with a single live slot
/// (`fullDisplayAngle` 360, `maxHeight` 15, `distance` 2.6, `riseAngle` 80) and
/// the two-frame-0 RNG draws (`rotStart`, `alphaB`).
fn textured_flare(runtime: &mut EffectRuntime, texture: &'static str, size: f32) {
    runtime.copy_parent_position();

    if runtime.frame != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let rot_start = runtime.rng.clamped_random(360) as i16;
    let alpha_b = runtime.rng.clamped_random(100) as i16;

    let launch = runtime.launch(PrimitiveId::CastingLowPoly, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(texture);
    state.size = size;

    for slot in state.slots.iter_mut() {
        slot.life = 0;
    }

    let slot = &mut state.slots[0];
    slot.life = 1;
    slot.process = 0;
    slot.full_display_angle = 360;
    slot.max_height = 15.0;
    slot.rot_start = rot_start;
    slot.alpha_b = alpha_b;
    slot.distance = 2.6;
    slot.rise_angle = 80;

    for index in 0..21usize {
        slot.height[index] = 0.0;
        slot.flag1[index] = 0;
    }
}

/// `EF_BOTTOM_VO` (239) - `RagEffect.cpp:23976-23978`, lifetime 29999
/// (`EffectTypes.cpp:248`). `TexturedFlare("effect\ring_red.tga")`.
#[derive(Debug, Default)]
pub struct BottomVo;

impl PortedEffect for BottomVo {
    fn lifetime(&self) -> i32 {
        29999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_flare(runtime, "effect\\ring_red.tga", 0.0);
        true
    }
}

/// `EF_BOTTOM_DE` (240) - `RagEffect.cpp:23979-23981`, lifetime 29999
/// (`EffectTypes.cpp:249`). `TexturedFlare("effect\ring_blue.tga")`.
#[derive(Debug, Default)]
pub struct BottomDe;

impl PortedEffect for BottomDe {
    fn lifetime(&self) -> i32 {
        29999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_flare(runtime, "effect\\ring_blue.tga", 0.0);
        true
    }
}

/// `EF_BOTTOM_VI` (241) - `RagEffect.cpp:23982-23984`, lifetime 29999
/// (`EffectTypes.cpp:250`). `TexturedFlare("effect\magic_green.tga")`.
#[derive(Debug, Default)]
pub struct BottomVi;

impl PortedEffect for BottomVi {
    fn lifetime(&self) -> i32 {
        29999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_flare(runtime, "effect\\magic_green.tga", 0.0);
        true
    }
}

/// `CRagEffect::WhiteSparks(char kind)` - `RagEffect.cpp:10837-10880`.
///
/// Frames 0..=3 launch one prim-70 spark trail (`white02.bmp`) with four live
/// slots; `kind` is stored as the slot `alphaT` and selects the renderer
/// colour table (0 = amber, 2 = white-hot).
fn white_sparks(runtime: &mut EffectRuntime, kind: i16) {
    runtime.copy_parent_position();

    if !(0..=3).contains(&runtime.frame) {
        return;
    }

    let lifetime = runtime.lifetime;
    let position = runtime.position;

    let mut draws = [(0i16, 0i16, 0i16, 0.0f32); 4];
    for draw in draws.iter_mut() {
        let process = -runtime.rng.clamped_random(26) as i16;
        let alpha_b = (runtime.rng.clamped_random(51) + 125) as i16;
        let rise_angle = runtime.rng.clamped_random(360) as i16;
        let distance = runtime.rng.clamped_random(8) as f32 + 6.0;
        *draw = (process, alpha_b, rise_angle, distance);
    }

    let launch = runtime.launch(PrimitiveId::HitLine, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 0;
    state.render_flag |= 1;
    state.render_flag |= 1 | 4;
    state.duration = lifetime;
    state.total_texture = 1;
    state.texture = Some("effect\\white02.bmp");
    state.size = 0.0;

    for (index, slot) in state.slots.iter_mut().enumerate() {
        slot.life = 0;
        let (process, alpha_b, rise_angle, distance) = draws[index];
        slot.life = 1;
        slot.process = i32::from(process);
        slot.max_height = 0.1;
        slot.alpha_b = alpha_b;
        slot.rise_angle = rise_angle;
        slot.distance = distance;
        slot.flag1[0] = 0;
        slot.height[0] = 0.0;
        slot.vec_b_now = position;

        for height in 1..21usize {
            slot.height[height] = 0.0;
            slot.flag1[height] = 0;
        }

        slot.alpha_t = kind;
    }
}

/// `EF_HITLINE` (330) - `RagEffect.cpp:10218-10220`, lifetime 200
/// (`EffectTypes.cpp:339`). `WhiteSparks(0)`.
#[derive(Debug, Default)]
pub struct Hitline;

impl PortedEffect for Hitline {
    fn lifetime(&self) -> i32 {
        200
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        white_sparks(runtime, 0);
        true
    }
}

/// `EF_HITLINE2` (376) - `RagEffect.cpp:23749-23757`, lifetime 200
/// (`EffectTypes.cpp:385`).
///
/// `WhiteSparks(2)`, then frames 10..=20 add the official `render.flags & 8`
/// pulse and the `SetColor(-1, 255, 120, 50)` body tint.
#[derive(Debug, Default)]
pub struct Hitline2;

impl PortedEffect for Hitline2 {
    fn lifetime(&self) -> i32 {
        200
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        white_sparks(runtime, 2);

        if (10..=20).contains(&runtime.frame) {
            runtime.add_parent_flags(8);
            runtime.set_parent_color(-1, 255, 120, 50);
        }

        true
    }
}

/// `EF_FLASHER` (99) - `CRagEffect::Flasher` (`RagEffect.cpp:12545-12610`),
/// lifetime 250 (`EffectTypes.cpp:108`).
///
/// Frame 0 plays `hunter_flasher.wav`, launches the `thunder_center.bmp`
/// additive burst (`PP_3DTEXTURE`, pattern `65`, alpha-cycled through
/// `chPoint` 40/100) and 20 `alpha_center.tga` `PP_2DFLASH` sparks.
#[derive(Debug, Default)]
pub struct Flasher;

impl PortedEffect for Flasher {
    fn lifetime(&self) -> i32 {
        250
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();

        if runtime.frame != 0 {
            return true;
        }

        runtime.play_sound("effect\\hunter_flasher.wav");

        {
            let launch = runtime.launch(PrimitiveId::Texture3d, [0.0, 0.0, 0.0]);
            let state = runtime.primitive_mut(launch);

            state.duration = 70;
            state.pattern = 65;
            state.render_flag |= 0x200;
            state.delta_pos2 = [0.0, -10.0, 0.0];
            state.width_size = 20.0;
            state.height_size = 20.0;
            state.alpha = 0.0;
            state.max_alpha = 200.0;
            state.alpha_speed = 200.0 / 6.0;
            state.alpha_cycle = 1;
            state.ch_point.push(40.0);
            state.ch_val1.push(120.0);
            state.ch_val2.push(200.0);
            state.ch_point.push(100.0);
            state.ch_val1.push(0.0);
            state.ch_val2.push(80.0);
            state.fade_out_cnt = 60;
            state.texture = Some("effect\\thunder_center.bmp");
        }

        for _ in 0..20 {
            let longitude = runtime.rng.clamped_random(360) as f32;
            let long_speed = (runtime.rng.clamped_random(60) + 10) as f32 / 10.0;
            let arc_angle = (runtime.rng.clamped_random(25) + 5) as f32 / 10.0;
            let height_size = (runtime.rng.clamped_random(40) + 20) as f32;
            let height_speed = (runtime.rng.clamped_random(30) + 50) as f32 / 10.0;

            let launch = runtime.launch(PrimitiveId::Flash2d, [0.0, 0.0, 0.0]);
            let state = runtime.primitive_mut(launch);

            state.duration = 70;
            state.delta_pos2 = [0.0, -40.0, 0.0];
            state.longitude = longitude;
            state.long_speed = long_speed;
            state.long_accel = -(long_speed / 70.0) / 1.5;
            state.arc_angle = arc_angle;
            state.height_size = height_size;
            state.height_speed = height_speed;
            state.alpha = 0.0;
            state.max_alpha = 200.0;
            state.alpha_speed = 200.0 / 10.0;
            state.fade_out_cnt = 70 - 70 / 3;
            state.texture = Some("effect\\alpha_center.tga");
        }

        true
    }
}

/// `CRagEffect::TexturedCrossFade` - `RagEffect.cpp:5282-5313`.
fn textured_cross_fade(runtime: &mut EffectRuntime, texture: &'static str) {
    runtime.copy_parent_position();

    if runtime.frame != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let mut rot_starts = [0i16; 4];
    for rot_start in rot_starts.iter_mut() {
        *rot_start = runtime.rng.clamped_random(360) as i16;
    }

    let launch = runtime.launch(PrimitiveId::TextureCross, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(texture);
    state.size = 4.0;

    for (index, slot) in state.slots.iter_mut().enumerate() {
        slot.life = 1;
        slot.process = 0;
        slot.full_display_angle = 315;
        slot.max_height = 15.0;
        slot.rot_start = rot_starts[index];
        slot.alpha_b = 0;
        slot.distance = 20.0 - index as f32 * 0.5;
        slot.rise_angle = 50;
        slot.vec_b_now[1] = 0.0;

        for height in 0..21usize {
            slot.height[height] = 0.0;
            slot.flag1[height] = 0;
        }
    }
}

/// `EF_GI_EXPLOSION` (514) - `RagEffect.cpp:21509-21511`, lifetime 300
/// (`EffectTypes.cpp:523`). `TexturedCrossFade("effect\ring_blue.tga")`.
#[derive(Debug, Default)]
pub struct GiExplosion;

impl PortedEffect for GiExplosion {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_cross_fade(runtime, "effect\\ring_blue.tga");
        true
    }
}

/// `EF_BOTTOM_SUITON` (620) - `RagEffect.cpp:21174-21176`, lifetime 29999
/// (`EffectTypes.cpp:629`). `TexturedFlare("effect\ring_blue.tga", 14, 0, 0)`.
#[derive(Debug, Default)]
pub struct BottomSuiton;

impl PortedEffect for BottomSuiton {
    fn lifetime(&self) -> i32 {
        29999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_flare(runtime, "effect\\ring_blue.tga", 14.0);
        true
    }
}

/// `CRagEffect::TexturedSpin` - `RagEffect.cpp:2983-3007`.
fn textured_spin(runtime: &mut EffectRuntime, texture: &'static str) {
    runtime.copy_parent_position();

    if runtime.frame != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let rise_angle = runtime.rng.clamped_random(360) as i16;
    let rot_start = runtime.rng.clamped_random(360) as i16;
    let shade = runtime.rng.clamped_random(31) as i8;

    let launch = runtime.launch(PrimitiveId::Hermode, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(texture);
    state.size = 5.0;

    for slot in state.slots.iter_mut() {
        slot.life = 0;
    }

    let slot = &mut state.slots[0];
    slot.life = 1;
    slot.distance = 1.6;
    slot.rise_angle = rise_angle;
    slot.rot_start = rot_start;
    slot.alpha_b = 0;
    slot.height[0] = -12.0;
    slot.flag1[0] = shade;
}

/// `EF_BOTTOM_HERMODE` (517) - `RagEffect.cpp:21486-21488`, lifetime 29999
/// (`EffectTypes.cpp:526`). `TexturedSpin("effect\white02.bmp")`.
#[derive(Debug, Default)]
pub struct BottomHermode;

impl PortedEffect for BottomHermode {
    fn lifetime(&self) -> i32 {
        29999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        textured_spin(runtime, "effect\\white02.bmp");
        true
    }
}

/// `CRagEffect::TexturedRisingRing` - `RagEffect.cpp:15713-15910`.
///
/// Two `PP_3DCASTING_5` (107) bursts at frames 1 and 2, each with four live
/// slots (`fullDisplayAngle` 360, `maxHeight = distance`, `size` 12).
fn rising_ring_launch(
    runtime: &mut EffectRuntime,
    texture: &'static str,
    rot_starts: [i16; 4],
    distances: [f32; 4],
    rise_angles: [i16; 4],
) {
    let lifetime = runtime.lifetime;

    let launch = runtime.launch(PrimitiveId::Casting5, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some(texture);
    state.size = 12.0;

    for (index, slot) in state.slots.iter_mut().enumerate() {
        slot.life = 1;
        slot.process = 0;
        slot.full_display_angle = 360;
        slot.rot_start = rot_starts[index];
        slot.alpha_b = 0;
        slot.distance = distances[index];
        slot.max_height = distances[index];
        slot.rise_angle = rise_angles[index];
        slot.vec_b_now[1] = 0.0;

        for height in 0..21usize {
            slot.height[height] = 0.0;
            slot.flag1[height] = 0;
        }
    }
}

/// `EF_BLACKDEVIL` (487) - `RagEffect.cpp:24403-24405`, lifetime 200
/// (`EffectTypes.cpp:496`). `TexturedRisingRing("effect\ring_black.tga")`.
#[derive(Debug, Default)]
pub struct BlackDevil;

impl PortedEffect for BlackDevil {
    fn lifetime(&self) -> i32 {
        200
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();

        match runtime.frame {
            1 => rising_ring_launch(runtime, "effect\\ring_black.tga", [270, 0, 90, 180], [2.5, 5.0, 7.5, 10.0], [
                53, 60, 55, 50,
            ]),
            2 => rising_ring_launch(runtime, "effect\\ring_black.tga", [271, 1, 91, 181], [2.7, 5.2, 7.7, 10.2], [
                52, 59, 54, 49,
            ]),
            _ => {}
        }

        true
    }
}

/// `EF_SIGHT2` (601) - `RagEffect.cpp:21259-21281`, lifetime 999999
/// (`EffectTypes.cpp:610`).
///
/// Every even frame launches a `PP_3DPARTICLE` with the `이팩트\Sight`
/// sprite/action, orbiting the caster at 15 units (angle -5°/frame) while it
/// rises (`deltaPosAccel.y` 0.1), shrinks (`sizeSpeed` -0.1) and fades
/// (`alphaSpeed` -3) over 20 frames.
#[derive(Debug, Default)]
pub struct Sight2;

impl PortedEffect for Sight2 {
    fn lifetime(&self) -> i32 {
        999_999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();

        if runtime.frame % 2 == 0 {
            let angles = Angles::shared();
            let angle = (runtime.frame as f32 * -5.0) as i32;
            let sine = angles.sine(angle);
            let cosine = angles.cosine(angle);

            let launch = runtime.launch(PrimitiveId::Particle3d, [0.0, 0.0, 0.0]);
            let state = runtime.primitive_mut(launch);

            state.duration = 20;
            state.delta_pos2 = [sine * 15.0, -20.0, cosine * -15.0];
            state.delta_pos_accel = [0.0, 0.1, 0.0];
            state.anim_speed = 3;
            state.size = 2.5;
            state.size_speed = -0.1;
            state.alpha = 50.0;
            state.alpha_speed = -3.0;
            state.sprite = Some("이팩트\\Sight.spr");
            state.action = Some("이팩트\\Sight.act");
            state.init_segment();
        }

        true
    }
}

/// `CRagEffect::ElectricRingLate(char kind, short angle)` -
/// `RagEffect.cpp:10791-10845`.
///
/// Frames 20..=23 launch a `PP_ELECTRIC` (101) prim with four live slots
/// (`elec1.tga`, `maxHeight` 0.1, `vecTNow.y` 20 segments), each slot rotated
/// by `index * 45 + angle` and jittered by `vecTNow.x = rand(11) * 0.01`.
fn electric_ring_late(runtime: &mut EffectRuntime, kind: i16, angle: i16) {
    runtime.copy_parent_position();

    if !(20..=23).contains(&runtime.frame) {
        return;
    }

    let lifetime = runtime.lifetime;
    let position = runtime.position;

    let mut draws = [0.0f32; 4];
    for draw in draws.iter_mut() {
        *draw = runtime.rng.clamped_random(11) as f32 * 0.01;
    }

    let launch = runtime.launch(PrimitiveId::Electric, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some("effect\\elec1.tga");
    state.size = 0.0;

    for (index, slot) in state.slots.iter_mut().enumerate() {
        slot.life = 1;
        slot.process = 0;
        slot.max_height = 0.1;
        slot.alpha_b = 0;
        slot.rise_angle = (index as i16) * 45 + angle;
        slot.distance = 0.0;
        slot.height[0] = 0.0;
        slot.vec_t_now[0] = draws[index];
        slot.vec_b_now = position;
        slot.vec_t_now[1] = 20.0;

        for height in 1..21usize {
            slot.height[height] = 0.0;
            slot.flag1[height] = 0;
        }

        slot.flag1[0] = 0;
        slot.alpha_t = kind;
        slot.full_display_angle = 0;
    }
}

/// `EF_ELECTRIC` (432) - `RagEffect.cpp:23737-23744`, lifetime 300
/// (`EffectTypes.cpp:441`).
///
/// Frame 25 plays `T_전기.wav`; every frame runs `ElectricRingLate(0, 0)` and
/// `ElectricRingLate(0, 180)` (both only act on frames 20..=23).
#[derive(Debug, Default)]
pub struct Electric;

impl PortedEffect for Electric {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 25 {
            runtime.play_sound("effect\\T_전기.wav");
        }

        electric_ring_late(runtime, 0, 0);
        electric_ring_late(runtime, 0, 180);

        true
    }
}

/// `CRagEffect::ElectricArc(char kind, short)` - `RagEffect.cpp:5782-5830`.
///
/// Frame 0 launches a `PP_ELECTRIC2` (102) tube (`elec1.tga`) with four live
/// slots, each starting at `index * 180 - 360` degrees and jittered by
/// `vecTNow.x = rand(6) * 0.01 + 0.2`.
fn electric_arc(runtime: &mut EffectRuntime, kind: i16) {
    runtime.copy_parent_position();

    if runtime.frame != 0 {
        return;
    }

    let lifetime = runtime.lifetime;
    let position = runtime.position;
    let target = runtime.target_offset;

    let rise_angle = super::super::primitive::get_angle(target[0] - position[0], target[2] - position[2]);

    let mut draws = [0.0f32; 4];
    for draw in draws.iter_mut() {
        *draw = runtime.rng.clamped_random(6) as f32 * 0.01 + 0.2;
    }

    let launch = runtime.launch(PrimitiveId::Electric2, [0.0, 0.0, 0.0]);
    let state = runtime.primitive_mut(launch);

    state.render_flag = 1 | 4;
    state.duration = lifetime;
    state.texture = Some("effect\\elec1.tga");
    state.size = 0.0;

    for (index, slot) in state.slots.iter_mut().enumerate() {
        slot.life = 1;
        slot.process = 0;
        slot.max_height = 0.1;
        slot.alpha_b = 0;
        slot.rise_angle = rise_angle;
        slot.distance = 0.0;
        slot.height[0] = if index < 2 {
            (index as f32) * 180.0
        } else {
            (index as f32) * 180.0 - 360.0
        };
        slot.vec_t_now[0] = draws[index];
        slot.vec_b_now = position;
        slot.vec_t_now[1] = 20.0;
        slot.alpha_t = kind;

        for height in 1..21usize {
            slot.height[height] = 0.0;
        }
    }
}

/// `EF_ELECTRIC2` (433) - `RagEffect.cpp:23745-23748`, lifetime 300
/// (`EffectTypes.cpp:442`). Two `ElectricArc(0, 0)` calls on frame 0.
#[derive(Debug, Default)]
pub struct Electric2;

impl PortedEffect for Electric2 {
    fn lifetime(&self) -> i32 {
        300
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        electric_arc(runtime, 0);
        electric_arc(runtime, 0);
        true
    }
}

/// `EF_SPINEDBODY` (414) - `RagEffect.cpp:24571-24576`, lifetime 50
/// (`EffectTypes.cpp:423`).
///
/// Frames 0..=17 request the body swing flag `0x40` and set
/// `effectPhase = frame * 2` (the `0x40` quad rotation itself is a body
/// transform; the port records the flag/phase pair for it).
#[derive(Debug, Default)]
pub struct SpinedBody;

impl PortedEffect for SpinedBody {
    fn lifetime(&self) -> i32 {
        50
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame < 18 {
            runtime.add_parent_flags(0x40);
            runtime.set_parent_effect_phase((runtime.frame * 2) as i16);
        }

        true
    }
}

/// `EF_JUMPBODY` (445) - `RagEffect.cpp:24541-24550`, lifetime 500
/// (`EffectTypes.cpp:454`).
///
/// Frame 30 plays `T_회피2.wav`; after frame 35 the body requests flag
/// `0x10000` (jump lift) with `effectPhase = frame - 35`.
#[derive(Debug, Default)]
pub struct JumpBody;

impl PortedEffect for JumpBody {
    fn lifetime(&self) -> i32 {
        500
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        if runtime.frame == 30 {
            runtime.copy_parent_position();
            runtime.play_sound("effect\\T_회피2.wav");
        }

        if runtime.frame > 35 {
            runtime.add_parent_flags(0x10000);
            runtime.set_parent_effect_phase((runtime.frame - 35) as i16);
        }

        true
    }
}

/// `EF_STOPRUN` (443) - `RagEffect.cpp:23174-23177`, lifetime 30
/// (`EffectTypes.cpp:452`); the case is an empty `break`, so the body only
/// lives for its 30 frames.
#[derive(Debug, Default)]
pub struct StopRun;

impl PortedEffect for StopRun {
    fn lifetime(&self) -> i32 {
        30
    }

    fn on_process(&mut self, _runtime: &mut EffectRuntime) -> bool {
        true
    }
}

/// `EF_BUNSINJYUTSU` (617) - `RagEffect.cpp:21186-21188`, lifetime 9999
/// (`EffectTypes.cpp:626`). `SpawnPaleBlur` (`RagEffect.cpp:13779-13793`) sets
/// the caster colour to `(155, 155, 255)` and spawns a `CBlurPC` afterimage
/// every 20 frames.
///
/// The colour write is ported; the afterimage copies need a body-snapshot
/// renderer (they clone the actor's sprite parts into world objects) and are
/// not drawn yet.
#[derive(Debug, Default)]
pub struct Bunsinjyutsu;

impl PortedEffect for Bunsinjyutsu {
    fn lifetime(&self) -> i32 {
        9999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();
        runtime.set_parent_color(-1, 155, 155, 255);

        // `stateCnt % 20 != 0 ? return` - one `CBlurPC` copy every 20 frames.
        if runtime.frame % 20 == 0 {
            runtime.request_body_ghost(crate::graphics::Color::rgba_u8(155, 155, 255, 255), 0.55);
        }

        true
    }
}


/// `EF_MAKEBLUR` (166) - `RagEffect.cpp:24152-24154` -> `SpawnBlurAfterimage`
/// (`:9850-9904`), lifetime 9999 (`EffectTypes.cpp:175`).
///
/// The official status cases launch the one body and then send
/// `AM_SETCOUNT, SETCOUNT_EFFECT_COLOR, <effect id>`
/// (`GameObject.cpp:2582-2606`, `:2851-2875`; `GameModePackets.cpp:2964-2981`),
/// which `RagEffect.cpp:14879-14917` turns into the RGB used for both the
/// parent `SetColor` tint and the `CBlurPC` afterimages:
///
/// * Two Hand / One Hand / Spear Quicken - `(200, 200, 0)`,
/// * Overthrust / Overthrust Max - `(250, 150, 150)`,
/// * Energy Coat - `(180, 180, 250)`.
///
/// `SpawnBlurAfterimage` spawns a `CBlurPC` copy every fifth frame; the port
/// uses the existing body-ghost snapshot (the same path as
/// `EF_BUNSINJYUTSU`'s `SpawnPaleBlur`).
#[derive(Debug, Default)]
pub struct MakeBlur;

impl MakeBlur {
    pub fn new() -> Self {
        Self
    }
}

impl PortedEffect for MakeBlur {
    fn lifetime(&self) -> i32 {
        9999
    }

    fn on_process(&mut self, runtime: &mut EffectRuntime) -> bool {
        runtime.copy_parent_position();

        let (red, green, blue): (u8, u8, u8) = match runtime.source_status {
            // Two Hand Quicken (2), One Hand Quicken (161), Spear Quicken (68).
            Some(2 | 68 | 161) => (200, 200, 0),
            // Overthrust (25), Overthrust Max (188).
            Some(25 | 188) => (250, 150, 150),
            // Energy Coat (31).
            Some(31) => (180, 180, 250),
            // `SETCOUNT_EFFECT_COLOR_RESET` or an unknown launch.
            _ => (200, 200, 0),
        };

        runtime.set_parent_color(-1, i16::from(red), i16::from(green), i16::from(blue));

        // `stateCnt % 5 == 0` in `SpawnBlurAfterimage`.
        if runtime.frame % 5 == 0 {
            runtime.request_body_ghost(crate::graphics::Color::rgba_u8(red, green, blue, 255), 0.6);
        }

        true
    }
}

pub fn spawn(effect: EffectId) -> Option<Box<dyn PortedEffect>> {
    Some(match effect {
        EffectId::ScreenQuake => Box::new(ScreenQuake),
        EffectId::Aciddemon => Box::new(AcidDemon),
        EffectId::Chemical2 => Box::new(Chemical2),
        EffectId::Chemical2dash => Box::new(ChemicalDash::new(false)),
        EffectId::Chemical2dash2 => Box::new(ChemicalDash::new(true)),
        EffectId::Dragonfear => Box::new(DragonFear),
        EffectId::SuiExplosion => Box::new(SuiExplosion),
        EffectId::TetraGround => Box::new(TetraGround),
        EffectId::Gravitation => Box::new(Gravitation),
        EffectId::Firepillarbomb => Box::new(FirePillarBomb),
        EffectId::Meteorstorm => Box::new(MeteorStorm),
        EffectId::Lord => Box::new(Lord),
        EffectId::BottomGospel => Box::new(BottomGospel::new()),
        EffectId::Cloaking => Box::new(AssassinCloaking),
        EffectId::BottomVo => Box::new(BottomVo),
        EffectId::BottomDe => Box::new(BottomDe),
        EffectId::BottomVi => Box::new(BottomVi),
        EffectId::Hitline => Box::new(Hitline),
        EffectId::Hitline2 => Box::new(Hitline2),
        EffectId::Flasher => Box::new(Flasher),
        EffectId::GiExplosion => Box::new(GiExplosion),
        EffectId::BottomSuiton => Box::new(BottomSuiton),
        EffectId::BottomHermode => Box::new(BottomHermode),
        EffectId::Blackdevil => Box::new(BlackDevil),
        EffectId::Sight2 => Box::new(Sight2),
        EffectId::Electric => Box::new(Electric),
        EffectId::Electric2 => Box::new(Electric2),
        EffectId::Peong => Box::new(Peong),
        EffectId::Spinedbody => Box::new(SpinedBody),
        EffectId::Jumpbody => Box::new(JumpBody),
        EffectId::Stoprun => Box::new(StopRun),
        EffectId::Ganbantein => Box::new(Ganbantein),
        EffectId::Twilight1 => Box::new(Twilight::new(0)),
        EffectId::Twilight2 => Box::new(Twilight::new(1)),
        EffectId::Twilight3 => Box::new(Twilight::new(2)),
        EffectId::Bunsinjyutsu => Box::new(Bunsinjyutsu),
        EffectId::Makeblur => Box::new(MakeBlur::new()),
        _ => return None,
    })
}

pub fn ids() -> &'static [EffectId] {
    &[
        EffectId::ScreenQuake,
        EffectId::Aciddemon,
        EffectId::Chemical2,
        EffectId::Chemical2dash,
        EffectId::Chemical2dash2,
        EffectId::Dragonfear,
        EffectId::SuiExplosion,
        EffectId::TetraGround,
        EffectId::Gravitation,
        EffectId::Firepillarbomb,
        EffectId::Meteorstorm,
        EffectId::Lord,
        EffectId::BottomGospel,
        EffectId::Cloaking,
        EffectId::BottomVo,
        EffectId::BottomDe,
        EffectId::BottomVi,
        EffectId::Hitline2,
        EffectId::Flasher,
        EffectId::GiExplosion,
        EffectId::BottomSuiton,
        EffectId::BottomHermode,
        EffectId::Blackdevil,
        EffectId::Sight2,
        EffectId::Electric,
        EffectId::Electric2,
        EffectId::Peong,
        EffectId::Spinedbody,
        EffectId::Jumpbody,
        EffectId::Stoprun,
        EffectId::Ganbantein,
        EffectId::Twilight1,
        EffectId::Twilight2,
        EffectId::Twilight3,
        EffectId::Bunsinjyutsu,
    ]
}

#[cfg(test)]
mod makeblur_tests {
    use super::MakeBlur;
    use crate::world::effect::port::runtime::{EffectRuntime, step};

    #[test]
    fn the_body_uses_the_official_status_colours() {
        // `RagEffect.cpp:14879-14917`: Two Hand / One Hand / Spear Quicken are
        // yellow, Overthrust (Max) red, Energy Coat blue.
        for (status, expected) in [
            (2u16, [200, 200, 0]),
            (161, [200, 200, 0]),
            (68, [200, 200, 0]),
            (25, [250, 150, 150]),
            (188, [250, 150, 150]),
            (31, [180, 180, 250]),
        ] {
            let mut effect = MakeBlur::new();
            let mut runtime = EffectRuntime::new(9999, [0.0, 0.0], 1);
            runtime.source_status = Some(status);

            step(&mut effect, &mut runtime);

            assert_eq!(
                runtime.parent_color,
                Some([-1, expected[0], expected[1], expected[2]]),
                "status {status}"
            );
            assert!(runtime.parent_ghost_request.is_some(), "status {status} spawns an afterimage");
        }
    }

    #[test]
    fn an_unknown_status_falls_back_to_yellow() {
        let mut effect = MakeBlur::new();
        let mut runtime = EffectRuntime::new(9999, [0.0, 0.0], 1);

        step(&mut effect, &mut runtime);

        assert_eq!(runtime.parent_color, Some([-1, 200, 200, 0]));
    }
}
