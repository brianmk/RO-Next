//! The official lucky-dodge effect (`MET_LUCKY_EFFECT`, type 17).
//!
//! A lucky dodge (rAthena `DMG_LUCY_DODGE` = 11, `wd.dmg_lv = ATK_LUCKY`,
//! `battle.cpp:8521-8528`) is reported on the **defender**: the attacker's
//! `ProcessHitMessage` forwards the hit to the target with action `0x5E`, and
//! the target's `ProcessHitMessage` takes the `id == 94` branch
//! (`RenderObject.cpp:3722-3725`). It sends `AM_MAKE_LUCKY` to itself
//! (`GameObject.cpp:1338-1344`), which spawns `MAKETYPE_LUCKY_EFFECT`
//! (`WorldObjects.cpp:1193-1198`):
//!
//! * sprite/action: the damage-skin message sprite pair (`이팩트\msg`), ACT
//!   **action 3**, at `position.y -= 20.0` (`AM_SETPOS` default,
//!   `MsgEffect.cpp:1861-1866`);
//! * the action plays **once**: `curMotion = int(elapsed / speed) % frames` and
//!   the object is removed when `motion / frames >= 1.0`
//!   (`MsgEffect.cpp:419-440`). `speed` is the ACT's per-action delay, which is
//!   `1.0` for `msg.act` action 3 (`CActRes::Speed`,
//!   `ActionResource.cpp:303-310`);
//! * unlike the damage number types, `CMsgEffect::Render` does **not** apply
//!   the `g_msgEffectShowSpecial` gate to it (`MsgEffect.cpp:1586-1602`), so a
//!   player who hides damage numbers still sees the clover;
//! * it follows the defender's x/z (`FollowOwner`, `MsgEffect.cpp:1308-1350`)
//!   and never fades or changes scale: the ACT cells carry the clover (image 4)
//!   and the `Lucky` word (image 5, from motion 2 on) with their own zoom
//!   values.
//!
//! The hit feedback is skipped for a lucky dodge, which is why the network
//! layer only spawns the number/effect and never the impact wave
//! (`GameObject.cpp:1768`).

use std::sync::Arc;

use cgmath::Point3;
use ragnarok_packets::EntityId;
use ro_next_interface::application::Clip;

use crate::graphics::{Color, ScreenClip, ScreenPosition, ScreenSize};
use crate::loaders::Sprite;
use crate::renderer::GameInterfaceRenderer;
use crate::world::effect::port::sprite_pass::distance_scale;
use crate::world::{Actions, Camera, Entity, Particle};

/// `MET_LUCKY_EFFECT` (`EffectTypes.h`).
#[allow(dead_code)] // data/provenance constant, also asserted by the tests
pub const LUCKY_EFFECT_TYPE: i32 = 17;

/// The `msg.act` action `MAKETYPE_LUCKY_EFFECT` plays
/// (`WorldObjects.cpp:1193-1198`).
#[allow(dead_code)]
pub const LUCKY_ACTION_INDEX: usize = 3;

/// The clover backdrop image of `msg.spr` (the first cell of every motion).
#[allow(dead_code)]
pub const LUCKY_BACKDROP_IMAGE: i32 = 4;

/// The `Lucky` word image of `msg.spr`, which joins from motion 2.
#[allow(dead_code)]
pub const LUCKY_WORD_IMAGE: i32 = 5;

/// `AM_SETPOS`'s default `position.y -= 20.0` (`MsgEffect.cpp:1861-1866`).
#[allow(dead_code)]
pub const LUCKY_SPAWN_OFFSET: f32 = 20.0;

/// The one-shot timing of the lucky action, independent of the sprite data so
/// the official `curMotion`/lifetime rules can be unit tested.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LuckyTimeline {
    elapsed_ms: f32,
    /// `CActRes::FrameCount(action)` (`ActionResource.cpp`).
    motion_count: usize,
    /// `CActRes::Speed(action)` (`ActionResource.cpp:303-310`), floored at 1.0
    /// like `CRenderObject::SetAction` (`RenderObject.cpp:494-529`).
    speed: f32,
}

