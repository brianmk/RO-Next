//! Ground cast circle.
//!
//! The original client shows a hard-coded, ground-aligned circle below the
//! caster while a skill with a cast time is being cast. It is not one of the
//! `.str` effect files (those are rendered as camera-facing screen sprites),
//! which is why the old implementation looked wrong: the magic circle effect
//! was a huge billboard floating over the caster instead of a ring on the
//! ground.
//!
//! This effect draws the cast circle the same way the warp portals are drawn:
//! flat quads on the ground plane using the effect textures that exist in the
//! game files (`ring_liner.tga` for the ring, `alpha_down.tga` for the soft
//! glow). The color is chosen from the skill element, and the ring rotates
//! while the effect is alive.

use std::sync::Arc;

use cgmath::{Point3, Vector2, Vector3};
use wgpu::BlendFactor;

use crate::EntityId;
use crate::graphics::{Color, ScreenSize, Texture};
use crate::renderer::EffectRenderer;
use crate::world::Camera;
use crate::world::effect::{EffectBase, EffectCenter, render_world_quad};

// The circle height, ring rotation speeds/scales and the ring/glow textures are
// data (`archive/data/client/skills.ron`, `cast_circle` section); this module
// only renders them.

pub struct CastCircle {
    ring_texture: Arc<Texture>,
    glow_texture: Arc<Texture>,
    band_texture: Option<Arc<Texture>>,
    /// Ring/glow geometry and animation of the data file.
    config: &'static crate::world::skills::CastCircleSpec,
    center: EffectCenter,
    /// Caster this circle belongs to (for duplicate suppression).
    owner: Option<EntityId>,
    offset: Vector3<f32>,
    radius: f32,
    color: Color,
    time: f32,
    duration: f32,
    gets_deleted: bool,
}

impl CastCircle {
    /// Returns `None` if the game files don't contain the required effect
    /// textures, in which case the cast is simply not accompanied by a circle.
    pub fn new(
        texture_loader: &crate::loaders::TextureLoader,
        center: EffectCenter,
        radius: f32,
        color: Color,
        duration: f32,
    ) -> Option<Self> {
        let config = crate::world::skills::cast_circle();
        let ring_texture = texture_loader
            .get_or_load(config.ring_texture, crate::loaders::ImageType::Color)
            .ok()?;
        let glow_texture = texture_loader
            .get_or_load(config.glow_texture, crate::loaders::ImageType::Color)
            .ok()?;
        let band_texture = texture_loader
            .get_or_load(config.band_texture, crate::loaders::ImageType::Color)
            .ok();

        let owner = match &center {
            EffectCenter::Entity(entity_id, _) => Some(*entity_id),
            EffectCenter::Position(_) => None,
        };

        Some(Self {
            ring_texture,
            glow_texture,
            band_texture,
            config,
            center,
            owner,
            offset: Vector3::new(0.0, config.height, 0.0),
            radius,
            color,
            time: 0.0,
            duration,
            gets_deleted: false,
        })
    }
}

impl CastCircle {
    /// Draws the soft ground glow as a triangle fan.
    ///
    /// The old implementation drew the full square `alpha_down.tga` quad, which
    /// exposed its square corners on maps where the texture has no hard alpha
    /// border. Sampling through the inscribed circle keeps the glow round.
    #[allow(clippy::too_many_arguments)]
    fn render_glow_disc(
        &self,
        renderer: &mut EffectRenderer,
        camera: &dyn Camera,
        texture: Arc<Texture>,
        color: Color,
        center: Point3<f32>,
        radius: f32,
    ) {
        const SEGMENTS: usize = 64;
        let center_uv = Vector2::new(0.5, 0.5);

        for segment in 0..SEGMENTS {
            let start = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let end = std::f32::consts::TAU * (segment + 1) as f32 / SEGMENTS as f32;
            let point = |angle: f32| {
                let x = angle.cos();
                let z = angle.sin();
                (
                    center + Vector3::new(radius * x, 0.0, radius * z),
                    Vector2::new(0.5 + 0.47 * x, 0.5 + 0.47 * z),
                )
            };
            let (first, first_uv) = point(start);
            let (second, second_uv) = point(end);

            renderer.render_triangle(
                camera,
                [center, first, second],
                [center_uv, first_uv, second_uv],
                color,
                BlendFactor::One,
                BlendFactor::One,
                texture.clone(),
            );
        }
    }

    /// Draws one of the cast rings as a circular fan.
    ///
    /// `ring_liner.tga` is a square radial texture. Drawing it as a ground quad
    /// exposed the square border while casting, so sample it through the
    /// inscribed circle instead (same fix as the level aura ring).
    #[allow(clippy::too_many_arguments)]
    fn render_ring(
        &self,
        renderer: &mut EffectRenderer,
        camera: &dyn Camera,
        texture: Arc<Texture>,
        color: Color,
        center: Point3<f32>,
        radius: f32,
        rotation: f32,
    ) {
        const SEGMENTS: usize = 64;

        let center_uv = Vector2::new(0.5, 0.5);
        let point = |angle: f32| {
            let x = angle.cos();
            let z = angle.sin();
            (
                center + Vector3::new(radius * x, 0.0, radius * z),
                // Stay a little inside the texture so the square bitmap border
                // and its hard edge are never sampled (the fan geometry alone
                // used to end on a visible bright cut).
                Vector2::new(0.5 + 0.47 * x, 0.5 + 0.47 * z),
            )
        };

        for segment in 0..SEGMENTS {
            let start = rotation + std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let end = rotation + std::f32::consts::TAU * (segment + 1) as f32 / SEGMENTS as f32;
            let (first, first_uv) = point(start);
            let (second, second_uv) = point(end);

            renderer.render_triangle(
                camera,
                [center, first, second],
                [center_uv, first_uv, second_uv],
                color,
                BlendFactor::One,
                BlendFactor::One,
                texture.clone(),
            );
        }
    }
}

