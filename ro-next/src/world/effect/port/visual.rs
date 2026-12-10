//! Client-facing adapter for the official-effect port.
//!
//! [`PortedEffectHolder`] deliberately separates the simulation (the exact
//! 16 ms clock and the primitive state machines) from the client's effect list:
//! it is not an [`EffectBase`]. `PortedVisual` is the bridge. It owns one
//! holder, steps it with the wall-clock delta the client passes to every
//! effect, and forwards rendering to `holder.render`.
//!
//! Rendering support is what the holder implements: the
//! `PP_2DTEXTURE`/`PP_2DFLASH` screen quads anchored to the effect's world
//! position, the world-space quads of `PP_3DTEXTURE` (15) and
//! `PP_3DCROSSTEXTURE` (16) built by [`super::render3d`], the
//! `RenderSegmentSprites2` sprite pass of [`super::sprite_pass`] for the
//! `.spr` particle families, and the slot/record primitives of
//! [`super::render_slots`] (rings, cylinders, columns, fans, halo, wind, arc
//! walls and the `TexturedAura` glow of prim 82) as additive triangle lists,
//! and the effect's `.str` clip layers of [`super::str_render`]. The remaining
//! primitive families (`PP_3DSPHERE`, the arc/sweep families and the effect
//! ids whose `Render*` member is not ported yet) are skipped rather than
//! guessed.
//!
//! The sprite pass needs the client's [`SpriteLoader`]/[`ActionLoader`]; they
//! are handed to the holder here so it can resolve the ACT frame count while
//! the effect is stepped and draw the sprite quads. The [`GameFileLoader`] is
//! handed over for the same reason: the holder opens the effect's official
//! `.str` screen-sprite clips (`port/str_table.rs`) at spawn, before the first
//! 16 ms step.
//!
//! Sounds recorded by the ported bodies are forwarded to the client's
//! [`AudioEngine`] through [`super::sound_sink::AudioEffectSink`]: every 16 ms
//! step drains the runtime's inline and positional channels and plays each
//! entry with the same `AudioEngine::load` + `play_spatial_sound_effect`
//! calls the descriptor effects use. A visual without an audio engine (unit
//! tests) stays silent.

use std::collections::HashSet;
use std::sync::Arc;

use cgmath::Point3;
use ro_next_audio::AudioEngine;

use super::holder::PortedEffectHolder;
use super::runtime::{EffectRuntime, PendingEffectLaunch};
use super::sound_sink::{AudioEffectSink, SkillSoundSink};
use crate::loaders::{ActionLoader, GameFileLoader, ImageType, SpriteLoader, TextureLoader};
use crate::renderer::EffectRenderer;
use crate::world::effect::EffectBase;
use crate::world::skill_sound::SkillSoundPlayer;
use crate::world::{Camera, PointLightManager};

