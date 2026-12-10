//! Actor render phases written by ported effect bodies.
//!
//! `world::effect::port` records the official effect bodies' direct writes to
//! the caster's `CRenderObject::RenderObjectState` bytes and replays them onto
//! [`crate::world::Entity`] (`render.tintPhase`, `render.shrinkPhase`,
//! `render.outlineAlpha`, ...; see `port/runtime.rs` and `port/visual.rs`).
//! This module is the client-side consumer: the pure maths of the decompiled
//! render passes, separated from the sprite draw calls so it stays testable
//! without a GPU.
//!
//! Every formula below is a transliteration of the decompilation:
//!
//! * [`draw_tinted_quad`] - `CRenderObject::DrawTintedQuad`,
//!   `RenderObject.cpp:826-846` (called from `DrawStatusOverlays`,
//!   `RenderObject.cpp:720-745`, and `GameObject.cpp:400-428`).
//! * [`pulse_scale`] - `CRenderObject::ScaleByPulse`,
//!   `RenderObject.cpp:749-767` (also `ScaleByFadePulse`,
//!   `RenderObject.cpp:3009-3017`, and `CGameActor::GetNameOffset`,
//!   `GameActor.cpp:932-940`, which use the same ramp).
//! * [`outline_alpha`] - the outline copy color, `Player.cpp:1139-1190`.

use crate::graphics::Color;

/// Fixed quad colour of the official flag-`0x4000` tinted body
/// (`CRenderObject::DrawStatusOverlays` calls `DrawTintedQuad(quad, 5, 5, 255,
/// palette)`; `RenderObject.cpp:739`).
pub const TINT_BLUE: [u8; 3] = [5, 5, 255];

/// Fixed quad colour of the official flag-`0x40000` tinted body
/// (`DrawTintedQuad(quad, 255, 5, 5, palette)`; `RenderObject.cpp:743`).
pub const TINT_RED: [u8; 3] = [255, 5, 5];

/// Flag-`0x20` pressed body squash factor (`ActorGeometry.cpp:129-145`).
///
/// The official phase is `stateCnt - 17` (0..33). Frames 0..3 ramp the factor
/// down from 1.0 to 0.4; the rest hold a random 0.34..0.40. The port uses the
/// midpoint so the sprite does not flicker, and the renderer applies the
/// factor as a vertical scale about the actor's feet.
pub fn pressed_body_scale(phase: f32) -> f32 {
    if phase <= 3.0 {
        (100.0 - phase * 20.0) * 0.01
    } else if phase <= 33.0 {
        0.37
    } else {
        1.0
    }
}

/// Flag-`0x80` kicked body screen shift, as a fraction of the sprite height
/// (`ActorGeometry.cpp:114-127`, y down).
///
/// The official phase is `stateCnt - 30` (0..70). Up to phase 18 the sprite is
/// lifted by `sin(phase * 5) * 0.3` of its height, then held at 0.3 for two
/// frames and eased back to zero by phase 23.
pub fn kicked_body_shift(phase: f32) -> f32 {
    if phase <= 18.0 {
        (phase * 5.0).to_radians().sin() * 0.3
    } else if phase <= 20.0 {
        0.3
    } else if phase <= 23.0 {
        (23.0 - phase) * 0.1
    } else {
        0.0
    }
}

/// Flag-`0x1000` four-way body: `(spread in screen pixels, alpha)` of the four
/// offset copies (`Player.cpp:1189`, `RenderObject.cpp:1832-1883`).
///
/// The player path passes `scale = 4.0`, so
/// `spread = 400 / desiredDistance * phase * 4`; the official camera is
/// 300 px, i.e. `1.333 * phase * 4`. Alpha is `(30 - phase) * 5` out of 255
/// and the copies stop by phase 30. Returns `None` when nothing is drawn.
pub fn four_way_blur(phase: f32) -> Option<(f32, f32)> {
    if phase > 30.0 {
        return None;
    }

    let alpha = ((30.0 - phase) * 5.0).clamp(0.0, 255.0) / 255.0;

    if alpha <= 0.0 {
        return None;
    }

    Some((1.333 * phase * 4.0, alpha))
}

