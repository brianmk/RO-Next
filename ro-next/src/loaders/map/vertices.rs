use cgmath::{Point3, Vector2, Vector3};
use ragnarok_formats::map::{GatData, GroundData, GroundTile, Surface, SurfaceType};
use smallvec::smallvec_inline;

use super::terrain::{TerrainData, TerrainHeightmap};
use crate::graphics::{Color, ModelVertex, NativeModelVertex, PickerTarget, TileVertex, reduce_vertices};
use crate::loaders::map::{GAT_TILE_SIZE, GROUND_TILE_SIZE};
use crate::loaders::{TextureSetBuilder, TextureSetTexture, smooth_ground_normals};

#[derive(Copy, Clone, Debug)]
pub enum Heights {
    SouthWest,
    SouthEast,
    NorthWest,
    NorthEast,
}

/// Lightmap corner samples of an 8x8 GND lightmap (classic client
/// `GroundLightmapSet::Build`, `GroundLightmaps.cpp`): (1,1), (5,1), (1,5),
/// (5,5) of the 8x8 grid.
const LIGHTMAP_CORNER_SAMPLES: [[usize; 2]; 4] = [[1, 1], [5, 1], [1, 5], [5, 5]];

/// Decoded color of one corner of a GND lightmap, in linear RGB.
///
/// The GND 1.7+ lightmap is a sequence of `width * height / 64` 256-byte
/// lightmaps. Inside one lightmap the first quarter is the alpha channel and
/// the remaining three quarters are the RGB channels; a corner color is the
/// classic `(rgb / 128) + alpha` light contribution, normalized to `1.0`.
/// Returns `None` when the data set carries no lightmap data for the surface.
fn lightmap_corner_color(ground_data: &GroundData, light_map_index: i16, corner: usize) -> Option<Color> {
    if light_map_index < 0 {
        return None;
    }

    let data = ground_data.light_map_data.as_deref()?;
    let width = usize::try_from(ground_data.light_map_width).ok()?;
    let height = usize::try_from(ground_data.light_map_height).ok()?;
    if width == 0 || height == 0 {
        return None;
    }

    let light_map_count = usize::try_from(ground_data.light_map_count).ok()?;
    let index = usize::try_from(light_map_index).ok()?;
    if index >= light_map_count {
        return None;
    }

    let pixels = width.checked_mul(height)?;
    let per_map = pixels.checked_mul(4)?;
    let start = index.checked_mul(per_map)?;
    let map = data.get(start..start.checked_add(per_map)?)?;

    decode_lightmap_corner(map, width, height, corner)
}

/// Decodes one corner of a single 256-byte GND lightmap.
///
/// The first quarter of the lightmap is the alpha channel and the remaining
/// three quarters are the RGB channels. `GroundGeometry::InitializeLighting`
/// uses `rgb * 0.0078125 (= /128) + alpha` and normalizes the brightest channel
/// to `1.0`.
fn decode_lightmap_corner(map: &[u8], width: usize, height: usize, corner: usize) -> Option<Color> {
    if width == 0 || height == 0 {
        return None;
    }

    let pixels = width.checked_mul(height)?;
    if map.len() < pixels.checked_mul(4)? {
        return None;
    }

    // The official client samples the inset corners of the 8x8 lightmap; the
    // CPU vertex-color approximation maps the four samples to the surface
    // corners (south-west, south-east, north-west, north-east).
    let [sample_x, sample_y] = LIGHTMAP_CORNER_SAMPLES[corner.min(3)];
    let x = (sample_x * width / 8).min(width - 1);
    let y = (sample_y * height / 8).min(height - 1);
    let pixel = y * width + x;

    let alpha = f32::from(*map.get(pixel)?) / 255.0;
    let red = f32::from(*map.get(pixels + pixel * 3)?) / 128.0 + alpha;
    let green = f32::from(*map.get(pixels + pixel * 3 + 1)?) / 128.0 + alpha;
    let blue = f32::from(*map.get(pixels + pixel * 3 + 2)?) / 128.0 + alpha;

    let largest = red.max(green).max(blue);
    if largest > 1.0 {
        Some(Color::rgb(red / largest, green / largest, blue / largest))
    } else {
        Some(Color::rgb(red, green, blue))
    }
}

/// Chunks per axis: a 16x16 tile block is 160 world units square, close enough
/// to a screenful that the swap between detail levels is not visible.
pub const CHUNK_TILES: usize = 16;

/// Grid resolution of the far LOD level (2x2 = 8 triangles per surface).
pub const FAR_SUBDIVISION: u32 = 2;

/// Chunks whose centre is closer than this to the camera use the near level.
pub const LOD_DISTANCE: f32 = 480.0;

/// Index/vertex range of one drawable piece of the ground.
#[derive(Debug, Clone, Copy)]
pub struct GroundRange {
    pub index_offset: u32,
    pub index_count: u32,
}

/// One spatial chunk of the ground with the two detail levels the renderer
/// picks from by distance.
#[derive(Debug, Clone, Copy)]
pub struct GroundChunk {
    pub centre: Vector3<f32>,
    pub near: GroundRange,
    pub far: GroundRange,
}

