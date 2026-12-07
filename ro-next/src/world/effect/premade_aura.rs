//! Imported community aura themes.
//!
//! The legacy [`crate::world::Aura`] paints procedural rings from the official
//! effect textures. The premade styles use their own `auraring` / `aurafloat` /
//! `whitelight` assets: a flat ground ring, a short cone strip at the feet and
//! a handful of floating particles. Style ids 7+ are server-provided; clients
//! that never receive them keep the stock aura.

use std::sync::Arc;

use cgmath::{InnerSpace, Point3, Vector2, Vector3};
use wgpu::BlendFactor;

use crate::graphics::{Color, ScreenSize, Texture};
use crate::loaders::{ImageType, TextureLoader};
use crate::renderer::EffectRenderer;
use crate::world::Camera;
use crate::world::effect::{EffectBase, EffectCenter, render_world_quad_blended};

/// One imported aura theme. Loading the optional textures is best-effort: a
/// missing ring/cone/particle asset simply drops that component.
#[derive(Debug, Clone, Copy)]
pub struct PremadeAuraStyle {
    pub id: u16,
    pub name: &'static str,
    pub ring: Option<&'static str>,
    pub float: Option<&'static str>,
    pub light: Option<&'static str>,
    pub scale: f32,
}

pub struct PremadeAura {
    center: EffectCenter,
    style: PremadeAuraStyle,
    ring: Option<Arc<Texture>>,
    float: Option<Arc<Texture>>,
    light: Option<Arc<Texture>>,
    time: f32,
    gets_deleted: bool,
}

impl PremadeAura {
    pub fn new(style: PremadeAuraStyle, texture_loader: &TextureLoader, center: EffectCenter) -> Option<Self> {
        let load = |path: Option<&str>| -> Option<Arc<Texture>> {
            let path = path?;
            match texture_loader.get_or_load(path, ImageType::Color) {
                Ok(texture) => Some(texture),
                Err(error) => {
                    crate::logging::log_warn!("[premade aura] failed to load '{}': {:?}", path, error);
                    None
                }
            }
        };

        let ring = load(style.ring);
        let float = load(style.float);
        let light = load(style.light);
        if ring.is_none() && float.is_none() && light.is_none() {
            return None;
        }

        Some(Self {
            center,
            style,
            ring,
            float,
            light,
            time: 0.0,
            gets_deleted: false,
        })
    }

    /// Flat ground ring, sampled through its inscribed circle so the texture's
    /// square corners cannot show.
    fn render_ring(&self, renderer: &mut EffectRenderer, camera: &dyn Camera, anchor: Point3<f32>) {
        let Some(texture) = self.ring.clone() else {
            return;
        };
        const SEGMENTS: usize = 48;
        let radius = 5.6 * self.style.scale;
        let center = anchor + Vector3::new(0.0, 0.08, 0.0);
        let center_uv = Vector2::new(0.5, 0.5);

        for segment in 0..SEGMENTS {
            let start = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let end = std::f32::consts::TAU * (segment + 1) as f32 / SEGMENTS as f32;
            let point = |angle: f32| {
                let x = angle.cos();
                let z = angle.sin();
                (
                    center + Vector3::new(radius * x, 0.0, radius * z),
                    Vector2::new(0.5 + 0.49 * x, 0.5 + 0.49 * z),
                )
            };
            let (first, first_uv) = point(start);
            let (second, second_uv) = point(end);
            renderer.render_triangle(
                camera,
                [center, first, second],
                [center_uv, first_uv, second_uv],
                Color::WHITE,
                BlendFactor::One,
                BlendFactor::One,
                texture.clone(),
            );
        }
    }