/// A live ported effect in the client's effect list.
pub struct PortedVisual {
    holder: PortedEffectHolder,
    /// `None` only in unit tests, which have no wgpu device. Rendering is a
    /// no-op without a loader; simulation and lifetime stay testable.
    texture_loader: Option<Arc<TextureLoader>>,
    /// The client's audio engine. `None` in unit tests (no audio device); the
    /// recorded sounds are then dropped by [`PortedEffectHolder::update`].
    audio_engine: Option<Arc<AudioEngine<GameFileLoader>>>,
    /// Client skill-sound lanes, used by [`SkillSoundSink`] when available so
    /// the ported body's waves are deduplicated against the completion sound.
    sound_player: Option<Arc<SkillSoundPlayer>>,
    /// Entity the skill/status effect belongs to (sound lane + diagnostics).
    owner_entity_id: Option<ragnarok_packets::EntityId>,
    /// Skill id owning the sounds, so only a repeat of the same skill is
    /// collapsed and other skills sharing the generic wave stay audible.
    skill_id: Option<u16>,
    /// Assets already requested from the loader. Ported bodies launch their
    /// primitives over time, so the texture list grows after construction.
    /// Owned strings because a `.str` clip's texture names come from its
    /// resource file and are not `&'static`.
    prefetched: HashSet<String>,
    gets_deleted: bool,
    /// The caster tint this visual last applied, i.e. the running
    /// `render.colorChannels` of the official actor. `SetColor` leaves a
    /// channel untouched when its argument is `-1`, so the previous value is
    /// needed to resolve such a call.
    applied_tint: Option<crate::graphics::Color>,
    /// Effect frame of the last `SetFrameSequence` applied to the caster.
    /// `parent_frame_sequence` stays set on the runtime forever; this stamp
    /// makes the visual apply each sequence once instead of restarting its
    /// 25 ms window on every 16 ms step.
    applied_frame_sequence: Option<i32>,
    /// Set for a visual launched by a status (`status_effect_launches.ron`):
    /// the visual lives exactly as long as that `(entity, status)` pair and is
    /// retired by `EffectHolder::remove_status_visual`. `None` for the skill
    /// and attack visuals, which own their lifetime.
    status_key: Option<crate::world::effect::StatusVisualKey>,
    /// Loaders kept so a renderer-launched child effect (`RenderSMA3`'s
    /// `LaunchEffect`, carried by [`EffectRuntime::pending_effect_launches`])
    /// can be spawned with the same assets as this visual. `None` only in unit
    /// tests, which have no game archives - child spawning then does nothing.
    sprite_loader: Option<Arc<SpriteLoader>>,
    action_loader: Option<Arc<ActionLoader>>,
    game_file_loader: Option<Arc<GameFileLoader>>,
    /// When set, the effect follows this entity (id + spawn offset) every
    /// frame. Entity-attached skill effects (Blessing on an ally, caster auras,
    /// ...) must move with the character instead of staying where it was cast.
    follow_owner: Option<(ragnarok_packets::EntityId, [f32; 3])>,
    /// Child visuals spawned since the last step, handed to the client's
    /// effect holder through `EffectBase::take_spawned_effects`.
    pending_effects: Vec<Box<dyn EffectBase + Send + Sync>>,
    /// Deterministic seed counter for [`Self::spawn_launched_effect`]: the
    /// official children draw from the global `rand()` stream, so the port
    /// mixes the parent's spawn seed with this ordinal.
    launch_counter: u64,
}

impl PortedVisual {
    pub fn new(
        holder: PortedEffectHolder,
        texture_loader: Arc<TextureLoader>,
        sprite_loader: Arc<SpriteLoader>,
        action_loader: Arc<ActionLoader>,
        game_file_loader: Arc<GameFileLoader>,
    ) -> Self {
        let mut visual = Self {
            // The game-file loader opens the effect's official `.str` clips
            // (`port/str_table.rs`) before the first step, like
            // `CRagEffect::Init` does on the original.
            holder: holder
                .with_sprite_loaders(sprite_loader.clone(), action_loader.clone())
                .with_game_file_loader(&game_file_loader),
            texture_loader: Some(texture_loader),
            audio_engine: None,
            sound_player: None,
            owner_entity_id: None,
            skill_id: None,
            prefetched: HashSet::new(),
            gets_deleted: false,
            applied_tint: None,
            applied_frame_sequence: None,
            status_key: None,
            sprite_loader: Some(sprite_loader),
            action_loader: Some(action_loader),
            game_file_loader: Some(game_file_loader),
            follow_owner: None,
            pending_effects: Vec::new(),
            launch_counter: 0,
        };

        visual.prefetch_textures();

        visual
    }

    /// Binds this visual to the status that launched it.
    ///
    /// The official status path deletes the previous instance of a status
    /// effect and launches a fresh one on every status change
    /// (`GameObject.cpp:2686-2700`); the client's status handler rebuilds the
    /// same `(entity, status)` key on each packet and calls
    /// `EffectHolder::remove_status_visual` before spawning this visual again.
    pub fn with_status_key(mut self, entity_id: ragnarok_packets::EntityId, status_index: u16) -> Self {
        self.status_key = Some(crate::world::effect::StatusVisualKey { entity_id, status_index });
        self
    }

    /// The `(entity, status)` pair this visual belongs to, if it was launched
    /// by a status.
    pub fn status_key(&self) -> Option<crate::world::effect::StatusVisualKey> {
        self.status_key
    }

    /// Routes the ported body's sounds through the client's skill-sound
    /// player, so they share a lane/duplicate window with the completion sound
    /// of the same cast.
    pub fn with_sound_player(mut self, player: Arc<SkillSoundPlayer>, entity_id: ragnarok_packets::EntityId, skill_id: u16) -> Self {
        self.sound_player = Some(player);
        self.owner_entity_id = Some(entity_id);
        self.skill_id = Some(skill_id);
        self
    }