pub fn ground_vertices(
    ground_data: &GroundData,
    texture_set_builder: &mut TextureSetBuilder,
    terrain: Option<&TerrainData>,
    chunked: bool,
) -> (Vec<ModelVertex>, Vec<u32>, Vec<TextureSetTexture>, Vec<GroundChunk>) {
    let mut ground_normal_maps = 0usize;
    let mut ground_textures: Vec<TextureSetTexture> = ground_data
        .textures
        .iter()
        .map(|texture| {
            let albedo = texture_set_builder.register(texture);
            // Registered in lockstep so the normal array is indexed exactly
            // like the albedo array; a missing file becomes a flat normal.
            texture_set_builder.register_height(&super::terrain::height_map_path(texture));
            if texture_set_builder.register_normal(&super::terrain::normal_map_path(texture)) {
                ground_normal_maps += 1;
            }
            albedo
        })
        .collect();

    crate::logging::log_info!(
        "terrain: {} of {} ground textures have a normal map",
        ground_normal_maps,
        ground_data.textures.len()
    );

    let mut model_vertices: Vec<ModelVertex> = Vec::new();
    let mut model_indices: Vec<u32> = Vec::new();
    let mut terrain_surfaces = 0usize;
    let mut terrain_max_offset = 0.0f32;
    let mut chunks: Vec<GroundChunk> = Vec::new();

    match terrain {
        // Chunked LOD: every chunk is built twice, at the configured
        // subdivision (near) and at 2x2 (far). Both levels live in the same
        // buffers, so the renderer picks one with a plain index range.
        Some(terrain) if chunked => {
            let chunk_grid = (
                (ground_data.width as usize).div_ceil(CHUNK_TILES),
                (ground_data.height as usize).div_ceil(CHUNK_TILES),
            );

            for chunk_y in 0..chunk_grid.1 {
                for chunk_x in 0..chunk_grid.0 {
                    let near = emit_ground(
                        ground_data,
                        Some(terrain),
                        terrain.subdivision,
                        Some((chunk_x, chunk_y)),
                        &ground_textures,
                        &mut model_vertices,
                        &mut model_indices,
                        &mut terrain_surfaces,
                        &mut terrain_max_offset,
                    );
                    let far = emit_ground(
                        ground_data,
                        Some(terrain),
                        FAR_SUBDIVISION,
                        Some((chunk_x, chunk_y)),
                        &ground_textures,
                        &mut model_vertices,
                        &mut model_indices,
                        &mut terrain_surfaces,
                        &mut terrain_max_offset,
                    );

                    let half = CHUNK_TILES as f32 * GROUND_TILE_SIZE * 0.5;
                    let centre = Vector3::new(
                        chunk_x as f32 * CHUNK_TILES as f32 * GROUND_TILE_SIZE + half,
                        0.0,
                        chunk_y as f32 * CHUNK_TILES as f32 * GROUND_TILE_SIZE + half,
                    );

                    chunks.push(GroundChunk { centre, near, far });
                }
            }
        }
        other => {
            emit_ground(
                ground_data,
                other,
                other.map(|terrain| terrain.subdivision).unwrap_or(0),
                None,
                &ground_textures,
                &mut model_vertices,
                &mut model_indices,
                &mut terrain_surfaces,
                &mut terrain_max_offset,
            );
        }
    }

    if terrain_surfaces > 0 {
        crate::logging::log_info!(
            "terrain: tessellated {} surfaces, largest height map offset {:.3} world units, {} LOD chunks",
            terrain_surfaces,
            terrain_max_offset,
            chunks.len()
        );
    }

    // Grass is appended to the same buffers and is always drawn; its range is
    // not part of any chunk.
    if let Some(config) = super::grass::GrassConfig::requested() {
        let blades = super::grass::generate_blades(ground_data, config, texture_set_builder.texture_loader(), 0, terrain);

        if !blades.is_empty() {
            let white = texture_set_builder.register_solid_white();
            let mut blades = blades;
            for vertex in &mut blades {
                vertex.texture_index = white.index;
            }

            // The white texture has to be part of the mapping before the blades
            // are converted, since they carry its index.
            ground_textures.push(white);

            let grass = NativeModelVertex::convert_to_model_vertices(blades, Some(&ground_textures));
            let (reduced, indices) = reduce_vertices(&grass);
            let base_vertex = model_vertices.len() as u32;
            model_vertices.extend(reduced);
            model_indices.extend(indices.into_iter().map(|index| index + base_vertex));
        }
    }

    (model_vertices, model_indices, ground_textures, chunks)
}

/// Builds one drawable piece of ground, appends it to the shared buffers and
/// returns its range.
#[allow(clippy::too_many_arguments)]
fn emit_ground(
    ground_data: &GroundData,
    terrain: Option<&TerrainData>,
    subdivision: u32,
    chunk: Option<(usize, usize)>,
    ground_textures: &[TextureSetTexture],
    model_vertices: &mut Vec<ModelVertex>,
    model_indices: &mut Vec<u32>,
    terrain_surfaces: &mut usize,
    terrain_max_offset: &mut f32,
) -> GroundRange {
    let mut vertices = Vec::new();
    build_ground_tiles(
        ground_data,
        terrain,
        subdivision,
        chunk,
        &mut vertices,
        ground_textures,
        terrain_surfaces,
        terrain_max_offset,
    );

    smooth_ground_normals(&mut vertices);

    let mesh = NativeModelVertex::convert_to_model_vertices(vertices, Some(ground_textures));
    let (reduced, indices) = reduce_vertices(&mesh);

    let base_vertex = model_vertices.len() as u32;
    let index_offset = model_indices.len() as u32;
    let index_count = indices.len() as u32;

    model_vertices.extend(reduced);
    model_indices.extend(indices.into_iter().map(|index| index + base_vertex));

    GroundRange { index_offset, index_count }
}