/// Flag-`0x2000` quake body jitter in screen pixels (`x`, `y down`).
///
/// `ApplySpriteJitter(quad, box, offset, 11, 5)` offsets the four quad corners
/// by `400 / desiredDistance * (rand % 11 - 5)` (`RenderObject.cpp:1884-1907`);
/// the port uses one deterministic per-frame offset for the whole quad.
pub fn quake_jitter(tick: u32) -> (f32, f32) {
    let mut hash = tick.wrapping_mul(1_103_515_245).wrapping_add(12_345);
    hash ^= hash >> 13;
    let x = (hash % 11) as f32 - 5.0;
    hash = hash.wrapping_mul(1_103_515_245).wrapping_add(12_345);
    hash ^= hash >> 13;
    let y = (hash % 11) as f32 - 5.0;
    (1.333 * x, 1.333 * y)
}

/// Flag-`0x10000` jump body `(lift as a fraction of the sprite height, alpha
/// multiplier)` (`Player.cpp:1195-1203`).
///
/// The official lift is `400 / desiredDistance * phase * 20` with
/// `alpha = 255 - phase * 20`; the lift is capped at 1.5 sprite heights so a
/// long-lived effect cannot fly off screen.
pub fn jump_body_pose(phase: f32) -> (f32, f32) {
    let lift = (phase * 0.12).min(1.5);
    let alpha = ((255.0 - phase * 20.0) / 255.0).clamp(0.0, 1.0);
    (lift, alpha)
}

/// Flag-`0x20000` land body `(rise as a fraction of the sprite height, alpha
/// multiplier)` (`Player.cpp:1205-1218`).
///
/// The official uses `tintPhase`: `riseUnits = (25 - tintPhase) * 20` and
/// `alpha = (tintPhase - 10) * 17`, so the actor starts high and drops as the
/// alpha ramps in.
pub fn land_body_pose(tint_phase: f32) -> (f32, f32) {
    let rise = ((25.0 - tint_phase) * 0.05).clamp(0.0, 1.5);
    let alpha = ((tint_phase - 10.0) * 17.0 / 255.0).clamp(0.0, 1.0);
    (rise, alpha)
}

/// Flag-`0x100` hit body white-overlay alpha (=`GameObject.cpp:403-417`).
pub fn hit_body_overlay_alpha(phase: f32) -> f32 {
    let alpha = if phase <= 5.0 {
        phase * 50.0
    } else if phase <= 8.0 {
        255.0
    } else if phase <= 11.0 {
        895.0 - phase * 80.0
    } else {
        0.0
    };

    (alpha / 255.0).clamp(0.0, 1.0)
}

/// Flag-`0x100000` manhole body alpha (`Player.cpp:1223-1236`).
pub fn manhole_alpha() -> f32 {
    0x1E as f32 / 255.0
}

/// Fixed RGB of the flag-selected `DrawTintedQuad` overlay.
///
/// `0x4000` selects the blue quad (`5, 5, 255`) and `0x40000` the red one
/// (`255, 5, 5`); `None` means neither flag is set.
pub fn tint_overlay_rgb(flags: u32) -> Option<[u8; 3]> {
    if flags & 0x4000 != 0 {
        Some(TINT_BLUE)
    } else if flags & 0x40000 != 0 {
        Some(TINT_RED)
    } else {
        None
    }
}

/// `CRenderObject::ScaleByPulse` flag-`0x400` ("giant body") branch -
/// `RenderObject.cpp:760-767`.
///
/// ```c
/// const unsigned phase = growPhase * 4u + 90u;
/// if (phase < 270) scale = (1.5f - (g_sinTable[phase] + 1.0f) * 0.25f) * scale;
/// else scale = scale * 1.5f;
/// ```
///
/// The grow ramp is the mirror of [`pulse_scale`]: the actor starts at `1.0`
/// and grows to `1.5` as the phase advances, then stays there.
pub fn grow_scale(grow_phase: u8) -> f32 {
    let index = u32::from(grow_phase) * 4 + 90;

    if index < 270 {
        1.5 - (sin_table(index as usize) + 1.0) * 0.25
    } else {
        1.5
    }
}