    /// Short cone at the feet. The imported `aurafloat` strip is the middle
    /// layer of the original aura, not a flat billboard.
    fn render_cone(&self, renderer: &mut EffectRenderer, camera: &dyn Camera, screen_size: ScreenSize, anchor: Point3<f32>) {
        let Some(texture) = self.float.clone() else {
            return;
        };
        const SEGMENTS: usize = 24;
        let scale = self.style.scale;
        let bottom_radius = 3.1 * scale;
        let top_radius = 0.65 * scale;
        let height = 2.1 * scale;
        let rotation = self.time * 0.35;
        let bottom = anchor + Vector3::new(0.0, 0.05, 0.0);
        let up = Vector3::new(0.0, height, 0.0);

        for segment in 0..SEGMENTS {
            let start = rotation + std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let end = rotation + std::f32::consts::TAU * (segment + 1) as f32 / SEGMENTS as f32;
            let (ss, sc) = start.sin_cos();
            let (es, ec) = end.sin_cos();
            let base_start = bottom + Vector3::new(bottom_radius * sc, 0.0, bottom_radius * ss);
            let base_end = bottom + Vector3::new(bottom_radius * ec, 0.0, bottom_radius * es);
            let top_start = bottom + up + Vector3::new(top_radius * sc, 0.0, top_radius * ss);
            let top_end = bottom + up + Vector3::new(top_radius * ec, 0.0, top_radius * es);
            let u_start = segment as f32 / SEGMENTS as f32;
            let u_end = (segment + 1) as f32 / SEGMENTS as f32;

            render_world_quad_blended(
                renderer,
                camera,
                anchor,
                screen_size,
                texture.clone(),
                Color::WHITE,
                [top_start, top_end, base_start, base_end],
                [
                    Vector2::new(u_start, 0.0),
                    Vector2::new(u_end, 0.0),
                    Vector2::new(u_start, 1.0),
                    Vector2::new(u_end, 1.0),
                ],
                BlendFactor::SrcAlpha,
                BlendFactor::One,
            );
        }
    }

    fn render_particles(&self, renderer: &mut EffectRenderer, camera: &dyn Camera, screen_size: ScreenSize, anchor: Point3<f32>) {
        let Some(texture) = self.light.clone() else {
            return;
        };
        let right = camera.look_up_vector().cross(camera.view_direction()).normalize();
        let up = camera.view_direction().cross(right).normalize();
        let scale = self.style.scale;

        for index in 0..8 {
            let phase = index as f32 * 0.785 + self.time * (0.45 + index as f32 * 0.02);
            let radius = (2.0 + (index % 3) as f32 * 0.9) * scale;
            let height = (0.9 + (index as f32 * 1.37).sin().abs() * 3.2) * scale;
            let center = anchor + Vector3::new(phase.cos() * radius, height, phase.sin() * radius);
            let size = (0.85 + (index % 2) as f32 * 0.35) * scale;
            let corners = [
                center - right * size - up * size,
                center + right * size - up * size,
                center - right * size + up * size,
                center + right * size + up * size,
            ];
            render_world_quad_blended(
                renderer,
                camera,
                anchor,
                screen_size,
                texture.clone(),
                Color::rgba(1.0, 1.0, 1.0, 0.85),
                corners,
                [
                    Vector2::new(0.0, 1.0),
                    Vector2::new(1.0, 1.0),
                    Vector2::new(0.0, 0.0),
                    Vector2::new(1.0, 0.0),
                ],
                BlendFactor::SrcAlpha,
                BlendFactor::One,
            );
        }
    }
}

impl EffectBase for PremadeAura {
    fn culling_position(&self) -> Option<Point3<f32>> {
        Some(self.center.to_position())
    }

    fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) -> bool {
        self.center.follow_entity(entities);
        self.time += delta_time;
        !self.gets_deleted
    }

    fn mark_for_deletion(&mut self) {
        self.gets_deleted = true;
    }

    fn register_point_lights(&self, _: &mut crate::world::PointLightManager, _: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if self.gets_deleted {
            return;
        }
        let anchor = self.center.to_position();
        let screen_size = ScreenSize {
            width: renderer.window_size().width,
            height: renderer.window_size().height,
        };
        self.render_ring(renderer, camera, anchor);
        self.render_cone(renderer, camera, screen_size, anchor);
        self.render_particles(renderer, camera, screen_size, anchor);
    }
}