#[allow(clippy::too_many_arguments)]
fn build_ground_tiles(
    ground_data: &GroundData,
    terrain: Option<&TerrainData>,
    subdivision: u32,
    chunk: Option<(usize, usize)>,
    vertices: &mut Vec<NativeModelVertex>,
    ground_textures: &[TextureSetTexture],
    terrain_surfaces: &mut usize,
    terrain_max_offset: &mut f32,
) {
    let width = ground_data.width as usize;
    let ground_tiles = &ground_data.ground_tiles;

    for (index, current_tile) in ground_tiles.iter().enumerate() {
        let tile_x = index % width;
        let tile_y = index / width;

        // Chunked LOD: only the tiles of the requested chunk.
        if let Some((chunk_x, chunk_y)) = chunk
            && (tile_x / CHUNK_TILES != chunk_x || tile_y / CHUNK_TILES != chunk_y)
        {
            continue;
        }

        for surface_type in [SurfaceType::North, SurfaceType::East, SurfaceType::Top] {
            let surface_index = tile_surface_index(current_tile, surface_type);

            if surface_index.is_negative() {
                continue;
            }

            let surface_alignment = tile_surface_alignment(surface_type);

            let position = |alignment_index: usize, tile_for_height: &GroundTile| {
                let (surface_offset, surface_height) = surface_alignment[alignment_index];
                let height = get_tile_height_at(tile_for_height, surface_height);
                Point3::new(
                    (tile_x + surface_offset.x) as f32 * GROUND_TILE_SIZE,
                    -height,
                    (tile_y + surface_offset.y) as f32 * GROUND_TILE_SIZE,
                )
            };

            let (first_position, second_position, third_position, fourth_position) = match surface_type {
                SurfaceType::North | SurfaceType::East => {
                    let neighbor_tile_index = neighbor_tile_index(surface_type);

                    let neighbor_x = tile_x + neighbor_tile_index.x;
                    let neighbor_y = tile_y + neighbor_tile_index.y;

                    let Some(neighbor_tile) = ground_tiles.get(neighbor_x + neighbor_y * width) else {
                        continue;
                    };

                    (
                        position(0, current_tile),
                        position(1, current_tile),
                        position(2, neighbor_tile),
                        position(3, neighbor_tile),
                    )
                }
                SurfaceType::Top => (
                    position(0, current_tile),
                    position(1, current_tile),
                    position(2, current_tile),
                    position(3, current_tile),
                ),
            };

            let first_normal = NativeModelVertex::calculate_normal(first_position, second_position, third_position).map(upward);
            let second_normal = NativeModelVertex::calculate_normal(third_position, second_position, fourth_position).map(upward);

            let ground_surface = &ground_data.surfaces[surface_index as usize];

            let (first_texture_coordinates, second_texture_coordinates, third_texture_coordinates, fourth_texture_coordinates) =
                map_texture_coordinates(ground_textures, ground_surface);

            let neighbor_color = |x_offset: usize, y_offset: usize| {
                let Some(neighbor_tile) = ground_tiles.get(tile_x + x_offset + (tile_y + y_offset) * width) else {
                    return ground_surface.color.into();
                };

                // FIX: It is almost certainly incorrect to use the top face in all cases.
                let neighbor_surface_index = tile_surface_index(neighbor_tile, SurfaceType::Top);
                let Some(neighbor_surface) = ground_data.surfaces.get(neighbor_surface_index as usize) else {
                    return ground_surface.color.into();
                };

                neighbor_surface.color.into()
            };

            let color_east = neighbor_color(1, 0);
            let color_north_east = neighbor_color(1, 1);
            let color_north = neighbor_color(0, 1);

            // GND lightmaps: the decoded corner light of the surface's lightmap is
            // carried as a separate per-vertex factor instead of being multiplied
            // into the surface colour. The renderer decides at runtime how much of
            // it to apply (see `ModelVertex::baked_light`), so the authored
            // darkening stays available without forcing the sun shadow that the
            // map editor baked onto a sun that now moves across the sky.
            let light_map_index = ground_surface.light_map_index;
            let corner_baked = |corner: usize| match lightmap_corner_color(ground_data, light_map_index, corner) {
                Some(light) => Vector3::new(light.red, light.green, light.blue),
                None => Vector3::new(1.0, 1.0, 1.0),
            };

            let color_first = ground_surface.color.into();
            let color_second = color_east;
            let color_third = color_north;
            let color_fourth = color_north_east;

            let terrain_ao = terrain_ambient_occlusion(ground_tiles, width, tile_x, tile_y);

            let baked_first = corner_baked(0);
            let baked_second = corner_baked(1);
            let baked_third = corner_baked(2);
            let baked_fourth = corner_baked(3);

            let neighbour_texture = |dx: isize, dy: isize| -> i32 {
                let nx = tile_x as isize + dx;
                let ny = tile_y as isize + dy;
                if nx < 0 || ny < 0 || nx >= width as isize || ny >= ground_data.height as isize {
                    return -1;
                }
                let neighbour_tile = &ground_tiles[nx as usize + ny as usize * width];
                let neighbour_surface = tile_surface_index(&neighbour_tile, SurfaceType::Top);
                if neighbour_surface.is_negative() {
                    return -1;
                }
                ground_data.surfaces[neighbour_surface as usize].texture_index as i32
            };
            let (terrain_mask, blend_texture_indices) = match surface_type {
                SurfaceType::Top => (
                    1.0,
                    [
                        neighbour_texture(-1, 0),
                        neighbour_texture(1, 0),
                        neighbour_texture(0, -1),
                        neighbour_texture(0, 1),
                    ],
                ),
                _ => (0.0, [-1; 4]),
            };

            // Terrain displacement: top surfaces are subdivided into a grid and
            // offset by their height map. Walls stay as two triangles; their
            // displacement would shear geometry that is already vertical.
            if let Some(terrain) = terrain
                && matches!(surface_type, SurfaceType::Top)
                && let Some(amplitude) = terrain.amplitudes.get(ground_surface.texture_index.max(0) as usize).copied()
                && amplitude > 0.0
                && let Some(Some(heightmap)) = terrain.heightmaps.get(ground_surface.texture_index.max(0) as usize)
            {
                *terrain_max_offset = (*terrain_max_offset).max(displacement_extent(heightmap, amplitude));
                *terrain_surfaces += 1;
                push_tessellated_surface(
                    vertices,
                    subdivision,
                    amplitude,
                    heightmap,
                    [first_position, second_position, third_position, fourth_position],
                    [
                        first_texture_coordinates,
                        second_texture_coordinates,
                        third_texture_coordinates,
                        fourth_texture_coordinates,
                    ],
                    [color_first, color_second, color_third, color_fourth],
                    [baked_first, baked_second, baked_third, baked_fourth],
                    ground_surface.texture_index as i32,
                    terrain_mask,
                    blend_texture_indices,
                );
                continue;
            }

            if let Some(first_normal) = first_normal {
                vertices.push(
                    NativeModelVertex::new(
                        first_position,
                        first_normal,
                        first_texture_coordinates,
                        ground_surface.texture_index as i32,
                        color_first,
                        0.0,
                        smallvec_inline![0;3],
                    )
                    .with_baked_light(baked_first)
                        .with_ambient_occlusion(terrain_ao)
                        .with_terrain_blend(terrain_mask, blend_texture_indices),
                );
                vertices.push(
                    NativeModelVertex::new(
                        second_position,
                        first_normal,
                        second_texture_coordinates,
                        ground_surface.texture_index as i32,
                        color_second,
                        0.0,
                        smallvec_inline![0;3],
                    )
                    .with_baked_light(baked_second)
                        .with_ambient_occlusion(terrain_ao)
                        .with_terrain_blend(terrain_mask, blend_texture_indices),
                );
                vertices.push(
                    NativeModelVertex::new(
                        third_position,
                        first_normal,
                        third_texture_coordinates,
                        ground_surface.texture_index as i32,
                        color_third,
                        0.0,
                        smallvec_inline![0;3],
                    )
                    .with_baked_light(baked_third)
                        .with_ambient_occlusion(terrain_ao)
                        .with_terrain_blend(terrain_mask, blend_texture_indices),
                );
            }

            if let Some(second_normal) = second_normal {
                vertices.push(
                    NativeModelVertex::new(
                        third_position,
                        second_normal,
                        third_texture_coordinates,
                        ground_surface.texture_index as i32,
                        color_third,
                        0.0,
                        smallvec_inline![0;3],
                    )
                    .with_baked_light(baked_third)
                    .with_ambient_occlusion(terrain_ao)
                    .with_terrain_blend(terrain_mask, blend_texture_indices),
                );
                vertices.push(
                    NativeModelVertex::new(
                        second_position,
                        second_normal,
                        second_texture_coordinates,
                        ground_surface.texture_index as i32,
                        color_second,
                        0.0,
                        smallvec_inline![0;3],
                    )
                    .with_baked_light(baked_second)
                    .with_ambient_occlusion(terrain_ao)
                    .with_terrain_blend(terrain_mask, blend_texture_indices),
                );
                vertices.push(
                    NativeModelVertex::new(
                        fourth_position,
                        second_normal,
                        fourth_texture_coordinates,
                        ground_surface.texture_index as i32,
                        color_fourth,
                        0.0,
                        smallvec_inline![0;3],
                    )
                    .with_baked_light(baked_fourth)
                        .with_ambient_occlusion(terrain_ao)
                        .with_terrain_blend(terrain_mask, blend_texture_indices),
                );
            }
        }
    }
}
/// Linear mapping to inset texture coordinates by half a pixel on each edge to
/// counter texture bleeding.
fn map_texture_coordinates(
    ground_textures: &[TextureSetTexture],
    ground_surface: &Surface,
) -> (Vector2<f32>, Vector2<f32>, Vector2<f32>, Vector2<f32>) {
    let texture = ground_textures[ground_surface.texture_index as usize];

    let half_pixel_width = 0.5 / texture.width as f32;
    let half_pixel_height = 0.5 / texture.height as f32;

    let first_texture_coordinates = Vector2::new(
        half_pixel_width + ground_surface.u[0] * (1.0 - 2.0 * half_pixel_width),
        half_pixel_height + ground_surface.v[0] * (1.0 - 2.0 * half_pixel_height),
    );
    let second_texture_coordinates = Vector2::new(
        half_pixel_width + ground_surface.u[1] * (1.0 - 2.0 * half_pixel_width),
        half_pixel_height + ground_surface.v[1] * (1.0 - 2.0 * half_pixel_height),
    );
    let third_texture_coordinates = Vector2::new(
        half_pixel_width + ground_surface.u[2] * (1.0 - 2.0 * half_pixel_width),
        half_pixel_height + ground_surface.v[2] * (1.0 - 2.0 * half_pixel_height),
    );
    let fourth_texture_coordinates = Vector2::new(
        half_pixel_width + ground_surface.u[3] * (1.0 - 2.0 * half_pixel_width),
        half_pixel_height + ground_surface.v[3] * (1.0 - 2.0 * half_pixel_height),
    );

    (
        first_texture_coordinates,
        second_texture_coordinates,
        third_texture_coordinates,
        fourth_texture_coordinates,
    )
}