/// Flat outline color of the official flag-`0x800` copies
/// (`(alpha << 24) + 0x3737FF`; `Player.cpp:1170`).
pub const OUTLINE_BLUE: Color = Color::rgb_u8(0x37, 0x37, 0xFF);

/// Flat outline color of the official flag-`0x80000` undead copies
/// (`(alpha << 24) + 0x056405`; `Player.cpp:1173`).
pub const OUTLINE_UNDEAD: Color = Color::rgb_u8(0x05, 0x64, 0x05);

/// One `CRenderObject::DrawTintedQuad` result.
///
/// The official function overwrites the whole quad color and then draws the
/// same quad twice; `None` (see [`draw_tinted_quad`]) means it draws nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TintedQuad {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
    /// Number of `DrawQuad` calls; always [`Self::DRAW_COUNT`] when the quad is
    /// drawn at all.
    pub draws: u8,
}

impl TintedQuad {
    /// The number of times `DrawTintedQuad` draws the quad
    /// (`RenderObject.cpp:838-839`).
    pub const DRAW_COUNT: u8 = 2;

    pub fn color(self) -> Color {
        Color::rgba_u8(self.red, self.green, self.blue, self.alpha)
    }
}

/// `CRenderObject::DrawTintedQuad(SpriteQuad&, short red, short green, short
/// blue, ...)` - `RenderObject.cpp:826-846`.
///
/// The caller passes the fixed color channels (see [`TINT_BLUE`] /
/// [`TINT_RED`]); this function computes the alpha ramp and whether the quad is
/// drawn:
///
/// ```c
/// if (phase <= 10)       color = ((phase * 15) << 24) | rgb;
/// else if (phase <= 20)  color = (0xA0 << 24) | rgb;
/// else if (phase <= 50)  color = ((51 - phase) * 5 << 24) | rgb;
/// if (tintPhase <= 50) { DrawQuad(quad); DrawQuad(quad); }
/// ```
///
/// `phase > 50` therefore draws nothing at all (the colour branches and the
/// draw guard share the same limit). `phase == 0` is drawn but fully
/// transparent; the caller can skip it without changing the image.
pub fn draw_tinted_quad(phase: u8, red: u8, green: u8, blue: u8) -> Option<TintedQuad> {
    let alpha = if phase <= 10 {
        phase * 15
    } else if phase <= 20 {
        0xA0
    } else if phase <= 50 {
        (51 - phase) * 5
    } else {
        return None;
    };

    Some(TintedQuad {
        red,
        green,
        blue,
        alpha,
        draws: TintedQuad::DRAW_COUNT,
    })
}

/// The fixed RGB of the two official `DrawTintedQuad` call sites, when the
/// actor's current tint is recognisably one of them.
///
/// `DrawTintedQuad` is called with blue `(5, 5, 255)` behind flag `0x4000` and
/// red `(255, 5, 5)` behind flag `0x40000` (`RenderObject.cpp:739-743`); the
/// flag word is not bridged to the entity. The reachable blue/red bodies
/// (`EF_BLUEBODY`, `EF_MADNESS_BLUE`, `EF_MADNESS_RED`) already put exactly
/// that hue on the caster through their descriptor body flash, so a strongly
/// blue or red tint snaps to the exact official constant; any other tint
/// (Landbody's warm flash, a plain white actor) is left as it is.
pub fn official_tint_rgb(tint: Color) -> Option<[u8; 3]> {
    let blue_dominant = tint.blue > tint.red * 1.5 && tint.blue > tint.green * 1.5;
    let red_dominant = tint.red > tint.green * 1.5 && tint.red > tint.blue * 1.5;

    if blue_dominant {
        Some(TINT_BLUE)
    } else if red_dominant {
        Some(TINT_RED)
    } else {
        None
    }
}

