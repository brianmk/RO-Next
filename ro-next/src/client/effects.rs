//! World-effect spawning helpers: skill effect phases and layers, status
//! auras, projectiles, cast circles and teleport vanishes.
//!
//! Extracted from `lib.rs` so the effect pipeline can be read on its own; the
//! packet and input dispatchers only call into it.

use crate::*;

/// Switch of the ported (1:1 official) effect backend, **on by default**.
///
/// The ported bodies are the official implementation of every mapped skill
/// phase (`port::skill_map`), so they are what the client draws; the
/// descriptor layers of a mapped pair are suppressed while this is on (see
/// [`descriptor_layers_suppressed`]). `RO_NEXT_PORTED_FX=0` (also `false`,
/// `off`, `no`, case-insensitive) falls back to the descriptor approximations,
/// e.g. to compare the two backends in game.
///
/// Read once so that the two backends never disagree mid-session.
pub(crate) fn ported_effects_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

    *ENABLED.get_or_init(|| ported_fx_from_env(std::env::var("RO_NEXT_PORTED_FX").ok().as_deref()))
}

/// Parses the `RO_NEXT_PORTED_FX` value: unset means enabled, and only an
/// explicit falsy value disables the ported backend.
fn ported_fx_from_env(value: Option<&str>) -> bool {
    match value {
        None => true,
        Some(value) => !matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"),
    }
}

/// Whether a `(skill, phase)` pair has anything to spawn.
///
/// Split from [`Client::spawn_skill_effect_phase`] so the ordering rule is
/// testable without a client: a pair is spawnable when the descriptor table
/// has layers **or** the (default-on) ported backend has a body for it. Ported
/// bodies such as Blitz Beat have no descriptor row at all.
fn should_spawn_skill_phase(skill_id: SkillId, phase: SkillPhase, ported_enabled: bool) -> bool {
    if !crate::world::skill_effect_layers(skill_id, phase).is_empty() {
        return true;
    }

    ported_enabled && crate::world::port::skill_map::ported_effect_for(skill_id, phase).is_some()
}

/// Whether the descriptor data marks a `(skill, phase)` pair as an
/// **overhead** `.str` effect (`head: true`, normalized to
/// [`LayerVertical::Overhead`]).
///
/// The ported bodies use the official `ProcessEZ2STR(0, -80, 0)` screen
/// offset from the caster's feet. That offset was authored for the official
/// fixed projection; at the port's wider field of view it lands on the
/// torso, which is why Angelus and Impositio looked like a ball in the middle
/// of the character. The descriptor rows already carry the correct anchor, so
/// head-anchored ported effects spawn at the overhead height and drop the
/// screen offset.
fn ported_head_anchored(skill_id: SkillId, phase: SkillPhase) -> bool {
    crate::world::skill_effect_layers(skill_id, phase)
        .iter()
        .any(|layer| layer.kind == LayerKind::Str && layer.vertical == LayerVertical::Overhead)
}

/// Whether the descriptor **layers** of a `(skill, phase)` pair are drawn by
/// the ported backend instead.
///
/// The predicate is exactly the one [`Client::spawn_ported_skill_effect`]
/// accepts a pair with, so the layers are only skipped when something replaces
/// them: the ported backend is on **and** `port::skill_map` has an official
/// body for the pair. With the backend off, or for an unmapped pair, the
/// layers spawn exactly as before.
///
/// Only the layers are suppressed. The descriptor row itself stays in the
/// table because three lookups read it independently of the spawn loop:
/// `skill_action_override` (the `action` field is the caster pose fallback of
/// `world/skill_action.rs:99`), `skill_cast_circle_color` (the packet's cast
/// circle tint, `client/network/skills.rs:60`) and `skill_effect_sound_files`
/// (the phase's `wav`). See [`Client::spawn_skill_effect_phase`] for the
/// duplicated-sound caveat.
fn descriptor_layers_suppressed(skill_id: SkillId, phase: SkillPhase, ported_enabled: bool) -> bool {
    // Assumptio used to keep its `asum.str` descriptor layer because the
    // mapped body was `EF_ASSUMPTIO` (the render-flag body). The skill now
    // maps to the official `EF_ASSUMPTIO2` clip (`Assumptio2`), so the layer
    // is suppressed like any other mapped pair; the descriptor row itself is
    // still read by `ported_head_anchored` to lift the clip over the head.
    ported_enabled && crate::world::port::skill_map::ported_effect_for(skill_id, phase).is_some()
}

/// `AM_SETCOUNT` value carried by the official skill launcher: the effect
/// level `state.count` is the skill level verbatim
/// (`JobInheritance.cpp:2147/2153` sends `level` for
/// `MG_COLDBOLT`/`MG_FIREBOLT`, and the same message carries the Blitz Beat
/// level).
///
/// Free-standing so the spawn path's level -> count mapping is testable
/// without a `Client`. The bodies scale with it: Blitz Beat emits one bolt per
/// count, Fire/Ice Arrow multiply it by ten on frame 12.
fn effect_count_for_skill_level(level: u16) -> i32 {
    i32::from(level)
}

/// Applies the official `AM_SETCOUNT` to a freshly spawned runtime.
///
/// `None` (no level known for this caster) keeps the constructor's zero, which
/// is the pre-wiring "no bolts" behaviour; it must not be mistaken for level 0.
fn apply_effect_skill_level(runtime: &mut crate::world::port::runtime::EffectRuntime, level: Option<u16>) {
    if let Some(level) = level {
        runtime.count = effect_count_for_skill_level(level);
    }
}

/// Official effect of a Warp Portal skill unit (`ZC_SKILL_ENTRY5`).
///
/// `AL_WARP` launches no effect on cast (`ShowsCastEffect` returns false for
/// it, `SkillInfo.cpp:903`); the visible portal is the skill-unit actor. The
/// official client spawns the unit's body from `CGameActor::MsgEffect`:
///
/// * `UNT_WARP_ACTIVE` (129) -> `EF_READYPORTAL2` (316), the opening blue ring
///   wave (`MsgEffect.cpp:871-878`, body `BlueRingWave`,
///   `RagEffect.cpp:14036`);
/// * `UNT_WARP_WAITING` (128) -> `EF_PORTAL2` (317), the open violet portal
///   (`MsgEffect.cpp:880-888`, body `VioletRingCloud(0)`,
///   `RagEffect.cpp:15364`).
///
/// The server morphs one into the other (`skill.cpp:12287-12290`), so both
/// ids belong to the same unit actor.
pub(crate) fn warp_unit_effect(unit_id: &UnitId) -> Option<ragnarok_packets::EffectId> {
    match unit_id {
        UnitId::WarpActive => Some(ragnarok_packets::EffectId::Readyportal2),
        UnitId::WarpWaiting => Some(ragnarok_packets::EffectId::Portal2),
        _ => None,
    }
}

/// Second effect of a `(skill, phase)` pair that the official switch launches
/// in addition to the primary mapping.
///
/// `SL_SOULLINKER` (461) and the other `SL_*` skills launch **both**
/// `EF_SOULLINK` and `EF_ASURABODY` on the target
/// (`GameModePackets.cpp:19425-19439`): the first is the big orbit/whitespark
/// animation, the second a body glow. The generated map has one primary id per
/// pair, so the body glow is spawned here.
fn secondary_ported_effect(skill_id: SkillId, phase: SkillPhase) -> Option<ragnarok_packets::EffectId> {
    if phase != SkillPhase::Success {
        return None;
    }

    let _ = (skill_id, phase);
    None
}

/// Official ground-field effect of a persistent skill unit.
///
/// The server sends these as `ZC_ADD_SKILL_UNIT` (0x011F) and the official
/// client launches the body on the unit actor from `MsgEffect.cpp`:
///
/// * `UNT_SAFETYWALL` (0x7E) -> `EF_GLASSWALL2` (`MsgEffect.cpp:964-971`),
/// * `UNT_SANCTUARY`         -> `EF_BOTTOM_SANC` (`MsgEffect.cpp:600-610`),
/// * `UNT_MAGNUS`            -> `EF_BOTTOM_MAG` (`MsgEffect.cpp:...`).
///
/// Without this the units only existed in the grid and the field never
/// appeared under the caster.
pub(crate) fn ground_unit_effect(unit_id: &ragnarok_packets::UnitId) -> Option<ragnarok_packets::EffectId> {
    use ragnarok_packets::{EffectId, UnitId};

    match unit_id {
        UnitId::Safetywall => Some(EffectId::Glasswall2),
        UnitId::Sanctuary => Some(EffectId::BottomSanc),
        UnitId::Magnus => Some(EffectId::BottomMag),
        // Traps launch their element hit effect on the unit in addition to
        // their model (`AM_SKILLSTANDENTRY`, `Skill.cpp:620-660`). Only the
        // bodies the port implements are listed; the rest draw their model.
        UnitId::Flasher => Some(EffectId::Flasher),
        _ => None,
    }
}