impl LuckyTimeline {
    pub(crate) fn new(motion_count: usize, speed: f32) -> Self {
        Self {
            elapsed_ms: 0.0,
            motion_count,
            speed: speed.max(1.0),
        }
    }

    /// Milliseconds one motion is displayed for (`speed` frames at 24 ms).
    pub(crate) fn frame_duration_ms(&self) -> f32 {
        self.speed * crate::world::damage_number::timeline().frame_ms as f32
    }

    /// Milliseconds the whole one-shot animation lasts
    /// (`MsgEffect.cpp:419-440`).
    pub(crate) fn lifetime_ms(&self) -> f32 {
        self.motion_count as f32 * self.frame_duration_ms()
    }

    /// `curMotion = int(elapsed / speed) % frames` (`MsgEffect.cpp:429-433`).
    pub(crate) fn motion_index(&self) -> usize {
        if self.motion_count == 0 {
            return 0;
        }

        let motion = (self.elapsed_ms / self.frame_duration_ms()) as usize;
        motion % self.motion_count
    }

    /// Advances the official 24 ms clock; `false` once one whole cycle has
    /// played (`motion / frames >= 1.0`).
    pub(crate) fn update(&mut self, delta_time: f32) -> bool {
        if !delta_time.is_finite() || delta_time <= 0.0 {
            return true;
        }

        self.elapsed_ms += delta_time * 1000.0;
        self.elapsed_ms < self.lifetime_ms()
    }
}

/// One lucky-dodge clover animation over the defender.
pub struct LuckyEffect {
    entity_id: EntityId,
    /// Spawn anchor (already [`LUCKY_SPAWN_OFFSET`] above the actor) used when
    /// the owner is not in the entity list.
    position: Point3<f32>,
    sprite: Arc<Sprite>,
    actions: Arc<Actions>,
    action_index: usize,
    timeline: LuckyTimeline,
}

impl LuckyEffect {
    /// Spawns the clover over `entity_id`.
    ///
    /// `spawn_offset` is the `AM_SETPOS` y offset (the data file records it as
    /// `lucky.spawn_offset`, normally [`LUCKY_SPAWN_OFFSET`]).
    pub fn new(
        entity_id: EntityId,
        position: Point3<f32>,
        sprite: Arc<Sprite>,
        actions: Arc<Actions>,
        action_index: usize,
        spawn_offset: f32,
    ) -> Self {
        let motion_count = actions.actions.get(action_index).map_or(0, |action| action.motions.len());
        let speed = actions.delays.get(action_index).copied().unwrap_or(4.0);

        Self {
            entity_id,
            position: Point3::new(position.x, position.y + spawn_offset, position.z),
            sprite,
            actions,
            action_index,
            timeline: LuckyTimeline::new(motion_count, speed),
        }
    }

    /// The ACT motion count of the lucky action (28 for `msg.act` action 3).
    pub fn motion_count(&self) -> usize {
        self.timeline.motion_count
    }

    /// Milliseconds one motion is displayed for (`speed` frames at 24 ms).
    #[allow(dead_code)]
    pub fn frame_duration_ms(&self) -> f32 {
        self.timeline.frame_duration_ms()
    }

    /// Milliseconds the whole one-shot animation lasts
    /// (`MsgEffect.cpp:419-440`).
    #[allow(dead_code)]
    pub fn lifetime_ms(&self) -> f32 {
        self.timeline.lifetime_ms()
    }

    /// `curMotion = int(elapsed / speed) % frames` (`MsgEffect.cpp:429-433`).
    pub fn motion_index(&self) -> usize {
        self.timeline.motion_index()
    }

    fn anchor(&self, entities: &[Entity]) -> Point3<f32> {
        let owner_xz = entities
            .iter()
            .find(|entity| entity.get_entity_id() == self.entity_id)
            .map(|entity| {
                let position = entity.get_position();
                (position.x, position.z)
            });

        match owner_xz {
            Some((x, z)) => Point3::new(x, self.position.y, z),
            None => self.position,
        }
    }
}