pub fn generate_tile_vertices(gat_data: &mut GatData) -> (Vec<ModelVertex>, Vec<u32>, Vec<TileVertex>, Vec<u32>) {
    #[allow(unused_mut)]
    let mut tile_vertices = Vec::new();
    let mut tile_picker_vertices = Vec::new();

    for tile in gat_data.tiles.iter_mut() {
        tile.southwest_corner_height = -tile.southwest_corner_height;
        tile.southeast_corner_height = -tile.southeast_corner_height;
        tile.northwest_corner_height = -tile.northwest_corner_height;
        tile.northeast_corner_height = -tile.northeast_corner_height;
    }

    let tile_picker_indices = gat_data
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, tile)| !tile.flags.is_empty())
        .flat_map(|(index, tile)| {
            let x = index % gat_data.map_width as usize;
            let y = index / gat_data.map_width as usize;

            let offset = Vector2::new(x as f32 * GAT_TILE_SIZE, y as f32 * GAT_TILE_SIZE);

            #[cfg(feature = "debug")]
            {
                const TILE_MESH_OFFSET: f32 = 0.9;

                let first_position = Point3::new(offset.x, tile.southwest_corner_height + TILE_MESH_OFFSET, offset.y);
                let second_position = Point3::new(
                    offset.x + GAT_TILE_SIZE,
                    tile.southeast_corner_height + TILE_MESH_OFFSET,
                    offset.y,
                );
                let third_position = Point3::new(
                    offset.x,
                    tile.northwest_corner_height + TILE_MESH_OFFSET,
                    offset.y + GAT_TILE_SIZE,
                );
                let fourth_position = Point3::new(
                    offset.x + GAT_TILE_SIZE,
                    tile.northeast_corner_height + TILE_MESH_OFFSET,
                    offset.y + GAT_TILE_SIZE,
                );

                let first_normal = NativeModelVertex::calculate_normal(first_position, second_position, third_position);
                let second_normal = NativeModelVertex::calculate_normal(third_position, second_position, fourth_position);

                let tile_type_index = TryInto::<u8>::try_into(tile.flags).unwrap() as usize;

                let first_texture_coordinates = Vector2::new(0.0, 1.0);
                let second_texture_coordinates = Vector2::new(1.0, 1.0);
                let third_texture_coordinates = Vector2::new(0.0, 0.0);
                let fourth_texture_coordinates = Vector2::new(1.0, 0.0);

                if let Some(first_normal) = first_normal {
                    tile_vertices.push(ModelVertex::new(
                        first_position,
                        first_normal,
                        first_texture_coordinates,
                        Color::WHITE,
                        tile_type_index as i32,
                        0.0,
                    ));
                    tile_vertices.push(ModelVertex::new(
                        second_position,
                        first_normal,
                        second_texture_coordinates,
                        Color::WHITE,
                        tile_type_index as i32,
                        0.0,
                    ));
                    tile_vertices.push(ModelVertex::new(
                        third_position,
                        first_normal,
                        third_texture_coordinates,
                        Color::WHITE,
                        tile_type_index as i32,
                        0.0,
                    ));
                }

                if let Some(second_normal) = second_normal {
                    tile_vertices.push(ModelVertex::new(
                        third_position,
                        second_normal,
                        third_texture_coordinates,
                        Color::WHITE,
                        tile_type_index as i32,
                        0.0,
                    ));
                    tile_vertices.push(ModelVertex::new(
                        second_position,
                        second_normal,
                        second_texture_coordinates,
                        Color::WHITE,
                        tile_type_index as i32,
                        0.0,
                    ));
                    tile_vertices.push(ModelVertex::new(
                        fourth_position,
                        second_normal,
                        fourth_texture_coordinates,
                        Color::WHITE,
                        tile_type_index as i32,
                        0.0,
                    ));
                }
            }

            let first_position = Point3::new(offset.x, tile.southwest_corner_height, offset.y);
            let second_position = Point3::new(offset.x + GAT_TILE_SIZE, tile.southeast_corner_height, offset.y);
            let third_position = Point3::new(offset.x, tile.northwest_corner_height, offset.y + GAT_TILE_SIZE);
            let fourth_position = Point3::new(offset.x + GAT_TILE_SIZE, tile.northeast_corner_height, offset.y + GAT_TILE_SIZE);

            let (_, color) = PickerTarget::Tile { x: x as u16, y: y as u16 }.into();

            let offset = tile_picker_vertices.len() as u32;

            tile_picker_vertices.push(TileVertex::new(first_position, color));
            tile_picker_vertices.push(TileVertex::new(second_position, color));
            tile_picker_vertices.push(TileVertex::new(third_position, color));
            tile_picker_vertices.push(TileVertex::new(fourth_position, color));

            // Since the tile position is encoded in the vertex color, vertices of tiles
            // never share vertices, so we know the correct, minimal indices.
            [offset, offset + 1, offset + 2, offset + 2, offset + 1, offset + 3]
        })
        .collect();

    let (reduced_tile_vertices, tile_indices) = reduce_vertices(&tile_vertices);

    (reduced_tile_vertices, tile_indices, tile_picker_vertices, tile_picker_indices)
}