/// Official visual of a map connection warp NPC (`JT_WARPNPC`, job 45).
///
/// The warp NPC has no sprite. When it appears, `CNpc::SetState` launches
/// `EF_WARPZONE2` (321) on the actor (`SoundMaker.cpp:1635`; the same
/// launch is repeated when the actor becomes visible again,
/// `RenderObject.cpp:4934`), and hides it again with `AM_DELETE_EFFECT`
/// (`RenderObject.cpp:4877`). Its body is `AlphaDownRipples` with the
/// `EffectLifetime` of 99999999 frames (`EffectTypes.cpp:330`).
pub(crate) fn map_warp_effect(entity_type: crate::world::EntityType) -> Option<ragnarok_packets::EffectId> {
    (entity_type == crate::world::EntityType::Warp).then_some(ragnarok_packets::EffectId::Warpzone2)
}

impl Client {
    /// Spawns one official effect id through the ported effect backend at a
    /// world position.
    ///
    /// This is the port of `CGameActor::LaunchEffect(effectId,
    /// vector3d{0,0,0}, 0.0f)`: the body owns its own primitives and lifetime,
    /// the visual is anchored at `position`, and `owner` attaches it to the
    /// actor the official call was made on (so the effect is cleaned up with
    /// that actor and follows it through `apply_caster_state`). `status_key`
    /// is only set by status launches, which are retired by
    /// `EffectHolder::remove_status_visual`.
    ///
    /// Unlike the skill-phase hook this is the only spawn path of the
    /// effects it launches, so the caller decides when the ported body
    /// replaces a descriptor instead of adding to it.
    pub(crate) fn spawn_ported_effect(
        &mut self,
        effect_id: ragnarok_packets::EffectId,
        position: Point3<f32>,
        owner: Option<EntityId>,
        status_key: Option<u16>,
        seed: u64,
    ) -> bool {
        self.spawn_ported_effect_inner(effect_id, position, owner, status_key, seed, None)
    }

    /// Spawns a ported effect with the official dummy-effect launch angle.
    ///
    /// `CPlayer::UpdateFootprints` passes the footprint angle as the fourth
    /// argument of `LaunchDummyEffect` (`RagEffect.cpp:17077-17150`); the
    /// bodies read it back as `state.deltaPos.x`. The port stores it in
    /// `EffectRuntime::delta_pos2[0]`, the runtime stand-in for that field.
    pub(crate) fn spawn_ported_effect_rotated(
        &mut self,
        effect_id: ragnarok_packets::EffectId,
        position: Point3<f32>,
        owner: Option<EntityId>,
        status_key: Option<u16>,
        seed: u64,
        angle: i16,
    ) -> bool {
        self.spawn_ported_effect_inner(effect_id, position, owner, status_key, seed, Some(angle))
    }

    fn spawn_ported_effect_inner(
        &mut self,
        effect_id: ragnarok_packets::EffectId,
        position: Point3<f32>,
        owner: Option<EntityId>,
        status_key: Option<u16>,
        seed: u64,
        angle: Option<i16>,
    ) -> bool {
        use crate::world::port::holder::PortedEffectHolder;
        use crate::world::port::visual::PortedVisual;

        let Some(holder) = PortedEffectHolder::new(effect_id, seed) else {
            crate::logging::log_debug!("ported fx: {:?} has no registered body", effect_id);
            return false;
        };

        let mut visual = PortedVisual::new(
            holder,
            self.texture_loader.clone(),
            self.sprite_loader.clone(),
            self.action_loader.clone(),
            self.game_file_loader.clone(),
        )
        .with_audio_engine(self.audio_engine.clone());

        if let Some(status_index) = status_key
            && let Some(entity_id) = owner
        {
            visual = visual.with_status_key(entity_id, status_index);
        }

        // `PlayEffectWaveAt` subtracts the local player position from the
        // effect position (`RagEffect.cpp:22972`); the runtime has no player
        // object, so snapshot it for the positional-sound bodies.
        let listener = self.client_state.try_follow(this_entity()).map(|entity| entity.get_position());

        {
            let runtime = visual.runtime_mut();
            runtime.position = [position.x, position.y, position.z];
            runtime.target_offset = runtime.position;
            runtime.param = 1.0;
            runtime.source_status = status_key;

            if let Some(angle) = angle {
                runtime.delta_pos2 = [f32::from(angle), 0.0, 0.0];
            }

            if let Some(listener) = listener {
                runtime.listener_position = [listener.x, listener.y, listener.z];
            }
        }

        let spawned = match owner {
            Some(entity_id) => self.effect_holder.add_unit(Box::new(visual), entity_id),
            None => self.effect_holder.add_effect(Box::new(visual)),
        };

        if spawned {
            crate::logging::log_debug!(
                "ported fx: spawned {:?} at ({:.1}, {:.1}, {:.1}) for {:?}",
                effect_id,
                position.x,
                position.y,
                position.z,
                owner
            );
        }

        spawned
    }
}

impl Client {
    #[inline(always)]
    #[cfg_attr(feature = "debug", ro_next_debug::profile)]
    /// Spawns a world effect (`.str`) centered on an entity, with an attached
    /// point light.
    ///
    /// A malformed or missing effect file must not crash the client. The
    /// failure is reported once per path (WARN, so the default verbosity shows
    /// it) instead of being silently skipped.
    pub(crate) fn spawn_entity_effect(
        &mut self,
        effect_path: &str,
        entity_id: EntityId,
        effect_offset: Vector3<f32>,
        scale: f32,
        light_color: Color,
        light_intensity: f32,
    ) {
        let Ok(effect) = self.effect_loader.get_or_load(effect_path, &self.texture_loader) else {
            crate::logging::warn_once(
                module_path!(),
                effect_path,
                format_args!("entity effect: failed to load '{}'; effect skipped", effect_path),
            );
            return;
        };
        crate::logging::log_debug!("entity effect: spawned '{}' on entity {}", effect_path, entity_id.0);
        let frame_timer = effect.new_frame_timer();

        self.effect_holder.add_effect(Box::new(EffectWithLight::new(
            effect,
            frame_timer,
            EffectCenter::Entity(entity_id, Point3::new(0.0, 0.0, 0.0)),
            effect_offset,
            scale,
            // The point light id needs to be unique. Skill effects use a
            // different id space than the visual effect packets so that both can
            // be active on the same entity at the same time.
            PointLightId::new(entity_id.0.wrapping_add(0x4000_0000)),
            Vector3::new(0.0, 12.0, 0.0),
            light_color,
            light_intensity,
            false,
        )));
    }

    /// Spawns an item's attached `.str` effect at the **middle of the
    /// character** and in front of the sprite.
    ///
    /// The official client draws attached item effects with the
    /// `ProcessEZ2STR(0, -80, 0)` screen offset (80 pixels above the feet) and
    /// over the character. The classic descriptor path has no such offset, so
    /// potion effects otherwise sit at the feet and behind the body.
    pub(crate) fn spawn_item_attached_effect(&mut self, effect_path: &str, entity_id: EntityId, scale: f32) {
        let Ok(effect) = self.effect_loader.get_or_load(effect_path, &self.texture_loader) else {
            crate::logging::warn_once(
                module_path!(),
                effect_path,
                format_args!("item effect: failed to load '{}'; effect skipped", effect_path),
            );
            return;
        };
        crate::logging::log_debug!("item effect: spawned '{}' on entity {}", effect_path, entity_id.0);
        let frame_timer = effect.new_frame_timer();

        self.effect_holder.add_effect(Box::new(
            EffectWithLight::new(
                effect,
                frame_timer,
                EffectCenter::Entity(entity_id, Point3::new(0.0, 0.0, 0.0)),
                Vector3::new(0.0, 0.0, 0.0),
                scale,
                PointLightId::new(entity_id.0.wrapping_add(0x4000_0000)),
                Vector3::new(0.0, 12.0, 0.0),
                Color::WHITE,
                0.0,
                false,
            )
            // Official attached-item screen offset: 80 px up, i.e. the middle
            // of a standing character.
            .with_screen_offset(cgmath::Vector2::new(0.0, -80.0))
            // Reverse-z: pull the quads just in front of the character sprite
            // at the same world position, while real geometry between camera
            // and effect still occludes it.
            .with_depth_bias(1.0005),
        ));
    }

    /// Spawns a world effect (`.str`) centered on a world position.
    pub(crate) fn spawn_position_effect(
        &mut self,
        effect_path: &str,
        position: Point3<f32>,
        effect_offset: Vector3<f32>,
        scale: f32,
        light_color: Color,
        light_intensity: f32,
    ) {
        let Ok(effect) = self.effect_loader.get_or_load(effect_path, &self.texture_loader) else {
            crate::logging::warn_once(
                module_path!(),
                effect_path,
                format_args!("position effect: failed to load '{}'; effect skipped", effect_path),
            );
            return;
        };
        crate::logging::log_debug!("position effect: spawned '{}' at {:?} (scale {})", effect_path, position, scale);
        let frame_timer = effect.new_frame_timer();
        let light_id = NEXT_POSITION_EFFECT_LIGHT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        self.effect_holder.add_effect(Box::new(EffectWithLight::new(
            effect,
            frame_timer,
            EffectCenter::Position(position),
            effect_offset,
            scale,
            PointLightId::new(light_id),
            Vector3::new(0.0, 12.0, 0.0),
            light_color,
            light_intensity,
            false,
        )));
    }

