//! Persistent skill units that have a 3D model (every trap).
//!
//! The official client gives a `CSkill` actor a model for traps
//! (`CSkill::GetTrapModelName`, `Skill.cpp:111-167`) and inserts it into the
//! scene (`ShowModelImpl`, `Skill.cpp:294-317`): a `C3dActorV1`/`V2` loaded
//! from `data\model\<name>.rsm`, animated at speed 3.0, placed at the unit cell
//! with the map's `1 / 5` model scale (0.2). RO-Next had no model effect path,
//! so a placed trap only existed in the grid and drew nothing.
//!
//! A [`UnitModelEffect`] owns its model, GPU buffers and texture set and emits
//! one [`ModelBatch`] per frame, so it renders through the same model pass as
//! the map.

use std::sync::Arc;

use cgmath::{Point3, Rad, Vector3};
use ragnarok_formats::transform::Transform;
use ragnarok_packets::UnitId;
use wgpu::{BufferUsages, Device, Queue};

use crate::graphics::{Buffer, ModelBatch, ModelInstruction, ModelVertex, TextureSet};
use crate::world::{Camera, Model};

/// Trap models are drawn at the map-model scale: the official
/// `CSkill::ShowModel` applies the same `1 / 5` factor the RSW models use.
const UNIT_MODEL_SCALE: f32 = 0.2;

/// One rendered skill-unit model.
pub struct UnitModelEffect {
    model: Model,
    texture_set: Arc<TextureSet>,
    vertex_buffer: Arc<Buffer<ModelVertex>>,
    index_buffer: Arc<Buffer<u32>>,
    transform: Transform,
}

impl UnitModelEffect {
    pub fn new(
        model: Model,
        texture_set: Arc<TextureSet>,
        vertex_buffer: Arc<Buffer<ModelVertex>>,
        index_buffer: Arc<Buffer<u32>>,
        position: Point3<f32>,
    ) -> Self {
        Self {
            model,
            texture_set,
            vertex_buffer,
            index_buffer,
            transform: Transform {
                position,
                rotation: Vector3::new(Rad(0.0), Rad(0.0), Rad(0.0)),
                scale: Vector3::new(UNIT_MODEL_SCALE, UNIT_MODEL_SCALE, UNIT_MODEL_SCALE),
            },
        }
    }

    /// Appends this model's instructions and its one draw batch.
    pub fn render(
        &self,
        instructions: &mut Vec<ModelInstruction>,
        batches: &mut Vec<ModelBatch>,
        camera: &dyn Camera,
        animation_timer_ms: f32,
    ) {
        let offset = instructions.len();
        self.model
            .render_geometry(instructions, &self.transform, animation_timer_ms, camera);

        let count = instructions.len() - offset;
        if count == 0 {
            return;
        }

        batches.push(ModelBatch {
            offset,
            count,
            texture_set: self.texture_set.clone(),
            vertex_buffer: self.vertex_buffer.clone(),
            index_buffer: self.index_buffer.clone(),
        });
    }
}

/// The RSM model of a trap unit (`CSkill::GetTrapModelName`,
/// `Skill.cpp:111-167`).
///
/// Only the pre-renewal traps are listed. The 4th-job traps
/// (`effect\deepblindtrap\deep_trap.rsm2` …) are `RSM2` files and belong to
/// skills the CondaRO data set cannot reach.
pub(crate) fn trap_model(unit_id: &UnitId) -> Option<&'static str> {
    Some(match unit_id {
        UnitId::Blastmine => "외부소품\\트랩03_3.rsm",
        UnitId::Skidtrap => "외부소품\\트랩02.rsm",
        UnitId::Landmine => "외부소품\\트랩03.rsm",
        UnitId::Shockwave => "외부소품\\트랩03_6.rsm",
        UnitId::Sandman => "외부소품\\트랩03_4.rsm",
        UnitId::Flasher => "외부소품\\트랩03_5.rsm",
        UnitId::Freezingtrap => "외부소품\\트랩03_2.rsm",
        UnitId::Claymoretrap => "외부소품\\트랩04.rsm",
        UnitId::Talkiebox => "외부소품\\트랩05.rsm",
        // `CSkill::GetTrapModelName` returns the same model for both units
        // (`Skill.cpp:136-140`).
        UnitId::Anklesnare | UnitId::Earthstrain => "외부소품\\트랩01.rsm",
        _ => return None,
    })
}