pub fn tile_surface_index(tile: &GroundTile, surface_type: SurfaceType) -> i32 {
    match surface_type {
        SurfaceType::North => tile.north_surface_index,
        SurfaceType::East => tile.east_surface_index,
        SurfaceType::Top => tile.top_surface_index,
    }
}

/// Cheap baked terrain ambient occlusion.
///
/// The classic GND lightmaps only contain the editor's static sun. This adds a
/// subtle sky-visibility factor from the tile height field: a tile surrounded
/// by higher ground is darkened, flat ground stays at 1.0. It deliberately
/// only touches the terrain (model) vertices; character/effect billboards are
/// rendered by a different shader and never receive AO.
///
/// Sampling the local height field is enough for the subtle contact darkening
/// RO's flat terrain needs; it is not a full ray-traced bake.
fn terrain_ambient_occlusion(ground_tiles: &[GroundTile], width: usize, tile_x: usize, tile_y: usize) -> f32 {
    let Some(tile) = ground_tiles.get(tile_x + tile_y * width) else {
        return 1.0;
    };

    let mean_height = |tile: &GroundTile| {
        (tile.southwest_corner_height + tile.southeast_corner_height + tile.northwest_corner_height + tile.northeast_corner_height) * 0.25
    };

    let centre = mean_height(tile);
    let mut occlusion = 0.0f32;

    // Three rings are enough to catch the lip of a cliff or a valley wall
    // without making the whole map look dirty. The falloff is distance based,
    // so nearby rises occlude much more than distant ones.
    for radius in 1i32..=3 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx == 0 && dy == 0 {
                    continue;
                }

                let nx = tile_x as i32 + dx;
                let ny = tile_y as i32 + dy;

                if nx < 0 || ny < 0 {
                    continue;
                }

                let Some(neighbor) = ground_tiles.get(nx as usize + ny as usize * width) else {
                    continue;
                };

                let distance = ((dx * dx + dy * dy) as f32).sqrt();
                let rise = (mean_height(neighbor) - centre).max(0.0);

                // 10 world units of rise is a strong wall; the 1/d falloff
                // keeps only the nearby geometry relevant.
                occlusion += (rise / (10.0 * distance)).min(1.0) / distance;
            }
        }
    }

    (1.0 / (1.0 + occlusion * 0.9)).clamp(0.55, 1.0)
}