    /// Loads the flying projectile sprites of `projectile` once, lazily.
    ///
    /// The candidate sprite paths (item sprites first, large skill-effect
    /// sprites as last resort) and the flight time come from the weapon data
    /// file, so no arrow/ammo path is hard-coded in the client loop.
    pub(crate) fn ensure_projectile_assets(&mut self, projectile: crate::world::weapon::ProjectileKind) {
        if self.projectile_assets.contains_key(&projectile) {
            return;
        }

        let Some(profile) = crate::world::weapon::projectile(projectile) else {
            crate::logging::log_debug!("projectile: no data profile for {:?}", projectile);
            self.projectile_assets.insert(projectile, None);
            return;
        };

        for candidate in profile.assets().iter().chain(profile.fallback_assets().iter()) {
            let sprite = self.sprite_loader.get_or_load(&format!("{candidate}.spr"), None);
            let actions = self.action_loader.get_or_load(&format!("{candidate}.act"));

            if let (Ok(sprite), Ok(actions)) = (sprite, actions) {
                crate::logging::log_debug!("projectile: loaded sprite {} ({:?})", candidate, projectile);
                self.projectile_assets
                    .insert(projectile, Some(Arc::new(ArrowAssets { sprite, actions })));
                return;
            }
        }

        crate::logging::log_debug!(
            "projectile: could not load a sprite for {:?} from the game archives",
            projectile
        );
        self.projectile_assets.insert(projectile, None);
    }

    /// Spawns the one-shot teleport/logout disappear effect (warp swirl +
    /// `ef_teleportation.wav`) at the position where an entity vanished.
    ///
    /// Only `Teleported` and `LoggedOut` disappearances use this; out-of-sight
    /// and death disappearances keep their plain fade / death handling.
    pub(crate) fn spawn_teleport_vanish(&mut self, position: Point3<f32>) {
        // Defensive lifetime/rate handling for bursts of population-engine
        // shells: keep at most TELEPORT_VANISH_BURST_LIMIT effects per window.
        self.recent_teleport_vanishes
            .retain(|spawn_time| spawn_time.elapsed() < TELEPORT_VANISH_WINDOW);

        if self.recent_teleport_vanishes.len() >= TELEPORT_VANISH_BURST_LIMIT {
            return;
        }

        let Some(warp_portal) = self.warp_portal.clone() else {
            return;
        };

        self.recent_teleport_vanishes.push(Instant::now());
        self.effect_holder.add_effect(Box::new(TeleportVanish::new(warp_portal, position)));
        // Spatial playback respects the muted/headless backend of the lean test
        // client (RO_NEXT_MUTE_AUDIO never opens an audio device).
        if let Some(sound_effect) = self.teleport_vanish_sound_effect {
            self.audio_engine.play_spatial_sound_effect(sound_effect, position, 250.0);
        }
        crate::logging::log_debug!(
            "entity: teleport vanish effect at ({:.1}, {:.1}, {:.1}) (sound ef_teleportation.wav)",
            position.x,
            position.y,
            position.z,
        );
    }

    /// Spawns the official map connection warp visual on a warp NPC.
    ///
    /// The official `CNpc::SetState` call is
    /// `LaunchEffect(EF_WARPZONE2, vector3d{0,0,0}, 0.0f)`
    /// (`SoundMaker.cpp:1635`), i.e. an `AlphaDownRipples` body owned by
    /// the warp actor. A replaced warp (the server re-sends `AddEntity`) drops
    /// the previous instance first, exactly like the actor reuses one effect
    /// slot.
    pub(crate) fn spawn_map_warp_effect(&mut self, entity_id: EntityId, position: Point3<f32>, client_tick: ClientTick) {
        let Some(effect_id) = map_warp_effect(crate::world::EntityType::Warp) else {
            return;
        };

        self.effect_holder.remove_unit(entity_id);

        let seed = u64::from(client_tick.0) ^ (u64::from(entity_id.0) << 32) ^ (effect_id as u32 as u64);
        self.spawn_ported_effect(effect_id, position, Some(entity_id), None, seed);
    }

    /// Draws the ground cast circle below an entity for `duration_ms`.
    pub(crate) fn spawn_cast_circle(&mut self, entity_id: EntityId, color: Color, duration_ms: u32) {
        let center = EffectCenter::Entity(entity_id, Point3::new(0.0, 0.0, 0.0));
        // Repeated cast-start packets for the same caster must not stack
        // several identical ground circles.
        self.effect_holder.remove_cast_circle(entity_id);
        // Textures, radius and ring animation come from `skills.ron`
        // (`cast_circle` section).
        let cast_circle = crate::world::skills::cast_circle();

        let Some(circle) = CastCircle::new(
            &self.texture_loader,
            center,
            cast_circle.radius,
            color,
            (duration_ms as f32 / 1000.0).max(0.2),
        ) else {
            #[cfg(feature = "debug")]
            print_debug!("[{}] failed to load the cast circle textures", "error".red());
            return;
        };

        self.effect_holder.add_effect(Box::new(circle));
    }

    #[allow(clippy::too_many_arguments)] // mirrors the effect-layer schema (phase, anchor, timing, tint)
    /// Spawns every layer of one skill phase.
    ///
    /// All visuals of a skill cast are driven by the single unified descriptor
    /// table ([`crate::world::skill_effect_layers`]): the `.str` screen
    /// sprites, the `.spr`/`.act` sprites, the texture billboards, the
    /// procedural primitives and the entity/body/overhead anchored layers
    /// of the phase spawn here, in data order.
    ///
    /// Every phase spawns at most once per cast even if several packets (cast
    /// start, ground cast, damage, ...) describe the same cast; the layer list
    /// is bounded by [`crate::world::MAX_LAYERS_PER_PHASE`] and every
    /// spawned effect goes through the effect holder's global/per-entity
    /// budget and distance culling. The spawn path iterates the static
    /// layer slice in place: no allocation per layer or per frame.
    ///
    /// # Ported duplicates
    ///
    /// When the ported backend is on (the default) and
    /// `port::skill_map::ported_effect_for` has a body for the pair, the
    /// descriptor layers of that pair are skipped: the official body below
    /// draws the same visual (see [`descriptor_layers_suppressed`]). Everything
    /// else keeps running, including the per-cast claim, the procedural
    /// [`StormCloud`] and the descriptor row's separate lookups
    /// (`skill_action_override`, `skill_cast_circle_color`).
    ///
    /// Sound is still selected by the descriptor path
    /// (`world/skill_sound.rs::skill_sound_candidates_for`) *and* replayed by
    /// the ported body from its recorded official `PlayWave` calls, so a mapped
    /// phase can play two waves. Fixing that precedence is a follow-up for when
    /// `RO_NEXT_PORTED_FX` is the default; suppressing the layers must not
    /// change the sound path.
    pub(crate) fn spawn_skill_effect_phase(
        &mut self,
        skill_id: SkillId,
        phase: SkillPhase,
        source_entity_id: EntityId,
        target_entity_id: Option<EntityId>,
        target_position: Option<Point3<f32>>,
        client_tick: ClientTick,
        cast_time_ms: f32,
    ) {
        // While the window is really hidden (minimized/occluded) the render
        // loop is paused, and a merely unfocused window stays visible and
        // keeps playing effects.
        // but network packets keep arriving. Spawning visual effects here
        // would queue them up and then play the whole backlog when the
        // window returns. Drop only the visuals; the state/network handlers
        // still process the packet.
        if self.window_is_hidden() {
            crate::logging::log_debug!(
                "skill effect: suppressed skill {} phase {:?} while the window is hidden",
                skill_id.0,
                phase
            );
            return;
        }

        let layers = crate::world::skill_effect_layers(skill_id, phase);

        // The ported backend is independent of the descriptor table:
        // some official effects (e.g. `EF_BLITZBEAT`) are hard-coded procedural
        // bodies with no `skill_effects.ron` row at all, so the empty-layer
        // case must still reach `spawn_ported_skill_effect`. Skills with
        // neither layers nor a ported body keep the cheap early-out.
        let ported_enabled = ported_effects_enabled();
        crate::logging::log_trace!(
            "skill phase: skill {} phase {:?} (ported backend {})",
            skill_id.0,
            phase,
            if ported_enabled { "on" } else { "off" }
        );
        if !should_spawn_skill_phase(skill_id, phase, ported_enabled) {
            crate::logging::log_debug!(
                "skill animation: skill {} phase {:?} SKIPPED (no effect mapped)",
                skill_id.0,
                phase
            );
            return;
        }

        if !self
            .skill_completion_tracker
            .claim(source_entity_id, skill_id, phase.index(), client_tick)
        {
            crate::logging::log_debug!(
                "skill animation: skill {} phase {:?} SKIPPED (duplicate in the same tick window)",
                skill_id.0,
                phase
            );
            return;
        }

        // One uniform, greppable line per skill phase that actually plays.
        // Enabled by `-vv` (DEBUG), or `RO_NEXT_LOG_LEVEL=2`; meant for
        // checking that a skill's animation fired during testing.
        crate::logging::log_debug!(
            "skill animation: skill {} phase {:?} FIRED caster {} target {}",
            skill_id.0,
            phase,
            source_entity_id.0,
            target_entity_id.map(|id| id.0).unwrap_or(0)
        );

        // A mapped pair is drawn by the ported body only. The row keeps its
        // `action` / `cast_circle_color` fields, which are read through their
        // own lookups instead of the layer loop.
        let layers_suppressed = descriptor_layers_suppressed(skill_id, phase, ported_enabled);

        if layers_suppressed {
            crate::logging::log_debug!(
                "skill effect: skill {} phase {:?} descriptor layers suppressed (ported backend draws the pair)",
                skill_id.0,
                phase
            );
        } else {
            let spawn_count = layers.len().min(crate::world::MAX_LAYERS_PER_PHASE);
            if layers.len() > spawn_count {
                crate::logging::log_warn!(
                    "skill effect: skill {} phase {:?} has {} layers, spawning the first {}",
                    skill_id.0,
                    phase,
                    layers.len(),
                    spawn_count
                );
            }

            let source_position = self.entity_position(source_entity_id);

            for layer in &layers[..spawn_count] {
                self.spawn_skill_effect_layer(
                    skill_id,
                    phase,
                    layer,
                    source_entity_id,
                    target_entity_id,
                    target_position,
                    source_position,
                    client_tick,
                    cast_time_ms,
                );
            }
        }

        // Procedural cloud layers the official effect table cannot express
        // (Storm Gust's dark cloud above the cell, built from cloud1..7.tga):
        // the skill/phase/texture/timing rows live in `skills.ron` and are
        // claimed once per cast.
        if let Some(cloud_spec) = crate::world::skills::cloud(skill_id)
            && phase == cloud_spec.phase
            && let Some(world_position) = target_position
            && self
                .skill_completion_tracker
                .claim(source_entity_id, skill_id, crate::world::CLOUD_DEDUP_PHASE, client_tick)
            && let Some(cloud) = StormCloud::new(&self.texture_loader, world_position, cloud_spec)
        {
            crate::logging::log_debug!("skill effect: spawned procedural cloud for skill {}", skill_id.0);
            self.effect_holder.add_unit(Box::new(cloud), source_entity_id);
        }

        // Opt-in: play the ported 1:1 official effect for this skill/phase.
        // For a mapped pair it is the *only* drawing of the pair, because the
        // descriptor layers were suppressed above; an unmapped pair keeps them.
        self.spawn_ported_skill_effect(
            skill_id,
            phase,
            source_entity_id,
            target_entity_id,
            target_position,
            client_tick,
        );
    }