    /// Makes the effect follow `entity_id`, keeping the world offset it was
    /// spawned with. Used for entity-attached skill effects whose ported body
    /// would otherwise stay at the cast position.
    pub fn follow_owner(mut self, entity_id: ragnarok_packets::EntityId, offset: [f32; 3]) -> Self {
        self.follow_owner = Some((entity_id, offset));
        self
    }

    /// Attaches the client's audio engine, so the sounds the ported bodies
    /// record are played through the existing sound-effect mixer.
    ///
    /// Kept out of [`Self::new`] so the unit tests (and any headless caller)
    /// can drive the visual without an audio device; without it the visual
    /// stays silent.
    pub fn with_audio_engine(mut self, audio_engine: Arc<AudioEngine<GameFileLoader>>) -> Self {
        self.audio_engine = Some(audio_engine);

        self
    }

    pub fn runtime(&self) -> &EffectRuntime {
        self.holder.runtime()
    }

    /// Spawns the child effects a launcher primitive recorded on the runtime
    /// outbox during the previous render pass.
    ///
    /// `CEffectPrim::RenderSMA3` (`EffectPrimitiveRendering.cpp:2394-2415`)
    /// calls `EffectActor::LaunchEffect` for every render frame while its slot
    /// is live; the official call appends the child to the scene's effect list.
    /// The port cannot touch that list from `EffectBase::render`, so the
    /// requests queue on [`EffectRuntime::pending_effect_launches`] and are
    /// turned into visuals here after the 16 ms step. `EffectHolder::update`
    /// appends them through `EffectBase::take_spawned_effects`.
    fn spawn_launched_effects(&mut self) {
        for launch in self.holder.take_effect_launches() {
            if let Some(child) = self.spawn_launched_effect(launch) {
                self.pending_effects.push(Box::new(child));
            }
        }
    }

    /// Builds the visual for one [`PendingEffectLaunch`] with this visual's
    /// loaders.
    ///
    /// The official child starts at `state.deltaPos = AM_SETPOS.first` and
    /// `state.deltaPos2 = AM_SETPOS.second`. `CRagEffect::Init`
    /// (`RagEffectInitialization.cpp:16-17`) anchors the child's own
    /// `render.position` at the *local player*; the port uses the launch
    /// position for that anchor instead. Every ported child body places its
    /// geometry from `deltaPos`, so the visible result is identical, and the
    /// anchor doubles as the culling position. The child's caster facing and
    /// sound listener are inherited from the launcher.
    fn spawn_launched_effect(&mut self, launch: PendingEffectLaunch) -> Option<Self> {
        let texture_loader = self.texture_loader.clone()?;
        let seed = self.child_seed();

        let Some(holder) = PortedEffectHolder::new(launch.effect, seed) else {
            crate::logging::log_debug!("ported fx: launched {:?} has no registered body", launch.effect);
            return None;
        };

        let holder = match (&self.sprite_loader, &self.action_loader) {
            (Some(sprite_loader), Some(action_loader)) => holder.with_sprite_loaders(sprite_loader.clone(), action_loader.clone()),
            _ => holder,
        };
        let holder = match &self.game_file_loader {
            Some(game_file_loader) => holder.with_game_file_loader(game_file_loader),
            None => holder,
        };

        let mut child = Self {
            holder,
            texture_loader: Some(texture_loader),
            audio_engine: self.audio_engine.clone(),
            sound_player: self.sound_player.clone(),
            owner_entity_id: self.owner_entity_id,
            skill_id: self.skill_id,
            prefetched: HashSet::new(),
            gets_deleted: false,
            applied_tint: None,
            applied_frame_sequence: None,
            status_key: None,
            sprite_loader: self.sprite_loader.clone(),
            action_loader: self.action_loader.clone(),
            game_file_loader: self.game_file_loader.clone(),
            follow_owner: None,
            pending_effects: Vec::new(),
            launch_counter: 0,
        };

        let parent_angle = self.holder.runtime().parent_angle;
        let listener_position = self.holder.runtime().listener_position;
        {
            let runtime = child.runtime_mut();
            // The launcher recorded a position of the official effect
            // simulation (`render_sma3` passes the slot's world position,
            // `EffectPrimitiveRendering.cpp:2385-2420`), whose world is Y-down.
            // `runtime.position` is the port-space anchor every renderer and
            // the 2-D `tlvert` projection use (see `EffectRuntime::position`),
            // so the sign is flipped here.
            runtime.position = EffectRuntime::port_position(launch.position);
            // `SendMsg(nullptr, AM_SETPOS, 0, &position, &extra, ...)`
            // (`RagEffect.cpp:14930-14944`). The port's target anchor is
            // port-space too, so it carries the same converted value.
            runtime.target_offset = runtime.position;
            runtime.delta_pos2 = launch.delta_pos2.unwrap_or([0.0; 3]);
            runtime.parent_angle = parent_angle;
            runtime.listener_position = listener_position;
        }

        child.prefetch_textures();

        Some(child)
    }