pub fn get_tile_height_at(tile: &GroundTile, point: Heights) -> f32 {
    match point {
        Heights::SouthWest => tile.southwest_corner_height,
        Heights::SouthEast => tile.southeast_corner_height,
        Heights::NorthWest => tile.northwest_corner_height,
        Heights::NorthEast => tile.northeast_corner_height,
    }
}

pub fn tile_surface_alignment(surface_type: SurfaceType) -> [(Vector2<usize>, Heights); 4] {
    match surface_type {
        SurfaceType::North => [
            (Vector2::new(0, 1), Heights::NorthWest),
            (Vector2::new(1, 1), Heights::NorthEast),
            (Vector2::new(0, 1), Heights::SouthWest),
            (Vector2::new(1, 1), Heights::SouthEast),
        ],
        SurfaceType::East => [
            (Vector2::new(1, 1), Heights::NorthEast),
            (Vector2::new(1, 0), Heights::SouthEast),
            (Vector2::new(1, 1), Heights::NorthWest),
            (Vector2::new(1, 0), Heights::SouthWest),
        ],
        SurfaceType::Top => [
            (Vector2::new(0, 0), Heights::SouthWest),
            (Vector2::new(1, 0), Heights::SouthEast),
            (Vector2::new(0, 1), Heights::NorthWest),
            (Vector2::new(1, 1), Heights::NorthEast),
        ],
    }
}