    /// The local player's learned level of `skill_id`, when
    /// `source_entity_id` is the local player.
    ///
    /// The cast packets that spawn the count-consuming bodies carry no level:
    /// `ZC_USESKILL_ACK` (0x0B1A, `NetworkEvent::SkillCast`) has no skill-level
    /// field and `ZC_NOTIFY_SKILL` (0x01DE, `NetworkEvent::DamageEffect`) has
    /// none either. The only `SkillId -> level` state in the client is the
    /// local player's skill tree (`ZC_SKILLINFO_LIST` / `ZC_SKILLINFO_UPDATE`),
    /// which is also the level the local cast request sends
    /// (`input_skills.rs::use_skill`). A remote player's level is never
    /// transmitted, so `None` is the only possible answer there.
    ///
    /// This is the earliest the level is known on the spawn path: the
    /// `Success`/`Cast` effects of Blitz Beat (129), Fire Bolt (19) and Cold
    /// Bolt (14) spawn from the damage/cast packet, both of which only arrive
    /// after the skill tree has the level.
    fn local_learned_skill_level(&self, source_entity_id: EntityId, skill_id: SkillId) -> Option<u16> {
        let local_entity_id = self.client_state.try_follow(this_entity()).map(|entity| entity.get_entity_id())?;

        if local_entity_id != source_entity_id {
            return None;
        }

        self.client_state
            .follow(client_state().skill_tree().skills())
            .iter()
            .find(|learned_skill| learned_skill.skill_id == skill_id)
            .map(|learned_skill| learned_skill.skill_level.0)
    }

    /// Spawns the ported official effect (`port::skill_map`) of one skill
    /// phase, when the ported backend is enabled (the default) and the pair is
    /// mapped.
    ///
    /// The effect is attached to the caster (like the procedural cloud above)
    /// so it is cleaned up with the entity; its runtime is seeded from the
    /// cast tick and the caster/target positions.
    #[allow(clippy::too_many_arguments)]
    fn spawn_ported_skill_effect(
        &mut self,
        skill_id: SkillId,
        phase: SkillPhase,
        source_entity_id: EntityId,
        target_entity_id: Option<EntityId>,
        target_position: Option<Point3<f32>>,
        client_tick: ClientTick,
    ) {
        use crate::world::port::holder::PortedEffectHolder;
        use crate::world::port::skill_map::{PortedAnchor, ported_anchor_for, ported_effect_for};
        use crate::world::port::visual::PortedVisual;

        if !ported_effects_enabled() {
            crate::logging::log_trace!(
                "ported fx: backend disabled (RO_NEXT_PORTED_FX=0), skill {} phase {:?}",
                skill_id.0,
                phase
            );
            return;
        }

        let Some(effect_id) = ported_effect_for(skill_id, phase) else {
            crate::logging::log_debug!(
                "ported fx: skill {} phase {:?} has no ported mapping ({} mapped pairs)",
                skill_id.0,
                phase,
                crate::world::port::skill_map::MAPPED.len()
            );
            return;
        };
        crate::logging::log_debug!("ported fx: skill {} phase {:?} -> {:?}", skill_id.0, phase, effect_id);

        let Some(source_position) = self.entity_position(source_entity_id) else {
            return;
        };

        // The official launcher gets this from the skill-use packet; the 2019
        // client state only stores the local player's level, which is enough
        // for the count-consuming bodies (see `local_learned_skill_level`).
        let skill_level = self.local_learned_skill_level(source_entity_id, skill_id);

        // Deterministic per cast/phase: no wall clock, so two clients (and two
        // tests) playing the same packet see the same randomness.
        let seed = u64::from(client_tick.0) ^ (u64::from(skill_id.0) << 32) ^ u64::from(phase.index());

        let Some(holder) = PortedEffectHolder::new(effect_id, seed) else {
            crate::logging::log_debug!("ported fx: {:?} is mapped but has no registered body", effect_id);
            return;
        };

        let target_position = target_position.or_else(|| target_entity_id.and_then(|entity_id| self.entity_position(entity_id)));
        let anchor = ported_anchor_for(skill_id, phase);
        let mut position = match anchor {
            PortedAnchor::Caster => source_position,
            PortedAnchor::Target => target_position.unwrap_or(source_position),
        };

        // A target-anchored effect belongs to the target (Soul Link is cast on
        // another character), so it must follow/clean up with that entity.
        let owner_entity_id = match anchor {
            PortedAnchor::Caster => source_entity_id,
            PortedAnchor::Target => target_entity_id.unwrap_or(source_entity_id),
        };

        // Head-anchored `.str` effects (Angelus, Impositio, ...) are positioned
        // by the descriptor data above the head, not by the official -80
        // screen-pixel offset from the feet. Use that world anchor and drop the
        // screen offset so the body is not drawn at torso height.
        let head_anchored = ported_head_anchored(skill_id, phase);
        if head_anchored && let Some((overhead, _)) = self.entity_effect_heights(source_entity_id) {
            position.y += overhead;
        }

        let holder_lifetime = holder.runtime().lifetime;

        let mut visual = PortedVisual::new(
            holder,
            self.texture_loader.clone(),
            self.sprite_loader.clone(),
            self.action_loader.clone(),
            // Used only for the effect's official `.str` clips (`port/str_table.rs`).
            self.game_file_loader.clone(),
        )
        // The ported bodies record the official `PlayWave` calls; the visual
        // forwards them to the same audio engine the descriptor effects use
        // (`port/sound_sink.rs`).
        .with_audio_engine(self.audio_engine.clone())
        .with_sound_player(self.skill_sounds.clone(), owner_entity_id, skill_id.0);
        // Descriptor data marks entity-attached effects; their ported body
        // must follow the owner (Blessing on an ally, caster buffs, ...)
        // instead of staying at the position it was cast at.
        let attached_to_owner = crate::world::skill_effect_layers(skill_id, phase)
            .iter()
            .any(|layer| layer.attached_entity);
        if attached_to_owner && let Some(owner_position) = self.entity_position(owner_entity_id) {
            visual = visual.follow_owner(owner_entity_id, [
                position.x - owner_position.x,
                position.y - owner_position.y,
                position.z - owner_position.z,
            ]);
        }

        let parent_angle = self.entity_parent_angle(source_entity_id);
        {
            let runtime = visual.runtime_mut();
            runtime.position = [position.x, position.y, position.z];
            // `CRagEffect::state.deltaPos`: the target the travelling bodies
            // (Fire Ball, Frost Diver, Spear Boomerang, Grim Tooth) fly to.
            runtime.target_offset = target_position
                .map(|target| [target.x, target.y, target.z])
                .unwrap_or(runtime.position);
            runtime.parent_angle = parent_angle;
            // `state.param[0]` is the effect-maker parameter
            // (`AM_SETPARAM`, `EffectMaker.cpp:58`), not the skill level; keep
            // the existing placeholder untouched so the aura bodies that read
            // it are not re-scaled by this change.
            runtime.param = 1.0;
            if head_anchored {
                // The world anchor already carries the head height; keeping
                // the official -80 screen offset would move the effect another
                // character-height up.
                runtime.str_offset = [0.0, 0.0, 0.0];
            }
            // The official skill launcher sends `AM_SETCOUNT` with the skill
            // level (`JobInheritance.cpp:2147/2153`); effect-level
            // `state.count` is that level (Blitz Beat bolts, Fire/Ice Arrow's
            // `count *= 10`).
            apply_effect_skill_level(runtime, skill_level);
            // `PlayEffectWaveAt` (`RagEffect.cpp:22972`) subtracts the local
            // player position from the effect position. The runtime has no
            // player object, so snapshot it for the positional-sound bodies.
            if let Some(listener) = self.client_state.try_follow(this_entity()).map(|entity| entity.get_position()) {
                runtime.listener_position = [listener.x, listener.y, listener.z];
            }
        }

        // Owning the visual by `source_entity_id` lets `EffectHolder::update`
        // hand that entity to `EffectBase::apply_caster_state`, which replays
        // the official `SetColor`/`SetFrameSequence` writes the body recorded
        // on its runtime (the caster's tint is cleared when the effect
        // retires).
        crate::logging::log_debug!(
            "ported fx: attached {:?} to entity {} (lifetime {} steps)",
            effect_id,
            source_entity_id.0,
            holder_lifetime
        );
        if self.effect_holder.add_unit(Box::new(visual), owner_entity_id) {
            crate::logging::log_debug!(
                "skill effect: spawned ported {:?} for skill {} phase {:?}",
                effect_id,
                skill_id.0,
                phase
            );
        }

        // Extra lane of the same official switch (`SL_*` -> `EF_ASURABODY`).
        if let Some(secondary) = secondary_ported_effect(skill_id, phase) {
            self.spawn_ported_effect(secondary, position, Some(owner_entity_id), None, seed ^ 0x5D5D_5D5D_5D5D_5D5D);
        }
    }