    /// Deterministic seed of the next child launched by this visual: the
    /// parent's spawn seed mixed with the launch ordinal, because the official
    /// children draw from the global `rand()` stream.
    fn child_seed(&mut self) -> u64 {
        self.launch_counter = self.launch_counter.wrapping_add(1);
        let seed = self.holder.runtime().seed;

        seed ^ self.launch_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    pub fn runtime_mut(&mut self) -> &mut EffectRuntime {
        self.holder.runtime_mut()
    }

    pub fn is_finished(&self) -> bool {
        self.gets_deleted || self.holder.is_finished()
    }

    /// Requests every texture the effect currently references.
    ///
    /// The holder renders through the loader's cache, so this is the same
    /// `get_or_load` path the other effects use (`HitFlash::spawn`,
    /// `CastCircle::new`); doing it during the update pass keeps the first
    /// visible frame from hitching on a disk read. A missing texture is not
    /// fatal: the primitive simply draws nothing, as with the descriptor
    /// effects.
    fn prefetch_textures(&mut self) {
        let Some(texture_loader) = &self.texture_loader else {
            return;
        };

        for path in self.holder.textures() {
            if !self.prefetched.insert(path.to_owned()) {
                continue;
            }

            if texture_loader.get_or_load(path, ImageType::Color).is_err() {
                crate::logging::log_debug!("ported effect: missing texture '{}'", path);
            }
        }
    }
}

impl EffectBase for PortedVisual {
    fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) -> bool {
        if self.gets_deleted {
            return false;
        }

        if let Some((entity_id, offset)) = self.follow_owner
            && let Some(entity) = entities.iter().find(|entity| entity.get_entity_id() == entity_id)
        {
            let position = entity.get_position();
            self.holder.runtime_mut().position = [position.x + offset[0], position.y + offset[1], position.z + offset[2]];
        }

        let alive = match (&self.audio_engine, &self.sound_player, self.owner_entity_id, self.skill_id) {
            (Some(_), Some(player), Some(entity_id), Some(skill_id)) => {
                let mut sink = SkillSoundSink::new(player, entity_id, skill_id);
                self.holder.update_with_sounds(delta_time as f64, &mut sink)
            }
            (Some(audio_engine), ..) => {
                let mut sink = AudioEffectSink::new(audio_engine);
                self.holder.update_with_sounds(delta_time as f64, &mut sink)
            }
            // No audio device (tests): the simulation still steps and drops
            // the sounds.
            (None, ..) => self.holder.update(delta_time as f64),
        };
        self.prefetch_textures();

        if alive {
            self.spawn_launched_effects();
        }

        alive
    }

