use std::sync::Arc;

use cgmath::{Point3, Vector3};
use ragnarok_packets::{ClientTick, Direction, EntityId, ItemId, TilePosition};
use ro_next_interface::element::StateElement;
use rust_state::RustState;

use crate::FadeDirection;
use crate::graphics::{EntityInstruction, ScreenSize};
use crate::loaders::{EntityPartFile, GAT_TILE_SIZE};
use crate::world::{
    AnimationData, AnimationState, Camera, EntityType, FadeState, ItemResource, ItemResourceKey, Library, Map, PickScreenBounds,
};

pub const ITEM_SPRITE_PREFIX: &str = "아이템\\";

const FADE_IN_DURATION_MS: u32 = 100;
const FADE_OUT_DURATION_MS: u32 = 250;

#[derive(Clone, RustState, StateElement)]
pub struct GroundItem {
    pub entity_id: EntityId,
    pub item_id: ItemId,
    pub quantity: u16,
    pub is_identified: bool,
    pub tile_position: TilePosition,
    pub world_position: Point3<f32>,
    #[hidden_element]
    animation_state: AnimationState,
    #[hidden_element]
    animation_data: Option<Arc<AnimationData>>,
    #[hidden_element]
    fade_state: FadeState,
}

impl GroundItem {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        map: &Map,
        item_id: ItemId,
        entity_id: EntityId,
        is_identified: bool,
        quantity: u16,
        tile_position: TilePosition,
        x_offset: u8,
        y_offset: u8,
        client_tick: ClientTick,
    ) -> Option<Self> {
        const SUBTILE_DIVISOR: f32 = 12.0;

        let mut world_position = map.get_world_position(tile_position)?;
        let offset_x = (x_offset as f32 / SUBTILE_DIVISOR - 0.5) * GAT_TILE_SIZE;
        let offset_z = (y_offset as f32 / SUBTILE_DIVISOR - 0.5) * GAT_TILE_SIZE;
        world_position += Vector3::new(offset_x, 0.0, offset_z);

        Some(Self {
            entity_id,
            item_id,
            quantity,
            is_identified,
            tile_position,
            world_position,
            animation_state: AnimationState::new(EntityType::Npc, client_tick),
            animation_data: None,
            fade_state: FadeState::new(FADE_IN_DURATION_MS, client_tick),
        })
    }

    pub fn update(&mut self, client_tick: ClientTick) {
        self.animation_state.update(client_tick);

        if self.fade_state.is_fading() && self.fade_state.is_done_fading_in(client_tick) {
            self.fade_state = FadeState::Opaque;
        }
    }

    pub fn fade_out(&mut self, client_tick: ClientTick) {
        let fade_state = &mut self.fade_state;

        let current_alpha = fade_state.calculate_alpha(client_tick);
        *fade_state = FadeState::from_alpha(current_alpha, FadeDirection::Out, client_tick, FADE_OUT_DURATION_MS);
    }

    pub fn should_be_removed(&self, client_tick: ClientTick) -> bool {
        self.fade_state.is_done_fading_out(client_tick)
    }

    /// Projected screen rectangle of the item's current sprite frame.
    ///
    /// This is the *real* visual bounds, exactly like the actor
    /// [`crate::world::Common::pick_screen_bounds`]. The pick assist grows it
    /// to the official 34 px item pick rectangle
    /// (`crate::world::resolve_pick`), because the GPU picker only accepts
    /// fully opaque sprite pixels and most item sprites are much smaller than
    /// that rectangle.
    pub fn pick_screen_bounds(&self, camera: &dyn Camera, screen_size: ScreenSize) -> Option<PickScreenBounds> {
        let animation_data = self.animation_data.as_ref()?;
        let frame = animation_data.get_frame(&self.animation_state, camera, Direction::South);
        let world_matrix = animation_data.calculate_world_matrix(camera, frame, self.world_position, 1.0, 1.0);

        crate::world::projected_pick_bounds(camera, screen_size, world_matrix, frame.size)
    }

    pub fn render(&self, instructions: &mut Vec<EntityInstruction>, camera: &dyn Camera, client_tick: ClientTick) {
        if let Some(animation_data) = self.animation_data.as_ref() {
            animation_data.render(
                instructions,
                camera,
                true,
                self.entity_id,
                self.world_position,
                &self.animation_state,
                Direction::South,
                self.fade_state.calculate_alpha(client_tick),
                crate::graphics::Color::WHITE,
                1.0,
                None,
                false,
                false,
                0.0,
                1.0,
                None,
            );
        }
    }

    pub fn get_entity_id(&self) -> EntityId {
        self.entity_id
    }

    pub fn get_tile_position(&self) -> TilePosition {
        self.tile_position
    }

    pub fn set_animation_data(&mut self, animation_data: Arc<AnimationData>) {
        self.animation_data = Some(animation_data);
    }

    pub fn get_entity_part_files(&self, library: &Library) -> Vec<EntityPartFile> {
        let resource_name = library.get::<ItemResource>(ItemResourceKey {
            item_id: self.item_id,
            is_identified: self.is_identified,
        });

        vec![EntityPartFile::new(format!("{ITEM_SPRITE_PREFIX}{resource_name}"))]
    }
}