pub(crate) fn create_vertex_buffer<T: bytemuck::Pod>(
    device: &Device,
    queue: &Queue,
    resource: &str,
    label: &str,
    vertices: &[T],
) -> Buffer<T> {
    Buffer::with_data(
        device,
        queue,
        format!("{resource} {label}"),
        BufferUsages::COPY_DST | BufferUsages::VERTEX,
        vertices,
    )
}

pub(crate) fn create_index_buffer(device: &Device, queue: &Queue, resource: &str, label: &str, indices: &[u32]) -> Buffer<u32> {
    Buffer::with_data(
        device,
        queue,
        format!("{resource} {label}"),
        BufferUsages::COPY_DST | BufferUsages::INDEX,
        indices,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trap_models_exist_in_the_game_archives() {
        if !std::path::Path::new("client/game_archives.ron").exists() {
            return;
        }

        let game_file_loader = crate::loaders::GameFileLoader::default();
        game_file_loader.load_archives_from_settings();

        // `CSkill::GetTrapModelName` (`Skill.cpp:111-167`), the pre-renewal set.
        let models = [
            "외부소품\\트랩03_3.rsm",
            "외부소품\\트랩02.rsm",
            "외부소품\\트랩03.rsm",
            "외부소품\\트랩03_6.rsm",
            "외부소품\\트랩03_4.rsm",
            "외부소품\\트랩03_5.rsm",
            "외부소품\\트랩03_2.rsm",
            "외부소품\\트랩04.rsm",
            "외부소품\\트랩05.rsm",
            "외부소품\\트랩01.rsm",
        ];

        for model in models {
            assert!(
                game_file_loader.file_exists(&format!("data\\model\\{model}")),
                "official trap model is missing from the game archives: {model}"
            );
        }

        println!("{} official trap models exist", models.len());
    }

    #[test]
    fn trap_models_parse_into_model_data() {
        if !std::path::Path::new("client/game_archives.ron").exists() {
            return;
        }

        use ragnarok_formats::model::ModelData;

        let game_file_loader = crate::loaders::GameFileLoader::default();
        game_file_loader.load_archives_from_settings();

        for model_file in ["외부소품\\트랩01.rsm", "외부소품\\트랩03_3.rsm", "외부소품\\트랩05.rsm"] {
            let bytes = game_file_loader
                .get(&format!("data\\model\\{model_file}"))
                .unwrap_or_else(|error| panic!("trap model {model_file} is missing: {error:?}"));

            use ragnarok_bytes::{ByteReader, FromBytes};
            use ragnarok_formats::version::GenericFormatMetadata;
            use ro_next_loaders::FileLoader;

            let mut byte_reader: ByteReader = ByteReader::with_default_metadata::<GenericFormatMetadata>(&bytes);
            let model_data =
                ModelData::from_bytes(&mut byte_reader).unwrap_or_else(|error| panic!("trap model {model_file} must parse: {error:?}"));

            assert!(!model_data.nodes.is_empty(), "trap model {model_file} has no nodes");

            println!(
                "trap model {model_file}: version {}, {} nodes",
                model_data.version,
                model_data.nodes.len()
            );
        }
    }

    #[test]
    fn every_trap_unit_has_its_official_model() {
        let units = [
            UnitId::Blastmine,
            UnitId::Skidtrap,
            UnitId::Landmine,
            UnitId::Shockwave,
            UnitId::Sandman,
            UnitId::Flasher,
            UnitId::Freezingtrap,
            UnitId::Claymoretrap,
            UnitId::Talkiebox,
            UnitId::Anklesnare,
            UnitId::Earthstrain,
        ];

        for unit in units {
            assert!(trap_model(&unit).is_some(), "trap unit without a model: {unit:?}");
        }
    }
}