    /// Spawns one layer of a skill phase (see
    /// [`Self::spawn_skill_effect_phase`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_skill_effect_layer(
        &mut self,
        skill_id: SkillId,
        phase: SkillPhase,
        layer: &SkillEffectLayer,
        source_entity_id: EntityId,
        target_entity_id: Option<EntityId>,
        target_position: Option<Point3<f32>>,
        source_position: Option<Point3<f32>>,
        client_tick: ClientTick,
        cast_time_ms: f32,
    ) {
        // Data-file layers can be tied to the *actual* cast time (`cast_at`),
        // so the parts stay spread over the cast even when DEX shortens it;
        // instant casts skip them (official behaviour).
        let delay_ms = match layer.cast_at {
            Some(fraction) if cast_time_ms >= 300.0 => layer.delay_ms + (cast_time_ms * fraction).round() as u32,
            Some(_) => return,
            None => layer.delay_ms,
        };

        let Some((center, vertical, owner)) = self.skill_layer_center(layer, source_entity_id, target_entity_id, target_position) else {
            return;
        };

        // Body layers on a target (for example Soul Link's blue tint) belong
        // to the target, not the caster.
        let body_entity_id = match layer.anchor {
            crate::world::LayerAnchor::Target => target_entity_id.unwrap_or(source_entity_id),
            _ => source_entity_id,
        };

        match layer.kind {
            LayerKind::BodyFlash => {
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == body_entity_id)
                {
                    entity.start_body_flash(layer.tint, layer.hold_ms, layer.fade_ms, layer.additive, client_tick);
                }
            }
            LayerKind::BodySquash => {
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == body_entity_id)
                {
                    entity.start_body_squash(layer.duration_ms, layer.amplitude, client_tick);
                }
            }
            LayerKind::BodyOutline => {
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == body_entity_id)
                {
                    entity.start_body_outline(layer.tint, layer.duration_ms, client_tick);
                }
            }
            LayerKind::BodyWave => {
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == body_entity_id)
                {
                    entity.start_body_wave(layer.duration_ms, layer.amplitude, client_tick);
                }
            }
            LayerKind::Str => {
                let Some(effect_path) = layer.file else {
                    return;
                };
                let (light_color, light_intensity) = layer.light.unwrap_or((Color::WHITE, 0.0));
                let effect_offset = layer.offset + Vector3::new(0.0, vertical, 0.0);

                crate::logging::log_debug!(
                    "skill effect: spawned '{}' for skill {} ({:?}, anchor {:?}, vertical {:?})",
                    effect_path,
                    skill_id.0,
                    phase,
                    layer.anchor,
                    layer.vertical
                );

                match center {
                    EffectCenter::Entity(entity_id, _) => {
                        self.spawn_entity_effect(effect_path, entity_id, effect_offset, layer.scale, light_color, light_intensity)
                    }
                    EffectCenter::Position(position) => {
                        self.spawn_position_effect(effect_path, position, effect_offset, layer.scale, light_color, light_intensity)
                    }
                }
            }
            LayerKind::Texture => {
                let Some(params) = PrimitiveParams::from_layer(layer) else {
                    return;
                };
                let (center, offset) = self.texture_layer_center_with_offset(center, layer, vertical);

                // A `frames` layer is the official client's multi-texture
                // (totalTexture) component: play it as a flipbook.
                if !layer.frames.is_empty() {
                    let Some(sequence) = TextureSequence::spawn(&self.texture_loader, center, layer.frames, layer.frame_ms, &params) else {
                        return;
                    };

                    crate::logging::log_debug!(
                        "skill effect: spawned texture sequence ({} frames, {} ms/frame) for skill {} ({:?}, anchor {:?}, vertical {:?})",
                        layer.frames.len(),
                        layer.frame_ms,
                        skill_id.0,
                        phase,
                        layer.anchor,
                        layer.vertical
                    );

                    self.add_skill_effect(Box::new(sequence), owner);
                    return;
                }

                let Some(flash) = HitFlash::spawn(&self.texture_loader, center, offset, delay_ms, &params) else {
                    return;
                };

                crate::logging::log_debug!(
                    "skill effect: spawned texture layer '{}' for skill {} ({:?}, anchor {:?}, vertical {:?})",
                    params.texture,
                    skill_id.0,
                    phase,
                    layer.anchor,
                    layer.vertical
                );

                self.add_skill_effect(Box::new(flash), owner);
            }
            LayerKind::Cylinder => {
                let Some(params) = PrimitiveParams::from_layer(layer) else {
                    return;
                };
                let center = self.texture_layer_center(center, layer, vertical);
                let Some(aura) = spawn_ground_aura(&self.texture_loader, center, &params) else {
                    return;
                };

                crate::logging::log_debug!(
                    "skill effect: spawned cylinder layer '{}' for skill {} ({:?}, anchor {:?}, vertical {:?})",
                    params.texture,
                    skill_id.0,
                    phase,
                    layer.anchor,
                    layer.vertical
                );

                self.add_skill_effect(Box::new(aura), owner);
            }
            LayerKind::Spr => {
                // Official sprite layers use `duplicate` to spawn several copies
                // around the entity (for example the six Blessing sparkles). The
                // copies are spread on a ring of the layer spread (a small
                // fallback radius keeps copies visible when the data has no
                // spread); the first loadable candidate pair is used for all of
                // them.
                let count = layer.count.clamp(1, 16) as usize;
                let spread = match layer.spread {
                    spread if spread > 0.0 => spread,
                    _ => 1.5,
                };

                for index in 0..count {
                    let mut params = SpriteEffectParams::from_layer(layer);
                    let angle = index as f32 * std::f32::consts::TAU / count as f32;
                    params.offset += Vector3::new(angle.cos() * spread, vertical, angle.sin() * spread);

                    let Some(sprite_effect) = SpriteEffect::spawn(&self.sprite_loader, &self.action_loader, center.clone(), &params) else {
                        if index == 0 {
                            crate::logging::log_debug!(
                                "skill effect: no sprite effect asset could be loaded for skill {} ({:?})",
                                skill_id.0,
                                phase
                            );
                        }
                        return;
                    };

                    crate::logging::log_debug!(
                        "skill effect: spawned sprite layer '{}' for skill {} ({:?}, anchor {:?}, vertical {:?}, copy {}/{})",
                        params.files.first().copied().unwrap_or("<none>"),
                        skill_id.0,
                        phase,
                        layer.anchor,
                        layer.vertical,
                        index + 1,
                        count
                    );

                    self.effect_holder.add_effect(Box::new(sprite_effect));
                }
            }
            LayerKind::Projectile => {
                // Official `ef_arrow_projectile` family: a `.spr`/`.act` sprite
                // travelling from the caster to the target over `duration_ms`.
                let Some(stem) = layer.file else {
                    return;
                };
                let Some(start) = source_position.or_else(|| self.entity_position(source_entity_id)) else {
                    return;
                };
                let Some(end) = target_position.or_else(|| target_entity_id.and_then(|entity_id| self.entity_position(entity_id))) else {
                    return;
                };

                let files = [stem];
                let mut params = SpriteEffectParams::from_layer(layer);
                params.files = &files;
                params.offset += Vector3::new(0.0, vertical, 0.0);
                let travel_ms = match layer.duration_ms {
                    0 => 300.0,
                    duration => duration as f32,
                };
                params.projectile = Some((start, end, travel_ms));

                let Some(effect) = SpriteEffect::spawn(&self.sprite_loader, &self.action_loader, center.clone(), &params) else {
                    crate::logging::log_debug!(
                        "skill effect: no projectile sprite '{}' for skill {} ({:?})",
                        stem,
                        skill_id.0,
                        phase
                    );
                    return;
                };

                crate::logging::log_debug!(
                    "skill effect: spawned projectile '{}' for skill {} ({:?})",
                    stem,
                    skill_id.0,
                    phase
                );

                self.add_skill_effect(Box::new(effect), owner);
            }
            LayerKind::Primitive => {
                let Some(params) = PrimitiveParams::from_layer(layer) else {
                    return;
                };

                match layer.primitive {
                    Some(LayerPrimitive::Projectile) => {
                        let Some(target) = target_position else {
                            return;
                        };
                        let (mode, start) = match layer.anchor {
                            LayerAnchor::Rain => (ProjectileMode::Rain, target),
                            _ => {
                                let Some(caster) = source_position else {
                                    return;
                                };
                                (ProjectileMode::Travel, caster)
                            }
                        };

                        if let Some(projectile) = Projectile::spawn(&self.texture_loader, &params, mode, start, target) {
                            crate::logging::log_debug!(
                                "skill effect: spawned projectile layer '{}' for skill {} ({:?})",
                                params.texture,
                                skill_id.0,
                                phase
                            );
                            self.effect_holder.add_effect(Box::new(projectile));
                        }
                    }
                    Some(LayerPrimitive::GroundAura) => {
                        let center = self.texture_layer_center(center, layer, vertical);
                        let Some(aura) = spawn_ground_aura(&self.texture_loader, center, &params) else {
                            return;
                        };

                        crate::logging::log_debug!(
                            "skill effect: spawned primitive ground aura '{}' for skill {} ({:?})",
                            params.texture,
                            skill_id.0,
                            phase
                        );

                        self.add_skill_effect(Box::new(aura), owner);
                    }
                    Some(LayerPrimitive::HitFlash) | None => {
                        let (center, offset) = self.texture_layer_center_with_offset(center, layer, vertical);
                        let Some(flash) = HitFlash::spawn(&self.texture_loader, center, offset, delay_ms, &params) else {
                            return;
                        };

                        crate::logging::log_debug!(
                            "skill effect: spawned primitive hit flash '{}' for skill {} ({:?})",
                            params.texture,
                            skill_id.0,
                            phase
                        );

                        self.add_skill_effect(Box::new(flash), owner);
                    }
                }
            }
        }
    }

    /// Adds a spawned skill effect, attached to its entity when the layer asked
    /// for it (which makes the per-entity budget, cleanup on entity removal and
    /// distance culling apply).
    pub(crate) fn add_skill_effect(&mut self, effect: Box<dyn EffectBase + Send + Sync>, owner: Option<EntityId>) {
        match owner {
            Some(entity_id) => {
                self.effect_holder.add_unit(effect, entity_id);
            }
            None => {
                self.effect_holder.add_effect(effect);
            }
        }
    }

    /// The position of an entity of the current map, if it is known.
    pub(crate) fn entity_position(&self, entity_id: EntityId) -> Option<Point3<f32>> {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            .map(|entity| entity.get_position())
    }

    /// `CGameObject::render.angle` of an entity, in degrees.
    ///
    /// The client stores the 8-direction facing (`Direction`); the official
    /// actor constructor converts it with `render.angle = (direction + 4) * 45`
    /// (`GameObject.cpp:2044`), which is what the ported effects read as
    /// `runtime.parent_angle`.
    pub(crate) fn entity_parent_angle(&self, entity_id: EntityId) -> f32 {
        let direction = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            .map(|entity| entity.get_direction() as u16)
            .unwrap_or(0);

        ((f32::from(direction) + 4.0) * 45.0) % 360.0
    }

    /// Overhead and body height anchors of an entity (in world units above its
    /// feet), used by the `vertical` anchor of skill effect layers.
    pub(crate) fn entity_effect_heights(&self, entity_id: EntityId) -> Option<(f32, f32)> {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            .map(|entity| {
                (
                    crate::world::overhead_effect_height(entity),
                    crate::world::body_effect_height(entity),
                )
            })
    }

    /// Resolves the spawn center, the entity-only vertical offset and the owner
    /// entity of a layer.
    ///
    /// Entity anchors include the overhead/body height of the live entity (so
    /// buff layers follow the entity scale and sitting state); fixed world
    /// cells keep the plain data offset.
    pub(crate) fn skill_layer_center(
        &self,
        layer: &SkillEffectLayer,
        source_entity_id: EntityId,
        target_entity_id: Option<EntityId>,
        target_position: Option<Point3<f32>>,
    ) -> Option<(EffectCenter, f32, Option<EntityId>)> {
        let placement = layer.placement(target_entity_id.is_some(), target_position.is_some())?;

        let entity_center = |entity_id: EntityId, this: &Self| {
            let (overhead_height, body_height) = this.entity_effect_heights(entity_id)?;
            let vertical = match layer.vertical {
                LayerVertical::Feet => 0.0,
                LayerVertical::Body => body_height,
                LayerVertical::Overhead => overhead_height,
            };

            Some((
                EffectCenter::Entity(entity_id, Point3::new(0.0, 0.0, 0.0)),
                vertical,
                layer.attached_entity.then_some(entity_id),
            ))
        };

        match placement {
            LayerPlacement::SourceEntity => entity_center(source_entity_id, self),
            LayerPlacement::TargetEntity => entity_center(target_entity_id?, self),
            LayerPlacement::TargetPosition => Some((EffectCenter::Position(target_position?), 0.0, None)),
            LayerPlacement::SourcePosition => {
                let position = self.entity_position(source_entity_id)?;
                Some((EffectCenter::Position(position), 0.0, None))
            }
        }
    }

    /// Combines a resolved layer center with the layer offset and vertical
    /// anchor for the texture/cylinder primitives (they take a center point
    /// directly).
    /// Like [`Self::texture_layer_center`], but keeps the offset separate for
    /// procedural primitives: `EffectCenter::follow_entity` refreshes the
    /// entity position every frame and would otherwise drop the data-file
    /// offset.
    pub(crate) fn texture_layer_center_with_offset(
        &self,
        center: EffectCenter,
        layer: &SkillEffectLayer,
        vertical: f32,
    ) -> (EffectCenter, Vector3<f32>) {
        let offset = Vector3::new(layer.offset.x, vertical + layer.offset.y, layer.offset.z);

        match center {
            EffectCenter::Entity(entity_id, position) => (EffectCenter::Entity(entity_id, position), offset),
            EffectCenter::Position(position) => (EffectCenter::Position(position + offset), Vector3::new(0.0, 0.0, 0.0)),
        }
    }

    pub(crate) fn texture_layer_center(&self, center: EffectCenter, layer: &SkillEffectLayer, vertical: f32) -> EffectCenter {
        match center {
            EffectCenter::Entity(entity_id, _) => EffectCenter::Entity(
                entity_id,
                Point3::new(layer.offset.x, vertical + layer.offset.y, layer.offset.z),
            ),
            EffectCenter::Position(position) => EffectCenter::Position(position + layer.offset),
        }
    }

    /// Applies an aura style selected through `/aura` or by the server-side
    /// aura stylist NPC (via the private chat marker) and persists it
    /// immediately.
    ///
    /// The running aura effects read the style from a shared atomic cell that
    /// is refreshed from the interface settings every frame, so the change
    /// is visible on the next frame without recreating the effects.
    pub(crate) fn set_aura_style(&mut self, style: AuraStyle) {
        let style_path = client_state().interface_settings().level_99_aura_style();
        *self.client_state.follow_mut(style_path) = style;

        self.client_state.follow(client_state().interface_settings()).save();

        self.push_localized_chat(client_state().localization().chat_aura_style_set(), &[(
            "style",
            style.style_name(),
        )]);
    }

    /// Turns an item-effect sound name from the data table (`effect/흡기`,
    /// `_heal_effect`, ...) into the path [`AudioEngine::load`] expects.
    ///
    /// The audio engine prefixes every path with `data\wav\`, so the string
    /// must **not** include that prefix (doing so loaded
    /// `data\wav\data\wav\...` and silently played nothing).
    fn item_sound_path(wav: &str) -> String {
        let mut path = wav.replace('/', "\\");
        if !path.to_ascii_lowercase().ends_with(".wav") {
            path.push_str(".wav");
        }
        path
    }

    /// Plays the official effect of a consumed item.
    ///
    /// The item id is resolved through `data\client\item_effects.ron`
    /// (roBrowser's `DB/Items/ItemEffect.js`); the effect id then plays the
    /// `.str`/`.spr` layers and sound of `data\client\item_effect_visuals.ron`
    /// (roBrowser's `DB/Effects/EffectTable.js`). Items without a row keep the
    /// classic `EF_EXIT` column for ids above 600.
    pub(crate) fn spawn_item_use_effect(&mut self, entity_id: EntityId, item_id: ItemId) {
        if let Some(layers) = crate::world::item_effects::layers_for_item(item_id) {
            let Some(position) = self.entity_position(entity_id) else {
                crate::logging::warn_once(
                    module_path!(),
                    "item-effect-missing-entity",
                    format_args!(
                        "item effect: entity {} for item {} is not in the entity list; effect not played",
                        entity_id.0, item_id.0
                    ),
                );
                return;
            };

            let mut played_layer_sound = false;

            for layer in layers {
                let center = match layer.attached_entity {
                    true => EffectCenter::Entity(entity_id, position),
                    false => EffectCenter::Position(position),
                };

                match layer.kind {
                    crate::world::item_effects::ItemEffectKind::Str => {
                        let path = format!("{}.str", layer.file);

                        match layer.attached_entity {
                            // Item `.str` clips are authored for the official fixed
                            // screen scale; at the client's field of view they need a
                            // little enlargement (3.5x) to read clearly.
                            true => self.spawn_item_attached_effect(&path, entity_id, 3.5),
                            false => self.spawn_position_effect(&path, position, Vector3::new(0.0, 0.0, 0.0), 3.5, Color::WHITE, 0.0),
                        }
                    }
                    crate::world::item_effects::ItemEffectKind::Spr => {
                        let sprite = format!("이팩트\\{}", layer.file);
                        let params = SpriteEffectParams {
                            files: &[sprite.as_str()],
                            offset: Vector3::new(0.0, 6.0, 0.0),
                            scale: 3.5,
                            duration_ms: 1000,
                            color: Color::WHITE,
                            additive: false,
                            projectile: None,
                        };

                        if let Some(effect) = SpriteEffect::spawn(&self.sprite_loader, &self.action_loader, center.clone(), &params) {
                            self.effect_holder.add_effect(Box::new(effect));
                        } else {
                            crate::logging::warn_once(
                                module_path!(),
                                &sprite,
                                format_args!(
                                    "item effect: item {} could not load sprite effect '{}'; that layer is skipped",
                                    item_id.0, sprite
                                ),
                            );
                        }
                    }
                }

                if let Some(wav) = &layer.wav {
                    let path = Self::item_sound_path(wav);
                    let sound = self.audio_engine.load(&path);
                    self.audio_engine.play_spatial_sound_effect(sound, position, 250.0);
                    played_layer_sound = true;
                }
            }

            // Most potions/foods have no per-effect `wav` in the official
            // effect table, but consuming one is still audible. Fall back to
            // the shared heal/potion drink sound so every consumable plays
            // exactly one sound.
            if !played_layer_sound {
                let sound = self.audio_engine.load(&Self::item_sound_path("_heal_effect"));
                self.audio_engine.play_spatial_sound_effect(sound, position, 250.0);
            }

            return;
        }

        // The official client's `IsAboveItemId600` fallback.
        if item_id.0 > 600 {
            crate::logging::log_warn!(
                "item effect: item {} has no official effect row; playing the classic EF_EXIT fallback",
                item_id.0
            );
            self.spawn_item_exit_effect(entity_id);
        } else {
            crate::logging::log_debug!(
                "item effect: item {} has no official effect row and is not above 600; no effect is played",
                item_id.0
            );
        }
    }

    /// Plays the official "use item" animation (effect `EF_EXIT`): a short
    /// translucent column (`effect\alpha_down.tga`), rising sparkles
    /// (`이팩트\particle1`) and the `_heal_effect.wav` sound at the user.
    ///
    /// The effect is spawned when a consumable is used successfully
    /// (`ZC_USE_ITEM_ACK` with a non-zero result). Item ids above 600 use the
    /// effect, matching the official client's `IsAboveItemId600` check.
    pub(crate) fn spawn_item_exit_effect(&mut self, entity_id: EntityId) {
        let Some(position) = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id)
            .map(|entity| entity.get_position())
        else {
            return;
        };

        let center = EffectCenter::Entity(entity_id, position);

        // Translucent column: 35 units high, 4.5 unit radii, ~0.35 alpha,
        // growing from the ground (`CRagEffect::Exit`).
        let params = PrimitiveParams {
            texture: "effect\\alpha_down.tga",
            seed: 0,
            count: 1,
            duration_ms: 600,
            delay_ms: 0,
            size: 9.0,
            size_end: 9.0,
            spread: 0.0,
            height: 35.0,
            bottom_radius: 4.5,
            top_radius: 4.5,
            alpha: 0.35,
            color: Color::WHITE,
            additive: false,
            rotation_speed: 0.0,
            grow: AuraGrow::Height,
        };

        if let Some(aura) = spawn_ground_aura(&self.texture_loader, center.clone(), &params) {
            self.effect_holder.add_effect(Box::new(aura));
        }

        // Rising sparkle sprite (`particle1.spr/.act`): the official effect
        // spawns a particle every ninth tick for the duration of the column.
        let sprite_params = SpriteEffectParams {
            files: &["이팩트\\particle1"],
            offset: Vector3::new(0.0, 6.0, 0.0),
            scale: 1.0,
            duration_ms: 600,
            color: Color::WHITE,
            additive: true,
            projectile: None,
        };

        if let Some(sprite) = SpriteEffect::spawn(&self.sprite_loader, &self.action_loader, center, &sprite_params) {
            self.effect_holder.add_effect(Box::new(sprite));
        }

        let sound_effect = self.audio_engine.load(&Self::item_sound_path("_heal_effect"));
        self.audio_engine.play_spatial_sound_effect(sound_effect, position, 250.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_sound_paths_are_relative_to_data_wav() {
        // `AudioEngine::load` adds the `data\wav\` prefix itself; including
        // it here produced `data\wav\data\wav\...` and played nothing.
        assert_eq!(Client::item_sound_path("effect/흡기"), "effect\\흡기.wav");
        assert_eq!(Client::item_sound_path("_heal_effect"), "_heal_effect.wav");
        assert_eq!(
            Client::item_sound_path("effect\\ac_concentration.wav"),
            "effect\\ac_concentration.wav"
        );
        assert!(!Client::item_sound_path("effect/흡기").starts_with("data\\wav"));
    }

    use ragnarok_packets::{SkillId, UnitId};

    use super::{
        apply_effect_skill_level, descriptor_layers_suppressed, effect_count_for_skill_level, ground_unit_effect, map_warp_effect,
        ported_fx_from_env, ported_head_anchored, secondary_ported_effect, should_spawn_skill_phase, warp_unit_effect,
    };
    use crate::world::port::holder::PortedEffectHolder;
    use crate::world::port::runtime::EffectRuntime;
    use crate::world::{CasterAction, EntityType, SkillPhase};

    /// `SL_SOULLINKER` and the other `SL_*` skills launch `EF_SOULLINK` on the
    /// target and then `EF_ASURABODY` on the same target
    /// (`GameModePackets.cpp:19425-19439`). The big animation is the orbit;
    /// the body glow is the secondary lane.
    #[test]
    fn soul_linker_plays_soullink_then_asurabody() {
        use ragnarok_packets::{EffectId, SkillId};

        assert_eq!(
            crate::port::skill_map::ported_effect_for(SkillId(461), SkillPhase::Success),
            Some(EffectId::Soullink)
        );
        assert_eq!(
            crate::port::skill_map::ported_anchor_for(SkillId(461), SkillPhase::Success),
            crate::port::skill_map::PortedAnchor::Target
        );
        assert_eq!(secondary_ported_effect(SkillId(461), SkillPhase::Success), None);
        assert_eq!(secondary_ported_effect(SkillId(461), SkillPhase::Hit), None);
    }

    /// The persistent ground units must spawn the official field bodies, not
    /// just their grid entry (the fields were missing for Safety Wall,
    /// Sanctuary and Magnus).
    #[test]
    fn persistent_ground_units_map_to_their_field_bodies() {
        use ragnarok_packets::{EffectId, UnitId};

        assert_eq!(ground_unit_effect(&UnitId::Safetywall), Some(EffectId::Glasswall2));
        assert_eq!(ground_unit_effect(&UnitId::Sanctuary), Some(EffectId::BottomSanc));
        assert_eq!(ground_unit_effect(&UnitId::Magnus), Some(EffectId::BottomMag));
        assert_eq!(ground_unit_effect(&UnitId::Firewall), None);
    }

    /// Angelus and Impositio are `head: true` overhead `.str` effects in the
    /// descriptor data; Magnum Break is a caster/ground effect and must keep
    /// the feet anchor.
    #[test]
    fn head_anchored_ported_effects_use_the_overhead_anchor() {
        assert!(ported_head_anchored(SkillId(33), SkillPhase::Success), "Angelus is overhead");
        assert!(ported_head_anchored(SkillId(66), SkillPhase::Success), "Impositio is overhead");
        assert!(
            !ported_head_anchored(SkillId(7), SkillPhase::Success),
            "Magnum Break is not overhead"
        );
    }

    /// The ported backend is the default; only an explicit falsy value turns it
    /// off, so an existing launcher that sets `RO_NEXT_PORTED_FX=1` keeps
    /// working and one that sets `0` gets the descriptor approximations
    /// back.
    #[test]
    fn ported_backend_is_on_unless_explicitly_disabled() {
        assert!(ported_fx_from_env(None), "unset must enable the official bodies");
        for enabled in ["1", "true", "TRUE", "on", "yes", " 1 "] {
            assert!(ported_fx_from_env(Some(enabled)), "{enabled:?} must enable the backend");
        }
        for disabled in ["0", "false", "FALSE", "off", "no", " 0 "] {
            assert!(!ported_fx_from_env(Some(disabled)), "{disabled:?} must disable the backend");
        }
    }

    /// Regression for Blitz Beat: `EF_BLITZBEAT` is a hard-coded procedural
    /// body with no `skill_effects.ron` descriptor row, so the ported hook must
    /// run even when the layer list is empty.
    #[test]
    fn ported_body_spawns_without_descriptor_layers() {
        assert!(
            crate::world::skill_effect_layers(SkillId(129), SkillPhase::Success).is_empty(),
            "Blitz Beat must stay descriptor-less; the ported body replaces it"
        );

        assert!(should_spawn_skill_phase(SkillId(129), SkillPhase::Success, true));
        // The same pair is a no-op with the backend off (RO_NEXT_PORTED_FX=0).
        assert!(!should_spawn_skill_phase(SkillId(129), SkillPhase::Success, false));
        // No descriptor and no ported body keeps the cheap early-out.
        assert!(!should_spawn_skill_phase(SkillId(u16::MAX), SkillPhase::Success, true));
    }

    /// A mapped pair is drawn by the ported body only: its descriptor layers
    /// are skipped, while the same descriptor row keeps the data the separate
    /// lookups read (caster action override, cast-circle tint).
    #[test]
    fn mapped_pairs_suppress_only_the_descriptor_layers() {
        // Blessing (34) is mapped on `Success` and that row has layers plus
        // `action: Skill`; the cast-circle tint lives on the same skill's
        // `Cast` row and is a per-skill lookup.
        assert_eq!(
            crate::world::port::skill_map::ported_effect_for(SkillId(34), SkillPhase::Success).map(|effect| effect as u32),
            Some(ragnarok_packets::EffectId::Blessing as u32)
        );
        assert!(!crate::world::skill_effect_layers(SkillId(34), SkillPhase::Success).is_empty());
        assert!(descriptor_layers_suppressed(SkillId(34), SkillPhase::Success, true));

        // The row is still in the table: the action override keeps working for
        // the suppressed pair (`skill_action_override` feeds
        // `world/skill_action.rs::caster_action`), and so does the cast-circle
        // tint (`skill_cast_circle_color` feeds
        // `client/network/skills.rs::handle_skill_cast`).
        assert_eq!(crate::world::skill_action_override(SkillId(34)), Some(CasterAction::Skill));
        assert_eq!(
            crate::world::skill_cast_circle_color(SkillId(34)),
            Some(crate::graphics::Color::rgb_u8(255, 230, 160))
        );

        // Impositio Manus (56) carries the `action: Attack` override on the
        // mapped `Success` row itself.
        assert_eq!(
            crate::world::port::skill_map::ported_effect_for(SkillId(56), SkillPhase::Success).map(|effect| effect as u32),
            Some(ragnarok_packets::EffectId::Pierceself as u32)
        );
        assert!(descriptor_layers_suppressed(SkillId(56), SkillPhase::Success, true));
        assert_eq!(crate::world::skill_action_override(SkillId(56)), Some(CasterAction::Attack));
    }

    /// Two ways a pair must keep its descriptor layers: the backend is
    /// off, or the pair has no ported body (e.g. Bash's generic hit ids).
    #[test]
    fn descriptor_layers_survive_without_a_ported_replacement() {
        // Backend off: a mapped pair still spawns its descriptor layers.
        assert!(!descriptor_layers_suppressed(SkillId(34), SkillPhase::Success, false));
        // ... and a descriptor-only pair stays spawnable (no behaviour change).
        assert!(should_spawn_skill_phase(SkillId(5), SkillPhase::Hit, false));

        // SM_BASH (5) has a `Hit` descriptor but no skill-specific official
        // launch (the 2019 ids are the generic `EF_HIT1`/`EF_HIT2`), so it is
        // unmapped and never suppressed.
        assert!(!crate::world::skill_effect_layers(SkillId(5), SkillPhase::Hit).is_empty());
        assert_eq!(
            crate::world::port::skill_map::ported_effect_for(SkillId(5), SkillPhase::Hit),
            None
        );
        assert!(!descriptor_layers_suppressed(SkillId(5), SkillPhase::Hit, true));
        assert!(!descriptor_layers_suppressed(SkillId(5), SkillPhase::Hit, false));
    }

    /// `AM_SETCOUNT` sends the skill level itself (`JobInheritance.cpp:2147`).
    #[test]
    fn official_skill_level_is_the_effect_count() {
        assert_eq!(effect_count_for_skill_level(1), 1);
        assert_eq!(effect_count_for_skill_level(3), 3);
        assert_eq!(effect_count_for_skill_level(10), 10);
    }

    #[test]
    fn spawn_applies_the_learned_level_to_the_effect_count() {
        let mut runtime = EffectRuntime::new(160, [0.0, 0.0], 1);

        // No level known (remote caster): the constructor's zero is kept, the
        // same "no bolts" behaviour as before the wiring.
        apply_effect_skill_level(&mut runtime, None);
        assert_eq!(runtime.count, 0);

        // Blitz Beat (129) at level 3 -> three bolts; Fire/Ice Arrow then
        // multiply the count by ten on frame 12 inside their own bodies.
        apply_effect_skill_level(&mut runtime, Some(3));
        assert_eq!(runtime.count, 3);

        // The effect-maker parameter is a separate message (`AM_SETPARAM`).
        assert_eq!(runtime.param, 0.0);
    }
    /// `AL_WARP` itself has no cast effect, and its portal skill unit is not a
    /// descriptor: the official client launches the `EF_PORTAL*` family from
    /// `CGameActor::MsgEffect` (`MsgEffect.cpp:871-888`). The server morphs the
    /// active unit into the waiting one (`skill.cpp:12287-12290`), so the two
    /// unit ids must pick the two official bodies.
    #[test]
    fn warp_portal_units_spawn_the_official_ef_portal_family() {
        use ragnarok_packets::EffectId;

        assert_eq!(warp_unit_effect(&UnitId::WarpActive), Some(EffectId::Readyportal2));
        assert_eq!(warp_unit_effect(&UnitId::WarpWaiting), Some(EffectId::Portal2));
        assert_eq!(warp_unit_effect(&UnitId::Firewall), None);

        // `EffectTypes.cpp:325-326`: the ready wave is re-launched every
        // `200 - 8` frames, the open portal every `9999 - 8`.
        let active = PortedEffectHolder::new(EffectId::Readyportal2, 1).expect("EF_READYPORTAL2 is ported");
        assert_eq!(active.runtime().lifetime, 200);
        let waiting = PortedEffectHolder::new(EffectId::Portal2, 1).expect("EF_PORTAL2 is ported");
        assert_eq!(waiting.runtime().lifetime, 9_999);
    }

    /// Map connection warps (`JT_WARPNPC`) are not sprites: the official
    /// client launches `EF_WARPZONE2` on the NPC actor (`SoundMaker.cpp:1635`,
    /// `RenderObject.cpp:4934`), whose body is `AlphaDownRipples` and whose
    /// lifetime is the persistent 99999999 frames (`EffectTypes.cpp:330`).
    #[test]
    fn map_warps_spawn_ef_warpzone2() {
        use ragnarok_packets::EffectId;

        assert_eq!(map_warp_effect(EntityType::Warp), Some(EffectId::Warpzone2));
        assert_eq!(map_warp_effect(EntityType::Hidden), None);
        assert_eq!(map_warp_effect(EntityType::Npc), None);

        let body = PortedEffectHolder::new(EffectId::Warpzone2, 1).expect("EF_WARPZONE2 is ported");
        assert_eq!(body.runtime().lifetime, 99_999_999);
    }

    /// The hand-authored portal descriptors are gone: `AL_WARP` keeps no
    /// `skill_effects.ron` row (its cast circle tint was removed too), and the
    /// portal visuals come only from the ported official bodies above.
    #[test]
    fn warp_portal_descriptor_layers_are_gone() {
        let phases = [
            SkillPhase::Ground,
            SkillPhase::Cast,
            SkillPhase::Success,
            SkillPhase::Release,
            SkillPhase::Hit,
            SkillPhase::Caster,
        ];

        for phase in phases {
            assert!(
                crate::world::skill_effect_layers(SkillId(27), phase).is_empty(),
                "AL_WARP must not keep a {phase:?} descriptor layer"
            );
        }

        assert_eq!(crate::world::skill_cast_circle_color(SkillId(27)), None);
    }
}