/// `CRenderObject::ScaleByPulse(float& scale)` - `RenderObject.cpp:749-767`.
///
/// ```c
/// const unsigned phase = shrinkPhase * 4u + 90u;
/// const unsigned index = phase >= 90u ? phase : 90u;
/// if (index < 270) scale = ((g_sinTable[index] + 1.0f) * 0.25f + 0.5f) * scale;
/// else scale = scale * 0.5f;
/// ```
///
/// `ScaleByFadePulse` (`RenderObject.cpp:3009-3017`) and
/// `CGameActor::GetNameOffset` (`GameActor.cpp:932-940`) use the same ramp; the
/// latter's `index > 270` is equivalent because `g_sinTable[270] == -1`.
///
/// The value is the multiplier the caller applies to the actor scale; `1.0` at
/// `shrinkPhase == 0`, `0.5` from `shrinkPhase == 45` up (including any phase
/// the byte can hold past the official `0..=45` write range).
pub fn pulse_scale(shrink_phase: u8) -> f32 {
    let index = u32::from(shrink_phase) * 4 + 90;

    if index < 270 {
        (sin_table(index as usize) + 1.0) * 0.25 + 0.5
    } else {
        0.5
    }
}

/// Outline alpha factor of `render.outlineAlpha` (`unsigned char`), matching
/// the `(alpha << 24) | rgb` color of the official outline copies
/// (`Player.cpp:1142`, `RenderObject.cpp:2072`).
pub fn outline_alpha(alpha: u8) -> f32 {
    f32::from(alpha) / 255.0
}

