//! Asset pipeline helpers that need the game archives.
//!
//! These functions are used by the `world_textures` developer binary. They
//! intentionally expose only plain data (paths, byte counts) so the game
//! loader internals stay private.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::map::{GroundData, MapData};
use ragnarok_formats::model::ModelData;
use ragnarok_formats::version::{GenericFormatMetadata, MapFormatMetadata};
use ro_next_loaders::FileLoader;

use crate::loaders::GameFileLoader;

/// Summary of one map texture dump.
#[derive(Debug)]
pub struct WorldTextureDump {
    pub map: String,
    pub ground_textures: usize,
    pub models: usize,
    pub model_texture_entries: usize,
    pub unique_textures: usize,
    pub written: usize,
    pub total_bytes: u64,
}

/// Normalizes a texture path written in a map/model file into an archive path.
///
/// Ground and model texture names are relative to `data\texture\`; a few
/// files already carry the `texture\` (or full `data\`) prefix.
fn texture_path(name: &str) -> String {
    let cleaned = name.replace('/', "\\");
    let cleaned = cleaned.trim_start_matches('\\');
    let lowercase = cleaned.to_ascii_lowercase();

    if lowercase.starts_with("data\\") {
        cleaned.to_owned()
    } else if lowercase.starts_with("texture\\") {
        format!("data\\{cleaned}")
    } else {
        format!("data\\texture\\{cleaned}")
    }
}

fn write_file(loader: &GameFileLoader, archive_path: &str, output: &Path) -> Result<u64, String> {
    let bytes = loader.get(archive_path).map_err(|error| format!("{archive_path}: {error:?}"))?;

    let relative = archive_path.trim_start_matches("data\\").replace('\\', "/");
    let target = output.join(relative);

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }

    fs::write(&target, &bytes).map_err(|error| format!("{}: {error}", target.display()))?;

    Ok(bytes.len() as u64)
}

/// Reads one file from the configured game archives.
pub fn read_game_file(path: &str) -> Result<Vec<u8>, String> {
    let loader = GameFileLoader::default();
    loader.load_archives_from_settings();
    loader.get(path).map_err(|error| format!("{path}: {error:?}"))
}

/// Dumps every ground and model texture referenced by `map` into `output`.
pub fn dump_world_textures(map: &str, output: &Path) -> Result<WorldTextureDump, String> {
    let loader = GameFileLoader::default();
    loader.load_archives_from_settings();

    let map_file = format!("data\\{map}.rsw");
    let map_bytes = loader.get(&map_file).map_err(|error| format!("{map_file}: {error:?}"))?;
    let map_data = {
        let mut reader: ByteReader = ByteReader::with_default_metadata::<MapFormatMetadata>(&map_bytes);
        MapData::from_bytes(&mut reader).map_err(|error| format!("{map_file}: {error:?}"))?
    };

    let ground_file = format!("data\\{}", map_data.ground_file);
    let ground_bytes = loader.get(&ground_file).map_err(|error| format!("{ground_file}: {error:?}"))?;
    let ground_data = {
        let mut reader: ByteReader = ByteReader::with_default_metadata::<MapFormatMetadata>(&ground_bytes);
        GroundData::from_bytes(&mut reader).map_err(|error| format!("{ground_file}: {error:?}"))?
    };

    let mut textures = BTreeSet::new();
    for texture in &ground_data.textures {
        textures.insert(texture_path(texture));
    }

    let mut models = BTreeSet::new();
    for object in &map_data.resources.objects {
        if !object.model_name.is_empty() {
            models.insert(object.model_name.clone());
        }
    }

    let mut model_texture_entries = 0usize;
    for model_name in &models {
        let model_file = format!("data\\model\\{model_name}");
        let Ok(model_bytes) = loader.get(&model_file) else {
            continue;
        };

        let mut reader: ByteReader = ByteReader::with_default_metadata::<GenericFormatMetadata>(&model_bytes);
        let Ok(model_data) = ModelData::from_bytes(&mut reader) else {
            continue;
        };

        for texture in &model_data.texture_names {
            textures.insert(texture_path(&texture.inner));
            model_texture_entries += 1;
        }

        for node in &model_data.nodes {
            for texture in &node.texture_names {
                textures.insert(texture_path(&texture.inner));
                model_texture_entries += 1;
            }
        }
    }

    fs::create_dir_all(output).map_err(|error| format!("{}: {error}", output.display()))?;

    let mut total_bytes = 0u64;
    let mut written = 0usize;
    for texture in &textures {
        match write_file(&loader, texture, output) {
            Ok(bytes) => {
                total_bytes += bytes;
                written += 1;
            }
            Err(error) => eprintln!("warning: {error}"),
        }
    }

    Ok(WorldTextureDump {
        map: map.to_owned(),
        ground_textures: ground_data.textures.len(),
        models: models.len(),
        model_texture_entries,
        unique_textures: textures.len(),
        written,
        total_bytes,
    })
}