    /// Applies the caster requests the ported body recorded on its runtime.
    ///
    /// This is the mutable-actor bridge the field docs of
    /// `EffectRuntime::parent_color`/`parent_frame_sequence` pointed at:
    /// [`EffectHolder::update`](crate::world::effect::EffectHolder::update)
    /// steps every effect against the immutable slice and then calls this
    /// method on each effect's owning entity.
    ///
    /// * `SetColor` is replayed as [`Entity::set_status_tint`] with `-1`
    ///   channels keeping their previously applied value, exactly like
    ///   `RenderObject.cpp:534-547`.
    /// * `SetFrameSequence` is replayed with the client's existing
    ///   `set_custom_skill_action` + `set_skill_frame_sequence` pair. The
    ///   official `animation` byte is an ACT block offset (`0x60` = block 12,
    ///   i.e. `0x60 + direction`), so the block index is `animation / 8`; the
    ///   frame range and the 25 ms duration are copied unchanged. Only the
    ///   first application of a sequence is sent (the runtime keeps the last
    ///   request for its whole lifetime).
    /// * `render.state` (e.g. `ST_NINJAREADY = 37`) is recorded on the runtime
    ///   but has no client-side state machine to drive; the visible part of the
    ///   official write - animation `0x60`, frame `2`, 25 ms - is carried by
    ///   the frame sequence above.
    /// * The actor render bytes the manual-tier bodies write directly on the
    ///   parent (`render.effectPhase`, `tintPhase`, `shrinkPhase`,
    ///   `outlineAlpha`, `runStartTick`; `RenderObjectState.h:121-129`) are
    ///   replayed onto the caster's `Entity` registers by
    ///   [`apply_render_fields`]. Those registers persist for the whole effect
    ///   because the original only clears them in `CRenderObject::Reset`; the
    ///   visual re-applies the runtime's last write every frame and clears it
    ///   when the effect retires. The client has no render pass for these
    ///   phases for tint/pulse/outline now, and record-only for effectPhase and
    ///   runStartTick (see `world::entity::Common`'s field docs for the
    ///   official consumers that would read them).
    fn take_shakes(&mut self) -> u32 {
        std::mem::take(&mut self.holder.runtime_mut().shakes)
    }

    fn apply_caster_state(&mut self, entity: &mut crate::world::Entity, client_tick: ragnarok_packets::ClientTick) {
        // The official effect body starts every frame by copying
        // `parent->render.position` into its own `render.position`; the port's
        // bodies call [`EffectRuntime::copy_parent_position`] for that. Feed the
        // owning entity's live position so an effect whose caster moves (Asura
        // Strike slides to its target) keeps its glyphs on the caster.
        let parent = entity.get_position();
        self.holder.runtime_mut().parent_position = Some([parent.x, parent.y, parent.z]);

        let body_ghost = self.holder.runtime_mut().take_body_ghost();

        let runtime = self.holder.runtime();

        if let Some(channels) = runtime.parent_color {
            let tint = tint_from_channels(channels, self.applied_tint.unwrap_or(crate::graphics::Color::WHITE));
            self.applied_tint = Some(tint);
            entity.set_status_tint(Some(tint));
        }

        if let Some(sequence) = runtime.parent_frame_sequence
            && self.applied_frame_sequence != Some(runtime.parent_frame_sequence_frame)
        {
            let duration = sequence.duration.max(0) as u32;

            entity.set_custom_skill_action(action_block(sequence.animation), duration, sequence.loop_ != 0, client_tick);
            entity.set_skill_frame_sequence(
                sequence.first_frame,
                sequence.last_frame,
                sequence.finish_frame,
                duration,
                client_tick,
            );

            self.applied_frame_sequence = Some(runtime.parent_frame_sequence_frame);
        }

        apply_render_fields(entity, CasterRenderFields::read(runtime));

        if let Some((color, alpha)) = body_ghost {
            entity.add_body_ghost(color, alpha, client_tick);
        }

        // `render.flags & 8` is the official Assumptio pulse outline
        // (`Player.cpp:1085`). The status reconciliation in
        // `Client::update_status_auras` clears it when the status ends.
        if runtime.parent_flags & 8 != 0 {
            entity.set_status_pulse_outline(true);
        }
    }

    /// Clears the tint this visual applied when the effect retires.
    ///
    /// Only a tint that was actually applied is cleared, so a visual that never
    /// called `SetColor` cannot erase a status tint owned by another system.
    /// The clear sets `None`; if a status effect also owns a tint on this
    /// entity, `Client::refresh_entity_status_visual` re-applies it on its next
    /// status change (the official actor has no separate tint stack either -
    /// the last `SetColor` simply wins until something writes again).
    fn clear_caster_state(&mut self, entity: &mut crate::world::Entity) {
        if self.applied_tint.take().is_some() {
            entity.set_status_tint(None);
        }

        self.applied_frame_sequence = None;

        clear_render_fields(entity, CasterRenderFields::read(self.holder.runtime()));
    }

    fn mark_for_deletion(&mut self) {
        self.gets_deleted = true;
    }

    fn ported_effect_id(&self) -> Option<ragnarok_packets::EffectId> {
        self.holder.effect()
    }