pub fn neighbor_tile_index(surface_type: SurfaceType) -> Vector2<usize> {
    match surface_type {
        SurfaceType::North => Vector2::new(0, 1),
        SurfaceType::East => Vector2::new(1, 0),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use ragnarok_formats::map::GroundTile;

    use super::{decode_lightmap_corner, terrain_ambient_occlusion};

    fn lightmap(pixel_red: u8, alpha: u8) -> Vec<u8> {
        let mut map = vec![0u8; 64 * 4];
        // The alpha channel is the first 64 bytes.
        map[9] = alpha;
        // The RGB channels follow: 3 bytes per pixel.
        map[64 + 9 * 3] = pixel_red;
        map
    }

    fn flat_tile(height: f32) -> GroundTile {
        GroundTile {
            southwest_corner_height: height,
            southeast_corner_height: height,
            northwest_corner_height: height,
            northeast_corner_height: height,
            top_surface_index: 0,
            north_surface_index: 0,
            east_surface_index: 0,
        }
    }

    #[test]
    fn flat_terrain_has_no_ambient_occlusion() {
        let tiles: Vec<_> = (0..9 * 9).map(|_| flat_tile(10.0)).collect();
        let ao = terrain_ambient_occlusion(&tiles, 9, 4, 4);
        assert!((ao - 1.0).abs() < 0.001, "flat ground must stay at 1.0, got {ao}");
    }

    #[test]
    fn a_depression_is_darkened_and_bounded() {
        let mut tiles: Vec<_> = (0..9 * 9).map(|_| flat_tile(20.0)).collect();
        tiles[4 + 4 * 9] = flat_tile(0.0);

        let ao = terrain_ambient_occlusion(&tiles, 9, 4, 4);
        assert!(ao < 0.95, "a pit surrounded by higher ground must darken, got {ao}");
        assert!(ao >= 0.55, "the darkening must stay subtle, got {ao}");
    }

    #[test]
    fn decodes_the_official_corner_samples() {
        // 8x8 lightmap, corner 0 samples pixel (1,1) = 9, rgb 128 -> red 1.0.
        let color = decode_lightmap_corner(&lightmap(128, 0), 8, 8, 0).expect("8x8 lightmap must decode");
        assert!((color.red - 1.0).abs() < 0.001);
        assert!(color.green.abs() < 0.001);
        assert!(color.blue.abs() < 0.001);

        // The other corners sample (5,1), (1,5) and (5,5), which are black in
        // this fixture.
        for corner in 1..4 {
            let color = decode_lightmap_corner(&lightmap(128, 0), 8, 8, corner).unwrap();
            assert!(color.red.abs() < 0.001, "corner {corner} must be black");
        }
    }

    #[test]
    fn alpha_contributes_to_the_light() {
        // alpha = 255 alone already gives a white light contribution.
        let color = decode_lightmap_corner(&lightmap(0, 255), 8, 8, 0).unwrap();
        assert!((color.red - 1.0).abs() < 0.001);
        assert!((color.green - 1.0).abs() < 0.001);
        assert!((color.blue - 1.0).abs() < 0.001);
    }

    #[test]
    fn malformed_lightmaps_are_ignored() {
        assert!(decode_lightmap_corner(&[], 8, 8, 0).is_none());
        assert!(decode_lightmap_corner(&[0; 255], 8, 8, 0).is_none());
        assert!(decode_lightmap_corner(&[0; 256], 0, 8, 0).is_none());
    }
}

/// Width of the displacement fade at a tile border, in world units.
const BORDER_FALLOFF_WORLD: f32 = 0.75;

/// Ground normals must face up. `y` points down in map space, so a positive
/// `y` means the face is pointing at the sky's opposite side; some GND surfaces
/// are wound the other way round, which used to leave them lit from below (and
/// made the neighbourhood look randomly shaded after smoothing).
fn upward(normal: Vector3<f32>) -> Vector3<f32> {
    if normal.y > 0.0 { -normal } else { normal }
}

/// Largest displacement the given height map can produce, for diagnostics.
fn displacement_extent(heightmap: &TerrainHeightmap, amplitude: f32) -> f32 {
    let mut lowest = 1.0f32;
    let mut highest = 0.0f32;

    for step in 0..16 {
        for other in 0..16 {
            let sample = heightmap.sample(step as f32 / 16.0, other as f32 / 16.0);
            lowest = lowest.min(sample);
            highest = highest.max(sample);
        }
    }

    (highest - lowest).max(0.0) * amplitude
}

/// Emits one GND top surface as a displaced `subdivision x subdivision` grid.
///
/// The quad corners are `[south-west, south-east, north-west, north-east]` in
/// the winding the caller already uses, so the triangles match the flat path.
#[allow(clippy::too_many_arguments)]
fn push_tessellated_surface(
    vertices: &mut Vec<NativeModelVertex>,
    subdivision: u32,
    amplitude: f32,
    heightmap: &TerrainHeightmap,
    positions: [Point3<f32>; 4],
    texture_coordinates: [Vector2<f32>; 4],
    colors: [Color; 4],
    baked: [Vector3<f32>; 4],
    texture_index: i32,
    terrain_mask: f32,
    blend_texture_indices: [i32; 4],
) {
    let steps = subdivision.max(1);
    let stride = steps as usize + 1;
    let mut grid: Vec<GroundGridCell> = Vec::with_capacity(stride * stride);

    for j in 0..=steps {
        for i in 0..=steps {
            let a = i as f32 / steps as f32;
            let b = j as f32 / steps as f32;

            let w0 = (1.0 - a) * (1.0 - b);
            let w1 = a * (1.0 - b);
            let w2 = a * b;
            let w3 = (1.0 - a) * b;

            let position = Point3::new(
                positions[0].x * w0 + positions[1].x * w1 + positions[3].x * w2 + positions[2].x * w3,
                positions[0].y * w0 + positions[1].y * w1 + positions[3].y * w2 + positions[2].y * w3,
                positions[0].z * w0 + positions[1].z * w1 + positions[3].z * w2 + positions[2].z * w3,
            );
            let uv = texture_coordinates[0] * w0 + texture_coordinates[1] * w1 + texture_coordinates[3] * w2 + texture_coordinates[2] * w3;
            let color = Color {
                red: colors[0].red * w0 + colors[1].red * w1 + colors[3].red * w2 + colors[2].red * w3,
                green: colors[0].green * w0 + colors[1].green * w1 + colors[3].green * w2 + colors[2].green * w3,
                blue: colors[0].blue * w0 + colors[1].blue * w1 + colors[3].blue * w2 + colors[2].blue * w3,
                alpha: colors[0].alpha,
            };
            let baked_light = baked[0] * w0 + baked[1] * w1 + baked[3] * w2 + baked[2] * w3;

            // Fading the offset to zero at the border keeps every tile watertight
            // against a neighbour with another material and amplitude. The fade
            // used to span 25% of the tile (2.5 world units), which left a visible
            // flat ring on every tile and read as a plateau at material seams.
            // It now spans a fixed 0.75 world units instead, so only a thin ramp
            // remains near the seam no matter how fine the subdivision is.
            let edge = a.min(1.0 - a).min(b).min(1.0 - b);
            let falloff = smooth_step(edge * GROUND_TILE_SIZE / BORDER_FALLOFF_WORLD);

            let height = heightmap.sample(uv.x, uv.y);
            let offset = (height - 0.5) * 2.0 * amplitude * falloff;

            // y points down in map space, so "up" is a smaller y.
            grid.push(GroundGridCell {
                position: Point3::new(position.x, position.y - offset, position.z),
                texture_coordinates: uv,
                color,
                baked_light,
                terrain_mask,
                blend_texture_indices,
            });
        }
    }

    let cell = |i: usize, j: usize| grid[j * stride + i];
    // Lighting normal comes from the undisplaced GND surface. Computing it
    // from the displaced grid turns the height field into faceted, wave-like
    // diffuse bands under a low sun.
    let lighting_normal = NativeModelVertex::calculate_normal(positions[0], positions[1], positions[3])
        .map(upward)
        .unwrap_or(Vector3::new(0.0, -1.0, 0.0));

    for j in 0..steps as usize {
        for i in 0..steps as usize {
            let south_west = cell(i, j);
            let south_east = cell(i + 1, j);
            let north_west = cell(i, j + 1);
            let north_east = cell(i + 1, j + 1);

            push_ground_triangle(vertices, south_west, south_east, north_west, texture_index, lighting_normal);
            push_ground_triangle(vertices, north_west, south_east, north_east, texture_index, lighting_normal);
        }
    }
}

/// One grid sample of a tessellated ground surface, before it becomes a vertex.
///
/// The colour and the baked lightmap factor are interpolated separately: the
/// colour carries the surface tint, the factor carries how much light the map
/// editor baked onto it.
#[derive(Clone, Copy)]
struct GroundGridCell {
    position: Point3<f32>,
    texture_coordinates: Vector2<f32>,
    color: Color,
    baked_light: Vector3<f32>,
    terrain_mask: f32,
    blend_texture_indices: [i32; 4],
}

fn push_ground_triangle(
    vertices: &mut Vec<NativeModelVertex>,
    a: GroundGridCell,
    b: GroundGridCell,
    c: GroundGridCell,
    texture_index: i32,
    normal: Vector3<f32>,
) {

    for cell in [a, b, c] {
        vertices.push(
            NativeModelVertex::new(
                cell.position,
                normal,
                cell.texture_coordinates,
                texture_index,
                cell.color,
                0.0,
                smallvec_inline![0; 3],
            )
            .with_baked_light(cell.baked_light)
            .with_ambient_occlusion(1.0)
            .with_terrain_blend(cell.terrain_mask, cell.blend_texture_indices),
        );
    }
}

/// Smoothstep on a value already divided by its band width.
fn smooth_step(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod terrain_tests {
    use super::*;

    const CORNERS: [Point3<f32>; 4] = [
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(10.0, 0.0, 0.0),
        Point3::new(0.0, 0.0, 10.0),
        Point3::new(10.0, 0.0, 10.0),
    ];
    const UVS: [Vector2<f32>; 4] = [
        Vector2::new(0.0, 0.0),
        Vector2::new(1.0, 0.0),
        Vector2::new(0.0, 1.0),
        Vector2::new(1.0, 1.0),
    ];
    const COLORS: [Color; 4] = [Color::WHITE, Color::WHITE, Color::WHITE, Color::WHITE];
    const BAKED: [Vector3<f32>; 4] = [Vector3::new(1.0, 1.0, 1.0); 4];

    fn heightmap(texel: u8) -> TerrainHeightmap {
        let image = image::ImageBuffer::from_pixel(4, 4, image::Rgba([texel, texel, texel, 255]));
        TerrainHeightmap::from_rgba(&image)
    }

    #[test]
    fn subdivision_produces_a_grid_of_triangles() {
        let mut vertices = Vec::new();
        push_tessellated_surface(&mut vertices, 4, 0.0, &heightmap(128), CORNERS, UVS, COLORS, BAKED, 0, 0.0, [0; 4]);
        assert_eq!(vertices.len(), 6 * 4 * 4);
    }

    #[test]
    fn displacement_fades_out_at_the_surface_border() {
        let mut vertices = Vec::new();
        push_tessellated_surface(&mut vertices, 4, 2.0, &heightmap(255), CORNERS, UVS, COLORS, BAKED, 0, 0.0, [0; 4]);

        let mut border_flat = true;
        let mut displaced = false;
        for vertex in &vertices {
            let x = vertex.position[0];
            let z = vertex.position[2];
            let on_border = x <= 1e-4 || (x - 10.0).abs() <= 1e-4 || z <= 1e-4 || (z - 10.0).abs() <= 1e-4;
            if on_border && vertex.position[1].abs() > 1e-4 {
                border_flat = false;
            }
            if !on_border && vertex.position[1].abs() > 0.5 {
                displaced = true;
            }
        }

        assert!(border_flat, "the border must stay on the GAT plane so tiles cannot crack");
        assert!(displaced, "interior vertices must be displaced");
    }

    #[test]
    fn normals_stay_normalized() {
        let mut vertices = Vec::new();
        push_tessellated_surface(&mut vertices, 2, 1.0, &heightmap(200), CORNERS, UVS, COLORS, BAKED, 0, 0.0, [0; 4]);
        for vertex in &vertices {
            let length = (vertex.normal[0].powi(2) + vertex.normal[1].powi(2) + vertex.normal[2].powi(2)).sqrt();
            assert!((length - 1.0).abs() < 1e-4);
        }
    }
}