impl Particle for LuckyEffect {
    fn update(&mut self, delta_time: f32) -> bool {
        self.timeline.update(delta_time)
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize, entities: &[Entity]) {
        if self.motion_count() == 0 {
            return;
        }

        let anchor = self.anchor(entities);
        let clip_space_position = camera.view_projection_matrix() * anchor.to_homogeneous();
        let screen = camera.clip_to_screen_space(clip_space_position);
        let screen = ScreenPosition {
            left: screen.x * window_size.width,
            top: screen.y * window_size.height,
        };

        let Some(distance_scale) = distance_scale(camera, anchor, window_size) else {
            return;
        };

        // `CMsgEffect::Render` draws the current ACT motion; the cell images,
        // offsets and zooms (clover 0.2 -> 1.0, word 0.4 -> 1.0) come from
        // `msg.act` action 3, and there is no fade (`MsgEffect.cpp:419-440`).
        self.actions.render_sprite_frame(
            renderer,
            &self.sprite,
            self.action_index,
            self.motion_index(),
            screen,
            ScreenClip::unbound(),
            Color::WHITE,
            distance_scale,
        );
    }

    fn culling_position(&self) -> Point3<f32> {
        self.position
    }

    /// The defender left the live entity list: keep the clover at its last
    /// known x/z like the other owner-following effects.
    fn owner_removed(&mut self, entity_id: EntityId, position: Point3<f32>) {
        if entity_id != self.entity_id {
            return;
        }

        self.position.x = position.x;
        self.position.z = position.z;
    }
}

#[cfg(test)]
mod tests {
    use super::{LUCKY_ACTION_INDEX, LUCKY_BACKDROP_IMAGE, LUCKY_EFFECT_TYPE, LUCKY_SPAWN_OFFSET, LUCKY_WORD_IMAGE, LuckyTimeline};

    #[test]
    fn official_type_17_and_action_3() {
        assert_eq!(LUCKY_EFFECT_TYPE, 17, "MET_LUCKY_EFFECT");
        assert_eq!(LUCKY_ACTION_INDEX, 3, "MAKETYPE_LUCKY_EFFECT animation = 3");
        assert_eq!(LUCKY_BACKDROP_IMAGE, 4, "msg.spr image 4 is the clover");
        assert_eq!(LUCKY_WORD_IMAGE, 5, "msg.spr image 5 is the Lucky word");
        assert_eq!(LUCKY_SPAWN_OFFSET, 20.0, "AM_SETPOS default y -= 20");
    }

    /// `msg.act` action 3 has 28 motions at speed 1.0 (24 ms each), so the
    /// clover lives for 672 ms and advances one motion per 24 ms.
    #[test]
    fn lucky_plays_action_three_once_at_the_act_speed() {
        let mut timeline = LuckyTimeline::new(28, 1.0);
        assert!((timeline.frame_duration_ms() - 24.0).abs() < 1e-6);
        assert!((timeline.lifetime_ms() - 672.0).abs() < 1e-6);
        assert_eq!(timeline.motion_index(), 0);

        assert!(timeline.update(0.024));
        assert_eq!(timeline.motion_index(), 1);
        assert!(timeline.update(0.024));
        assert_eq!(timeline.motion_index(), 2, "the Lucky word joins at motion 2");

        // Anything before the full 672 ms still runs.
        assert!(timeline.update(0.623));
        assert!(!timeline.update(0.001), "one full cycle ends the effect");
    }

    /// `CActRes::Speed` is per action, so a slower action holds every motion
    /// longer without changing the cell timing.
    #[test]
    fn slow_action_stretches_each_motion() {
        let mut timeline = LuckyTimeline::new(3, 4.0);
        assert!((timeline.frame_duration_ms() - 96.0).abs() < 1e-6);
        assert!((timeline.lifetime_ms() - 288.0).abs() < 1e-6);

        assert!(timeline.update(0.095));
        assert_eq!(timeline.motion_index(), 0);
        assert!(timeline.update(0.001));
        assert_eq!(timeline.motion_index(), 1);
    }

    /// `SetAction` floors the ACT speed at 1.0 (`RenderObject.cpp:494-529`).
    #[test]
    fn zero_speed_is_floored_to_one_frame_per_motion() {
        let timeline = LuckyTimeline::new(2, 0.0);
        assert!((timeline.frame_duration_ms() - 24.0).abs() < 1e-6);
    }
}