impl CastCircle {
    /// Vertical band around the caster, tinted with the skill element color.
    ///
    /// The official cast circle also has a rising band of light;
    /// `ring_blue.tga` is a vertical band texture, so wrap it around a
    /// cylinder instead of laying it flat on the ground.
    fn render_band(&self, renderer: &mut EffectRenderer, camera: &dyn Camera, screen_size: ScreenSize, anchor: Point3<f32>, color: Color) {
        let Some(texture) = self.band_texture.clone() else {
            return;
        };

        const SEGMENTS: usize = 32;
        let bottom_radius = self.config.band_radius;
        let top_radius = self.config.band_top_radius;
        let height = self.config.band_height;
        let rotation = self.time * 0.7;
        let tint = Color::rgba(color.red * 0.6, color.green * 0.6, color.blue * 0.6, 1.0);

        for segment in 0..SEGMENTS {
            let start = rotation + std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let end = rotation + std::f32::consts::TAU * (segment + 1) as f32 / SEGMENTS as f32;
            let (start_sin, start_cos) = start.sin_cos();
            let (end_sin, end_cos) = end.sin_cos();
            let u_start = segment as f32 / SEGMENTS as f32;
            let u_end = (segment + 1) as f32 / SEGMENTS as f32;

            let base_start = anchor + self.offset + Vector3::new(bottom_radius * start_cos, 0.0, bottom_radius * start_sin);
            let base_end = anchor + self.offset + Vector3::new(bottom_radius * end_cos, 0.0, bottom_radius * end_sin);
            let top_start = anchor + self.offset + Vector3::new(top_radius * start_cos, height, top_radius * start_sin);
            let top_end = anchor + self.offset + Vector3::new(top_radius * end_cos, height, top_radius * end_sin);

            render_world_quad(
                renderer,
                camera,
                anchor,
                screen_size,
                texture.clone(),
                tint,
                [base_start, top_start, base_end, top_end],
                [
                    Vector2::new(u_start, 1.0),
                    Vector2::new(u_start, 0.0),
                    Vector2::new(u_end, 1.0),
                    Vector2::new(u_end, 0.0),
                ],
            );
        }
    }
}

impl EffectBase for CastCircle {
    fn cast_circle_owner(&self) -> Option<EntityId> {
        self.owner
    }

    fn culling_position(&self) -> Option<Point3<f32>> {
        Some(self.center.to_position() + self.offset)
    }

    fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) -> bool {
        self.center.follow_entity(entities);
        self.time += delta_time;

        !self.gets_deleted && self.time < self.duration
    }

    fn mark_for_deletion(&mut self) {
        self.gets_deleted = true;
    }

    fn register_point_lights(&self, _: &mut crate::world::PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if self.gets_deleted {
            return;
        }

        let screen_size = ScreenSize {
            width: renderer.window_size().width,
            height: renderer.window_size().height,
        };

        // Fade in quickly and out towards the end of the cast so that the circle
        // does not pop.
        let fade = (self.time * 8.0).min(1.0) * ((self.duration - self.time) * 3.0).clamp(0.0, 1.0);
        let color = Color::rgba(self.color.red * fade, self.color.green * fade, self.color.blue * fade, 1.0);

        let anchor = self.center.to_position();

        // Soft ground glow below the rings, drawn as a disc so the texture's
        // square corners can never show at the edges.
        self.render_glow_disc(
            renderer,
            camera,
            self.glow_texture.clone(),
            Color::rgba(color.red * 0.14, color.green * 0.14, color.blue * 0.14, 1.0),
            anchor + self.offset,
            self.radius * self.config.glow_scale,
        );

        self.render_band(renderer, camera, screen_size, anchor, color);

        self.render_ring(
            renderer,
            camera,
            self.ring_texture.clone(),
            Color::rgba(color.red * 0.72, color.green * 0.72, color.blue * 0.72, 1.0),
            anchor + self.offset,
            self.radius,
            self.time * self.config.ring_rotation_speed,
        );

        self.render_ring(
            renderer,
            camera,
            self.ring_texture.clone(),
            Color::rgba(color.red * 0.5, color.green * 0.5, color.blue * 0.5, 1.0),
            anchor + self.offset,
            self.radius * self.config.inner_ring_scale,
            self.time * self.config.inner_ring_rotation_speed,
        );
    }
}

/// Color of the cast circle for the different skill properties/elements of the
/// 2019 server (`e_element`: neutral, water, earth, fire, wind, poison, holy,
/// dark, ghost, ...).
pub fn element_color(element: u32) -> Color {
    match element {
        1 => Color::rgb_u8(90, 160, 255),
        2 => Color::rgb_u8(120, 220, 120),
        3 => Color::rgb_u8(255, 120, 90),
        4 => Color::rgb_u8(150, 230, 255),
        5 => Color::rgb_u8(190, 120, 255),
        6 => Color::rgb_u8(255, 240, 180),
        7 => Color::rgb_u8(200, 130, 255),
        8 => Color::rgb_u8(200, 220, 255),
        _ => Color::rgb_u8(255, 220, 150),
    }
}

#[cfg(test)]
mod tests {
    use super::element_color;

    #[test]
    fn elements_have_distinct_cast_circle_colors() {
        // Neutral (0), water, earth, fire, wind and holy have to differ so that
        // different casts are visually distinguishable.
        let colors = [0, 1, 2, 3, 4, 6].map(element_color);
        for (index, color) in colors.iter().enumerate() {
            for other in &colors[index + 1..] {
                assert_ne!(color, other);
            }
        }
    }
}