/// `g_sinTable[index]` from the decompiled client.
///
/// `CreateTrigonometricTable` (`ClientAngles.cpp:24-34`) fills
/// `g_sinTable[index] = ClientSin(index / 180.0f * 3.141592f)`, i.e. the
/// literal `3.141592f` (not `PI`) and a double-precision `sin` narrowed to
/// `f32`. The pulse ramp reads indices `90..270` only, so the positive half is
/// the only part needed here.
#[allow(clippy::approx_constant)]
fn sin_table(index: usize) -> f32 {
    let angle = index as f32 / 180.0f32 * 3.141592f32;

    (angle as f64).sin() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blue(phase: u8) -> Option<TintedQuad> {
        draw_tinted_quad(phase, TINT_BLUE[0], TINT_BLUE[1], TINT_BLUE[2])
    }

    fn red(phase: u8) -> Option<TintedQuad> {
        draw_tinted_quad(phase, TINT_RED[0], TINT_RED[1], TINT_RED[2])
    }

    // `DrawTintedQuad` alpha ramp, exact values from `RenderObject.cpp:826-846`.
    #[test]
    fn tint_alpha_ramp_matches_the_decompiled_branches() {
        assert_eq!(blue(0).unwrap().alpha, 0, "0 * 15");
        assert_eq!(blue(1).unwrap().alpha, 15);
        assert_eq!(blue(5).unwrap().alpha, 75);
        assert_eq!(blue(10).unwrap().alpha, 150, "last `phase * 15` frame");

        // `phase <= 20` pins 0xA0 regardless of the phase.
        assert_eq!(blue(11).unwrap().alpha, 0xA0);
        assert_eq!(blue(15).unwrap().alpha, 0xA0);
        assert_eq!(blue(20).unwrap().alpha, 0xA0);

        // `phase <= 50` ramps (51 - phase) * 5 back down.
        assert_eq!(blue(21).unwrap().alpha, 150);
        assert_eq!(blue(30).unwrap().alpha, 105);
        assert_eq!(blue(49).unwrap().alpha, 10);
        assert_eq!(blue(50).unwrap().alpha, 5, "last drawn frame");
    }

    #[test]
    fn tint_is_not_drawn_past_phase_fifty() {
        // The colour branches and the `if (tintPhase <= 50)` draw guard share
        // the same limit: 51..=255 produce no quad at all.
        for phase in [51u8, 52, 100, 151, 199, 200, 255] {
            assert_eq!(blue(phase), None, "phase {phase}");
            assert_eq!(red(phase), None, "phase {phase}");
        }
    }

    #[test]
    fn tint_keeps_the_caller_rgb() {
        let quad = blue(20).unwrap();
        assert_eq!((quad.red, quad.green, quad.blue), (5, 5, 255));
        assert_eq!(quad.draws, 2, "DrawTintedQuad calls DrawQuad twice");

        let quad = red(30).unwrap();
        assert_eq!((quad.red, quad.green, quad.blue), (255, 5, 5));
    }

    #[test]
    fn tint_color_is_argb_bytes_over_255() {
        let color = blue(10).unwrap().color();
        assert!((color.red - 5.0 / 255.0).abs() < 1e-6);
        assert!((color.green - 5.0 / 255.0).abs() < 1e-6);
        assert!((color.blue - 1.0).abs() < 1e-6);
        assert!((color.alpha - 150.0 / 255.0).abs() < 1e-6);
    }

    // `ScaleByPulse`, exact `f32` results of
    // `((g_sinTable[shrinkPhase * 4 + 90] + 1) * 0.25 + 0.5)`.
    #[test]
    fn pulse_scale_matches_the_decompiled_ramp() {
        assert_eq!(pulse_scale(0), 1.0, "sin(90 deg) == 1");
        assert!((pulse_scale(1) - 0.999_391_0).abs() < 1e-6);
        assert!((pulse_scale(5) - 0.984_923_2).abs() < 1e-6);
        assert!((pulse_scale(10) - 0.941_511_2).abs() < 1e-6);
        assert!((pulse_scale(11) - 0.929_835_1).abs() < 1e-6);
        assert!((pulse_scale(20) - 0.793_412_2).abs() < 1e-6);
        assert!((pulse_scale(22) - 0.758_725_0).abs() < 1e-6);
        assert!((pulse_scale(30) - 0.625_000_2).abs() < 1e-6);
        assert!((pulse_scale(40) - 0.515_076_9).abs() < 1e-6);
        assert!((pulse_scale(44) - 0.500_609_0).abs() < 1e-6);
    }

    #[test]
    fn pulse_scale_is_half_from_phase_forty_five() {
        // `index >= 270` takes the `scale * 0.5f` branch; `sin(270 deg)` is -1,
        // so phase 45's value coincides with the ramp's minimum.
        assert_eq!(pulse_scale(45), 0.5);
        assert_eq!(pulse_scale(46), 0.5);
        assert_eq!(pulse_scale(100), 0.5);
        assert_eq!(pulse_scale(199), 0.5);
        assert_eq!(pulse_scale(255), 0.5);
    }

    #[test]
    fn official_tint_rgb_snaps_only_saturated_blue_and_red() {
        // `EF_BLUEBODY` / `EF_MADNESS_BLUE` body flash.
        assert_eq!(official_tint_rgb(Color::rgb(0.02, 0.02, 1.0)), Some(TINT_BLUE));
        // `EF_MADNESS_RED` body flash.
        assert_eq!(official_tint_rgb(Color::rgb(1.0, 0.02, 0.02)), Some(TINT_RED));
        // Landbody's warm flash and a plain white actor are not one of the two
        // fixed call-site colours.
        assert_eq!(official_tint_rgb(Color::rgb(0.9, 0.85, 0.7)), None);
        assert_eq!(official_tint_rgb(Color::WHITE), None);
    }

    #[test]
    fn outline_alpha_is_the_byte_over_255() {
        assert_eq!(outline_alpha(0), 0.0);
        assert!((outline_alpha(50) - 50.0 / 255.0).abs() < 1e-6);
        assert!((outline_alpha(100) - 100.0 / 255.0).abs() < 1e-6);
        assert!((outline_alpha(199) - 199.0 / 255.0).abs() < 1e-6);
        assert!((outline_alpha(200) - 200.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn pressed_body_scale_matches_the_decompiled_ramp() {
        assert_eq!(pressed_body_scale(0.0), 1.0);
        assert!((pressed_body_scale(3.0) - 0.4).abs() < 1e-6);
        assert!((pressed_body_scale(10.0) - 0.37).abs() < 1e-6);
        assert_eq!(pressed_body_scale(40.0), 1.0);
    }

    #[test]
    fn kicked_body_shift_is_zero_at_the_edges_and_held_in_the_middle() {
        assert!(kicked_body_shift(0.0).abs() < 1e-6);
        assert!((kicked_body_shift(18.0) - 0.3).abs() < 1e-6, "sin(90 deg) == 1");
        assert!((kicked_body_shift(20.0) - 0.3).abs() < 1e-6);
        assert!(kicked_body_shift(23.0).abs() < 1e-6);
        assert!(kicked_body_shift(50.0).abs() < 1e-6);
    }

    #[test]
    fn four_way_blur_fades_out_by_phase_thirty() {
        let (spread, alpha) = four_way_blur(0.0).unwrap();
        assert!(spread.abs() < 1e-6);
        assert!((alpha - 150.0 / 255.0).abs() < 1e-6);

        let (spread, alpha) = four_way_blur(10.0).unwrap();
        assert!((spread - 53.32).abs() < 1e-3);
        assert!((alpha - 100.0 / 255.0).abs() < 1e-6);

        assert!(four_way_blur(30.0).is_none());
        assert!(four_way_blur(31.0).is_none());
    }

    #[test]
    fn quake_jitter_is_bounded_and_deterministic() {
        let (x, y) = quake_jitter(1234);
        assert_eq!((x, y), quake_jitter(1234));
        assert!(x.abs() <= 1.333 * 5.0 + 1e-3);
        assert!(y.abs() <= 1.333 * 5.0 + 1e-3);
        assert_ne!(quake_jitter(1), quake_jitter(2));
    }

    #[test]
    fn jump_and_land_ramps_match_the_decompiled_alpha() {
        let (lift, alpha) = jump_body_pose(0.0);
        assert_eq!(lift, 0.0);
        assert!((alpha - 1.0).abs() < 1e-6);
        let (lift, alpha) = jump_body_pose(5.0);
        assert!((lift - 0.6).abs() < 1e-6);
        assert!((alpha - 155.0 / 255.0).abs() < 1e-6);
        assert_eq!(jump_body_pose(20.0).1, 0.0);

        let (rise, alpha) = land_body_pose(0.0);
        assert!((rise - 1.25).abs() < 1e-6);
        assert_eq!(alpha, 0.0);
        let (rise, alpha) = land_body_pose(20.0);
        assert!((rise - 0.25).abs() < 1e-6);
        assert!((alpha - 170.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn hit_body_overlay_ramps_then_disappears() {
        assert_eq!(hit_body_overlay_alpha(0.0), 0.0);
        assert!((hit_body_overlay_alpha(3.0) - 150.0 / 255.0).abs() < 1e-6);
        assert_eq!(hit_body_overlay_alpha(8.0), 1.0);
        assert!((hit_body_overlay_alpha(10.0) - 95.0 / 255.0).abs() < 1e-6);
        assert_eq!(hit_body_overlay_alpha(12.0), 0.0);
    }

    #[test]
    fn manhole_and_tint_overlay_colors_are_the_official_constants() {
        assert!((manhole_alpha() - 0x1E as f32 / 255.0).abs() < 1e-6);
        assert_eq!(tint_overlay_rgb(0x4000), Some(TINT_BLUE));
        assert_eq!(tint_overlay_rgb(0x40000), Some(TINT_RED));
        assert_eq!(tint_overlay_rgb(0), None);
    }

    #[test]
    fn grow_scale_mirrors_the_pulse_ramp() {
        assert!((grow_scale(0) - 1.0).abs() < 1e-6, "sin(90 deg) == 1");
        assert!(grow_scale(1) > grow_scale(0), "the actor keeps growing");
        assert!((grow_scale(44) - 1.5).abs() < 2.0e-3, "sin(266 deg) is almost -1");
        assert_eq!(grow_scale(45), 1.5, "the official clamp past index 270");
    }
}
