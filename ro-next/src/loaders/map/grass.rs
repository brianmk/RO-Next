//! Procedural grass blades on GND tiles whose own ground texture is grass.
//!
//! This is the "real grass" layer: solid tapered triangles scattered over grassy
//! tiles, coloured from the tile's own texture and swayed by the existing
//! `wind_affinity` vertex attribute (the model shader already animates it).
//!
//! No texture, no alpha: a blade is geometry, so it needs neither a blend pass
//! nor sorting. The opaque pipeline culls back faces, so every blade is emitted
//! twice with reversed winding.
//!
//! Which tiles get grass is decided per tile, from the texel under the tile's
//! centre in that tile's own ground texture (the same idea the classic client
//! mods use: paving is grey stone with green joints, lawns are green overall).
//! Calibrated on the real Prontera set: paving reads 0.01–0.07, fields 0.52–0.74,
//! dirt 0.0 — so the threshold sits at 0.5.
//!
//! Density comes from `RO_NEXT_GRASS` (`0`/unset = off, `1..=64` blades per
//! tile); `RO_NEXT_GRASS_FORCE=1` puts grass on every tile, which is how the
//! layer is verified on maps without meadows.

use cgmath::{Point3, Vector2, Vector3};
use image::RgbaImage;
use ragnarok_formats::map::{GroundData, GroundTile, SurfaceType};
use smallvec::smallvec_inline;

use crate::graphics::{Color, NativeModelVertex};
use crate::loaders::map::terrain::TerrainData;
use crate::loaders::map::vertices::{Heights, get_tile_height_at, tile_surface_index};
use crate::loaders::TextureLoader;

/// Environment variable that selects the number of blades per tile.
pub const GRASS_ENVIRONMENT_VARIABLE: &str = "RO_NEXT_GRASS";
/// Environment variable that puts grass on every tile (verification aid).
pub const GRASS_FORCE_ENVIRONMENT_VARIABLE: &str = "RO_NEXT_GRASS_FORCE";

/// A tile's texture texel must be at least this green to grow grass.
const GRASS_GREENNESS_THRESHOLD: f32 = 0.5;

/// `GraphicsSettings::grass_detail`, mirrored into an atomic so the map loader
/// thread does not need the client state.
static GRASS_DETAIL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_detail(blades_per_tile: u32) {
    GRASS_DETAIL.store(blades_per_tile, std::sync::atomic::Ordering::Relaxed);
}

pub fn detail() -> u32 {
    GRASS_DETAIL.load(std::sync::atomic::Ordering::Relaxed)
}

const GROUND_TILE_SIZE: f32 = crate::loaders::map::GROUND_TILE_SIZE;

#[derive(Debug, Clone, Copy)]
pub struct GrassConfig {
    pub blades_per_tile: u32,
    pub force: bool,
}