    fn status_visual_key(&self) -> Option<crate::world::effect::StatusVisualKey> {
        self.status_key
    }

    fn take_spawned_effects(&mut self) -> Vec<Box<dyn EffectBase + Send + Sync>> {
        std::mem::take(&mut self.pending_effects)
    }

    fn register_point_lights(&self, _: &mut PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if self.gets_deleted {
            return;
        }

        let Some(texture_loader) = &self.texture_loader else {
            return;
        };

        // 2-D screen quads, the world-space `PP_3DTEXTURE`/
        // `PP_3DCROSSTEXTURE` quads and the `.spr` particle quads; the holder
        // owns the primitive dispatch.
        self.holder.render(renderer, camera, texture_loader);
    }

    fn culling_position(&self) -> Option<Point3<f32>> {
        let [x, y, z] = self.holder.runtime().position;

        Some(Point3::new(x, y, z))
    }
}

/// Applies one `SetColor(alpha, red, green, blue)` to the running tint.
///
/// The official call leaves a channel untouched when its argument is `-1`
/// (`RenderObject.cpp:534-547`), so `previous` supplies that value; the effect
/// starts from the actor's white (255,255,255,255) defaults.
fn tint_from_channels(channels: [i16; 4], previous: crate::graphics::Color) -> crate::graphics::Color {
    let channel = |value: i16, previous: f32| {
        if value == -1 { previous } else { f32::from(value as u8) / 255.0 }
    };

    crate::graphics::Color::rgba(
        channel(channels[1], previous.red),
        channel(channels[2], previous.green),
        channel(channels[3], previous.blue),
        channel(channels[0], previous.alpha),
    )
}

/// `SetFrameSequence`'s `animation` argument is the ACT block offset
/// (`0x60` = block 12); `Entity`'s custom action takes the block index.
fn action_block(animation: u8) -> usize {
    usize::from(animation / 8)
}

/// The five actor render bytes the manual-tier effect bodies write directly on
/// the shared parent (`CRenderObject::render`, `RenderObjectState.h:121-129`).
///
/// The official bodies mutate the shared actor from inside `OnProcess`; the
/// port cannot, so the runtime keeps the write and this snapshot carries it to
/// the caster's [`crate::world::Entity`]. `None` means the effect never wrote
/// that register, and therefore must not clear another effect's value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CasterRenderFields {
    /// `short render.effectPhase` (`RenderObjectState.h:127`).
    effect_phase: Option<i16>,
    /// `unsigned char render.tintPhase` (`:128`).
    tint_phase: Option<u8>,
    /// `unsigned char render.shrinkPhase` (`:121`, low byte of the
    /// `pulsePhaseState` union).
    shrink_phase: Option<u8>,
    /// `unsigned char render.growPhase` (`:122`, high byte of the
    /// `pulsePhaseState` union).
    grow_phase: Option<u8>,
    /// `unsigned char render.outlineAlpha` (`:125`).
    outline_alpha: Option<u8>,
    /// `unsigned char render.runStartTick` (`:129`).
    run_start_tick: Option<u8>,
    /// `unsigned int render.flags` of the current frame (cleared after every
    /// frame by the official client).
    flags: u32,
}

impl CasterRenderFields {
    /// Reads the runtime's last write of every register. The values persist on
    /// the runtime because `CRenderObject::Reset` (`RenderObjectState.cpp:75`,
    /// `:90`) is their only reset in the original.
    fn read(runtime: &EffectRuntime) -> Self {
        Self {
            effect_phase: runtime.parent_effect_phase,
            tint_phase: runtime.parent_tint_phase,
            shrink_phase: runtime.parent_shrink_phase,
            grow_phase: runtime.parent_grow_phase,
            outline_alpha: runtime.parent_outline_alpha,
            run_start_tick: runtime.parent_run_start_tick,
            flags: runtime.parent_flags,
        }
    }
}

/// Replays each register the effect actually wrote onto the caster entity.
///
/// Unwritten (`None`) registers are left alone: a second effect on the same
/// actor must keep its own value.
fn apply_render_fields(entity: &mut crate::world::Entity, fields: CasterRenderFields) {
    if let Some(phase) = fields.effect_phase {
        entity.set_render_effect_phase(Some(phase));
    }

    if let Some(phase) = fields.tint_phase {
        entity.set_render_tint_phase(Some(phase));
    }

    if let Some(phase) = fields.shrink_phase {
        entity.set_render_shrink_phase(Some(phase));
    }

    if let Some(phase) = fields.grow_phase {
        entity.set_render_grow_phase(Some(phase));
    }

    if let Some(alpha) = fields.outline_alpha {
        entity.set_render_outline_alpha(Some(alpha));
    }

    if let Some(tick) = fields.run_start_tick {
        entity.set_render_run_start_tick(Some(tick));
    }

    entity.set_render_flags(fields.flags);
}