impl GrassConfig {
    /// The environment variable wins (test harness), then the graphics setting
    /// (`GraphicsSettings::grass_detail`).
    pub fn requested() -> Option<Self> {
        let blades_per_tile = match std::env::var(GRASS_ENVIRONMENT_VARIABLE).ok().and_then(|value| value.trim().parse::<u32>().ok()) {
            Some(value) => value,
            None => detail(),
        }
        .min(64);

        if blades_per_tile == 0 {
            return None;
        }

        let force = std::env::var(GRASS_FORCE_ENVIRONMENT_VARIABLE)
            .map(|value| matches!(value.trim(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false);

        Some(Self { blades_per_tile, force })
    }
}

/// How green a texel is, 0 (stone) to 1 (lawn). Ratios rather than absolute
/// channels, so a shadowed lawn still counts as grass.
pub fn greenness(red: f32, green: f32, blue: f32) -> f32 {
    let by_red = (green / red.max(1e-4) - 0.96) / 0.05;
    let by_blue = (green / blue.max(1e-4) - 1.08) / 0.08;
    let by_light = (green - 0.08) / 0.04;

    by_red.min(by_blue).min(by_light).clamp(0.0, 1.0)
}

fn sample_texel(image: &RgbaImage, u: f32, v: f32) -> (f32, f32, f32) {
    let width = image.width().max(1);
    let height = image.height().max(1);
    let x = ((u.rem_euclid(1.0) * width as f32) as u32).min(width - 1);
    let y = ((v.rem_euclid(1.0) * height as f32) as u32).min(height - 1);
    let pixel = image.get_pixel(x, y).0;

    (
        f32::from(pixel[0]) / 255.0,
        f32::from(pixel[1]) / 255.0,
        f32::from(pixel[2]) / 255.0,
    )
}

/// Deterministic hash so the same tile always grows the same blades.
fn hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^= value >> 16;
    value
}

fn random_between(seed: u32, index: u32, low: f32, high: f32) -> f32 {
    let unit = (hash(seed.wrapping_add(index.wrapping_mul(0x9e37_79b9))) & 0xffff) as f32 / 65535.0;
    low + (high - low) * unit
}

fn smooth_step(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn ground_height(tile: &GroundTile, u: f32, v: f32) -> f32 {
    let south_west = get_tile_height_at(tile, Heights::SouthWest);
    let south_east = get_tile_height_at(tile, Heights::SouthEast);
    let north_west = get_tile_height_at(tile, Heights::NorthWest);
    let north_east = get_tile_height_at(tile, Heights::NorthEast);

    let south = south_west + (south_east - south_west) * u;
    let north = north_west + (north_east - north_west) * u;

    south + (north - south) * v
}

#[allow(clippy::too_many_arguments)]
fn push_quad(
    vertices: &mut Vec<NativeModelVertex>,
    base_left: Point3<f32>,
    base_right: Point3<f32>,
    tip: Point3<f32>,
    root_color: Color,
    tip_color: Color,
    sway: f32,
    texture_index: i32,
) {
    // Double sided: the opaque pipeline culls back faces.
    for reversed in [false, true] {
        let (first, second) = match reversed {
            false => (base_left, base_right),
            true => (base_right, base_left),
        };

        let normal = NativeModelVertex::calculate_normal(first, second, tip).unwrap_or(Vector3::new(0.0, -1.0, 0.0));

        vertices.push(NativeModelVertex::new(
            first,
            normal,
            Vector2::new(0.0, 0.0),
            texture_index,
            root_color,
            0.0,
            smallvec_inline![0; 3],
        ));
        vertices.push(NativeModelVertex::new(
            second,
            normal,
            Vector2::new(0.0, 0.0),
            texture_index,
            root_color,
            0.0,
            smallvec_inline![0; 3],
        ));
        vertices.push(NativeModelVertex::new(
            tip,
            normal,
            Vector2::new(0.0, 0.0),
            texture_index,
            tip_color,
            sway,
            smallvec_inline![0; 3],
        ));
    }
}

/// Appends grass blades to the ground mesh; `texture_index` points at the white
/// texture the caller registered for vertex-coloured geometry.
pub fn generate_blades(
    ground_data: &GroundData,
    config: GrassConfig,
    texture_loader: &TextureLoader,
    texture_index: i32,
    terrain: Option<&TerrainData>,
) -> Vec<NativeModelVertex> {
    let width = ground_data.width as usize;
    let mut vertices = Vec::new();
    let mut images: Vec<Option<RgbaImage>> = vec![None; ground_data.textures.len()];
    let mut tiles_with_grass = 0usize;

    for (tile_index, tile) in ground_data.ground_tiles.iter().enumerate() {
        let surface_index = tile_surface_index(tile, SurfaceType::Top);

        if surface_index.is_negative() {
            continue;
        }

        let Some(surface) = ground_data.surfaces.get(surface_index as usize) else {
            continue;
        };

        let texture = surface.texture_index.max(0) as usize;

        // The tessellated ground is displaced by the height map; blades have to
        // sit on the displaced surface or they end up buried in it.
        let amplitude = terrain.and_then(|terrain| terrain.amplitudes.get(texture)).copied().unwrap_or(0.0);
        let heightmap = terrain.and_then(|terrain| terrain.heightmaps.get(texture).and_then(Option::as_ref));

        // The texel under the tile's centre decides, so a texture that is half
        // stone and half lawn only grows grass on its lawn half.
        let center_u = (surface.u[0] + surface.u[1] + surface.u[2] + surface.u[3]) * 0.25;
        let center_v = (surface.v[0] + surface.v[1] + surface.v[2] + surface.v[3]) * 0.25;

        let color = match images.get_mut(texture) {
            Some(slot) => {
                if slot.is_none() {
                    let name = ground_data.textures.get(texture).map(String::as_str).unwrap_or_default();
                    *slot = texture_loader.load_texture_data(name).ok().map(|(image, _)| image);
                }

                slot.as_ref().and_then(|image| {
                    let (red, green, blue) = sample_texel(image, center_u, center_v);
                    let score = greenness(red, green, blue);

                    (config.force || score >= GRASS_GREENNESS_THRESHOLD).then_some(Color {
                        red: red * 0.92,
                        green: green * 1.05,
                        blue: blue * 0.9,
                        alpha: 1.0,
                    })
                })
            }
            None => None,
        };

        let Some(base_color) = color else {
            continue;
        };

        tiles_with_grass += 1;

        let tile_x = tile_index % width;
        let tile_y = tile_index / width;
        let seed = hash((tile_x as u32).wrapping_mul(73_856_093) ^ (tile_y as u32).wrapping_mul(19_349_663));

        for blade in 0..config.blades_per_tile {
            let u = random_between(seed, blade * 8 + 1, 0.15, 0.85);
            let v = random_between(seed, blade * 8 + 2, 0.15, 0.85);
            let height = random_between(seed, blade * 8 + 3, 1.5, 3.5);
            let half_width = random_between(seed, blade * 8 + 4, 0.06, 0.14);
            let angle = random_between(seed, blade * 8 + 5, 0.0, std::f32::consts::TAU);
            let lean = random_between(seed, blade * 8 + 6, 0.2, 0.55);
            let brightness = random_between(seed, blade * 8 + 7, 0.8, 1.15);

            // Same bilinear weights the tessellation uses, so a blade lands on
            // the same displaced point the ground below it has.
            let w0 = (1.0 - u) * (1.0 - v);
            let w1 = u * (1.0 - v);
            let w2 = u * v;
            let w3 = (1.0 - u) * v;
            let uv = Vector2::new(
                surface.u[0] * w0 + surface.u[1] * w1 + surface.u[3] * w2 + surface.u[2] * w3,
                surface.v[0] * w0 + surface.v[1] * w1 + surface.v[3] * w2 + surface.v[2] * w3,
            );
            let edge = u.min(1.0 - u).min(v).min(1.0 - v);
            let falloff = smooth_step(edge / 0.25);
            let offset = heightmap
                .map(|heightmap| (heightmap.sample(uv.x, uv.y) - 0.5) * 2.0 * amplitude * falloff)
                .unwrap_or(0.0);

            // y points down in map space.
            let ground_y = -ground_height(tile, u, v) - offset;
            let origin = Vector3::new(
                (tile_x as f32 + u) * GROUND_TILE_SIZE,
                ground_y,
                (tile_y as f32 + v) * GROUND_TILE_SIZE,
            );

            let side = Vector3::new(angle.cos(), 0.0, angle.sin()) * half_width;
            let lean_direction = Vector3::new((angle + 1.4).cos(), 0.0, (angle + 1.4).sin()) * (height * lean);

            let base_left = Point3::new(origin.x - side.x, origin.y, origin.z - side.z);
            let base_right = Point3::new(origin.x + side.x, origin.y, origin.z + side.z);
            let tip = Point3::new(origin.x + lean_direction.x, origin.y - height, origin.z + lean_direction.z);

            let root_color = Color {
                red: base_color.red * 0.55 * brightness,
                green: base_color.green * 0.6 * brightness,
                blue: base_color.blue * 0.5 * brightness,
                alpha: 1.0,
            };
            let tip_color = Color {
                red: (base_color.red * 1.25 * brightness).min(1.0),
                green: (base_color.green * 1.2 * brightness).min(1.0),
                blue: (base_color.blue * 1.1 * brightness).min(1.0),
                alpha: 1.0,
            };

            let sway = 0.18 * height * lean;

            push_quad(
                &mut vertices,
                base_left,
                base_right,
                tip,
                root_color,
                tip_color,
                sway,
                texture_index,
            );
        }
    }

    crate::logging::log_info!(
        "grass: {} blades on {} tiles ({} per tile)",
        vertices.len() / 6,
        tiles_with_grass,
        config.blades_per_tile
    );

    vertices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greenness_separates_lawns_from_paving() {
        // Calibrated on the real Prontera textures: paving 0.01-0.07, lawns 0.5+.
        assert!(greenness(0.55, 0.53, 0.50) < 0.2, "grey stone must not count as grass");
        assert!(greenness(0.42, 0.55, 0.22) > 0.9, "a lawn texel must count as grass");
        assert!(greenness(0.50, 0.20, 0.20) < 0.1, "red-brown dirt must not count");
    }

    #[test]
    fn a_blade_is_double_sided_and_sways_only_at_the_tip() {
        let mut vertices = Vec::new();
        let root = Color::WHITE;
        let tip = Color::BLACK;

        push_quad(
            &mut vertices,
            Point3::new(-0.05, 0.0, 0.0),
            Point3::new(0.05, 0.0, 0.0),
            Point3::new(0.0, -0.6, 0.1),
            root,
            tip,
            0.08,
            0,
        );

        assert_eq!(vertices.len(), 6, "two triangles for two-sided rendering");
        assert_eq!(vertices.iter().filter(|vertex| vertex.wind_affinity > 0.0).count(), 2);
        assert!(vertices.iter().all(|vertex| vertex.position[1] <= 0.0));

        // The two copies face opposite ways so the culled back face is the only
        // one that can disappear; both are visible from one side each.
        let front = vertices[0].normal;
        let back = vertices[3].normal;
        for axis in 0..3 {
            assert!((front[axis] + back[axis]).abs() < 1e-5, "the copies must be mirror normals");
        }
    }

    #[test]
    fn texel_sampling_wraps() {
        let image = image::ImageBuffer::from_fn(2, 2, |x, y| {
            image::Rgba([if x == 0 && y == 0 { 255 } else { 0 }, 0, 0, 255])
        });

        let (red, _, _) = sample_texel(&image, 0.0, 0.0);
        let (wrapped_red, _, _) = sample_texel(&image, 1.0, 1.0);

        assert!((red - wrapped_red).abs() < 1e-6);
    }
}