/// Clears exactly the registers [`apply_render_fields`] installed.
fn clear_render_fields(entity: &mut crate::world::Entity, fields: CasterRenderFields) {
    if fields.effect_phase.is_some() {
        entity.set_render_effect_phase(None);
    }

    if fields.tint_phase.is_some() {
        entity.set_render_tint_phase(None);
    }

    if fields.shrink_phase.is_some() {
        entity.set_render_shrink_phase(None);
    }

    if fields.grow_phase.is_some() {
        entity.set_render_grow_phase(None);
    }

    if fields.outline_alpha.is_some() {
        entity.set_render_outline_alpha(None);
    }

    if fields.run_start_tick.is_some() {
        entity.set_render_run_start_tick(None);
    }

    entity.set_render_flags(0);
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::EffectId;

    use super::*;

    fn visual(effect: EffectId) -> PortedVisual {
        PortedVisual {
            holder: PortedEffectHolder::new(effect, 1).expect("registered effect"),
            texture_loader: None,
            audio_engine: None,
            sound_player: None,
            owner_entity_id: None,
            skill_id: None,
            prefetched: HashSet::new(),
            gets_deleted: false,
            applied_tint: None,
            applied_frame_sequence: None,
            status_key: None,
            sprite_loader: None,
            action_loader: None,
            game_file_loader: None,
            follow_owner: None,
            pending_effects: Vec::new(),
            launch_counter: 0,
        }
    }

    #[test]
    fn status_launched_visual_reports_its_status_key() {
        use crate::world::effect::{EffectBase, StatusVisualKey};

        let plain = visual(EffectId::SuStoop);
        assert_eq!(plain.status_visual_key(), None, "skill visuals own their lifetime");
        assert_eq!(plain.status_key(), None);

        let launched = visual(EffectId::SuStoop).with_status_key(ragnarok_packets::EntityId(9), 87);
        assert_eq!(
            launched.status_visual_key(),
            Some(StatusVisualKey {
                entity_id: ragnarok_packets::EntityId(9),
                status_index: 87,
            })
        );
        assert_eq!(launched.status_key(), launched.status_visual_key());
    }

    #[test]
    fn registered_effect_yields_a_live_visual() {
        let mut visual = visual(EffectId::Bash);

        assert!(!visual.is_finished());
        assert_eq!(visual.runtime().frame, 0);

        assert!(visual.update(&[], 0.016));
        assert_eq!(visual.runtime().frame, 1, "one 16 ms step");

        assert!(!visual.is_finished());
    }

    #[test]
    fn finishes_after_the_effect_lifetime() {
        let mut visual = visual(EffectId::Bash);

        // Bash is 40 steps long; `update(0.016)` consumes exactly one step.
        for _ in 0..40 {
            visual.update(&[], 0.016);
        }

        assert!(visual.is_finished());
        assert_eq!(visual.runtime().frame, 40);
        assert!(!visual.update(&[], 0.016), "stays finished");
    }

    #[test]
    fn update_accumulates_short_frames() {
        let mut visual = visual(EffectId::Bash);

        for _ in 0..5 {
            visual.update(&[], 0.01);
        }

        assert_eq!(visual.runtime().frame, 3, "50 ms = three 16 ms steps");
    }

    #[test]
    fn deletion_stops_updates() {
        let mut visual = visual(EffectId::Bash);

        visual.mark_for_deletion();

        assert!(visual.is_finished());
        assert!(!visual.update(&[], 0.016));
    }

    #[test]
    fn str_effect_keeps_its_opened_clip_across_update() {
        use super::super::str_player::{Clip, KeyFrame, Transform};

        let clips = vec![Clip {
            texture_count: 1,
            frames: vec![
                KeyFrame {
                    frame: 0,
                    transform: Transform {
                        x: 1.0,
                        ..Default::default()
                    },
                },
                KeyFrame {
                    frame: 3,
                    transform: Transform {
                        x: 2.0,
                        ..Default::default()
                    },
                },
            ],
        }];
        let mut visual = PortedVisual {
            holder: PortedEffectHolder::new(EffectId::Signum, 1)
                .expect("registered effect")
                .with_str_clips(clips),
            texture_loader: None,
            audio_engine: None,
            sound_player: None,
            owner_entity_id: None,
            skill_id: None,
            prefetched: HashSet::new(),
            gets_deleted: false,
            applied_tint: None,
            applied_frame_sequence: None,
            status_key: None,
            sprite_loader: None,
            action_loader: None,
            game_file_loader: None,
            follow_owner: None,
            pending_effects: Vec::new(),
            launch_counter: 0,
        };

        assert!(visual.runtime().str_player.is_some());
        assert_eq!(visual.runtime().str_clips.len(), 1);

        for _ in 0..4 {
            assert!(visual.update(&[], 0.016));
        }

        let player = visual.runtime().str_player.as_ref().expect("clip still open");
        assert_eq!(player.transforms[0].x, 2.0, "the `.str` timeline advanced with the 16 ms clock");

        // With loopLimit 0 the finished resource retires the effect.
        assert!(!visual.update(&[], 0.016));
        assert!(visual.is_finished());
    }

    #[test]
    fn tint_channels_keep_previous_values_for_minus_one() {
        use crate::graphics::Color;

        // `SetColor(-1, 255, 255, 160)` - the alpha channel is untouched.
        let tint = tint_from_channels([-1, 255, 255, 160], Color::WHITE);
        assert!((tint.red - 1.0).abs() < 1e-6);
        assert!((tint.green - 1.0).abs() < 1e-6);
        assert!((tint.blue - 160.0 / 255.0).abs() < 1e-6);
        assert!((tint.alpha - 1.0).abs() < 1e-6);

        // The second `SetColor(-1, 100, 100, 100)` of the Reject Sword blink
        // replaces all three colour channels and keeps the alpha.
        let tint = tint_from_channels([-1, 100, 100, 100], tint);
        assert!((tint.red - 100.0 / 255.0).abs() < 1e-6);
        assert!((tint.alpha - 1.0).abs() < 1e-6);
    }

    #[test]
    fn frame_sequence_animation_converts_to_the_act_block_index() {
        // `SetFrameSequence(0x60, ...)` selects block 96 = 12 * 8, the block
        // `CasterAction::Action(12)` names in the skill-action table.
        assert_eq!(action_block(0x60), 12);
        assert_eq!(action_block(0x58), 11);
        assert_eq!(action_block(0), 0);
    }

    #[test]
    fn caster_render_fields_read_only_the_registers_the_body_wrote() {
        let mut runtime = EffectRuntime::new(50, [0.0, 0.0], 1);

        // Nothing written: the bridge must not clear another effect's value.
        assert_eq!(CasterRenderFields::read(&runtime), CasterRenderFields::default());

        runtime.set_parent_effect_phase(14);
        runtime.set_parent_tint_phase(63);
        runtime.set_parent_shrink_phase(22);
        runtime.set_parent_grow_phase(45);
        runtime.set_parent_outline_alpha(200);
        runtime.set_parent_run_start_tick(7);

        assert_eq!(CasterRenderFields::read(&runtime), CasterRenderFields {
            effect_phase: Some(14),
            tint_phase: Some(63),
            shrink_phase: Some(22),
            grow_phase: Some(45),
            outline_alpha: Some(200),
            run_start_tick: Some(7),
            flags: runtime.parent_flags,
        });
    }

    #[test]
    fn caster_render_fields_keep_the_last_write_across_steps() {
        // `CRenderObject::Reset` is the only reset; `begin_step` must not drop
        // the phase, so the bridge keeps re-applying it until retirement.
        let mut runtime = EffectRuntime::new(50, [0.0, 0.0], 1);
        runtime.set_parent_effect_phase(33);
        runtime.set_parent_tint_phase(34);

        let mut reference = runtime;
        reference.begin_step();

        let fields = CasterRenderFields::read(&reference);
        assert_eq!(fields.effect_phase, Some(33));
        assert_eq!(fields.tint_phase, Some(34));
        assert_eq!(fields.shrink_phase, None, "never written");
    }
}
