use cgmath::{InnerSpace, Point3, Vector2, Vector3};
use smallvec::{SmallVec, smallvec_inline};

use crate::graphics::{Color, ModelVertex};
use crate::loaders::TextureSetTexture;

#[derive(Clone)]
pub struct NativeModelVertex {
    pub position: Point3<f32>,
    pub normal: Vector3<f32>,
    pub texture_coordinates: Vector2<f32>,
    pub texture_index: i32,
    pub color: Color,
    pub wind_affinity: f32,
    pub smoothing_groups: SmallVec<[i32; 3]>,
    /// Baked lightmap factor, `Vector3::new(1.0, 1.0, 1.0)` when the surface
    /// has no lightmap. Carried through to [`ModelVertex::baked_light`].
    pub baked_light: Vector3<f32>,
    /// Per-vertex ambient occlusion, carried to
    /// [`ModelVertex::ambient_occlusion`].
    pub ambient_occlusion: f32,
    /// GND ground mask (1.0) and neighbour material indices.
    pub terrain_mask: f32,
    pub blend_texture_indices: [i32; 4],
}

impl NativeModelVertex {
    pub fn new(
        position: Point3<f32>,
        normal: Vector3<f32>,
        texture_coordinates: Vector2<f32>,
        texture_index: i32,
        color: Color,
        wind_affinity: f32,
        smoothing_groups: SmallVec<[i32; 3]>,
    ) -> Self {
        Self {
            position,
            normal,
            texture_coordinates,
            texture_index,
            color,
            wind_affinity,
            smoothing_groups,
            baked_light: Vector3::new(1.0, 1.0, 1.0),
            ambient_occlusion: 1.0,
            terrain_mask: 0.0,
            blend_texture_indices: [-1; 4],
        }
    }

    /// Sets the baked lightmap factor, see [`Self::baked_light`].
    pub fn with_baked_light(mut self, baked_light: Vector3<f32>) -> Self {
        self.baked_light = baked_light;
        self
    }

    /// Sets the terrain ambient-occlusion factor, see
    /// [`ModelVertex::ambient_occlusion`].
    pub fn with_ambient_occlusion(mut self, ambient_occlusion: f32) -> Self {
        self.ambient_occlusion = ambient_occlusion;
        self
    }

    pub fn with_terrain_blend(mut self, terrain_mask: f32, blend_texture_indices: [i32; 4]) -> Self {
        self.terrain_mask = terrain_mask;
        self.blend_texture_indices = blend_texture_indices;
        self
    }

    pub const fn zeroed() -> NativeModelVertex {
        NativeModelVertex {
            position: Point3::new(0.0, 0.0, 0.0),
            normal: Vector3::new(0.0, 0.0, 0.0),
            texture_coordinates: Vector2::new(0.0, 0.0),
            texture_index: 0,
            color: Color::rgba(0.0, 0.0, 0.0, 0.0),
            wind_affinity: 0.0,
            smoothing_groups: smallvec_inline![0; 3],
            baked_light: Vector3::new(1.0, 1.0, 1.0),
            ambient_occlusion: 1.0,
            terrain_mask: 0.0,
            blend_texture_indices: [-1; 4],
        }
    }

    pub(crate) fn into_model_vertex(self) -> ModelVertex {
        ModelVertex::new(
            self.position,
            self.normal,
            self.texture_coordinates,
            self.color,
            self.texture_index,
            self.wind_affinity,
        )
        .with_baked_light([self.baked_light.x, self.baked_light.y, self.baked_light.z])
        .with_ambient_occlusion(self.ambient_occlusion)
        .with_terrain_blend(self.terrain_mask, self.blend_texture_indices)
    }

    pub fn convert_to_model_vertices(
        mut native_vertices: Vec<NativeModelVertex>,
        texture_mapping: Option<&[TextureSetTexture]>,
    ) -> Vec<ModelVertex> {
        match texture_mapping {
            None => native_vertices.drain(..).map(|vertex| vertex.into_model_vertex()).collect(),
            Some(texture_mapping) => native_vertices
                .drain(..)
                .map(|mut vertex| {
                    vertex.texture_index = texture_mapping[vertex.texture_index as usize].index;
                    vertex.into_model_vertex()
                })
                .collect(),
        }
    }

    /// Returns `None` if the triangle is degenerated (if the triangle lost one
    /// or two dimension).
    pub fn calculate_normal(
        first_position: Point3<f32>,
        second_position: Point3<f32>,
        third_position: Point3<f32>,
    ) -> Option<Vector3<f32>> {
        const DEGENERATE_EPSILON: f32 = 1e-5;

        let delta_position_1 = second_position - first_position;
        let delta_position_2 = third_position - first_position;
        let normal = delta_position_1.cross(delta_position_2);

        match normal.magnitude() > DEGENERATE_EPSILON {
            true => Some(normal.normalize()),
            false => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use cgmath::{Point3, Vector2, Vector3};

    use super::NativeModelVertex;
    use crate::graphics::Color;

    fn vertex() -> NativeModelVertex {
        NativeModelVertex::new(
            Point3::new(1.0, 2.0, 3.0),
            Vector3::new(0.0, 1.0, 0.0),
            Vector2::new(0.5, 0.5),
            0,
            Color::WHITE,
            0.0,
            smallvec::smallvec_inline![0; 3],
        )
    }

    #[test]
    fn baked_light_defaults_to_unoccluded() {
        assert_eq!(vertex().into_model_vertex().baked_light, [1.0, 1.0, 1.0]);
    }

    /// The GND lightmap factor has to reach the GPU vertex untouched: if it
    /// were folded into the colour during the conversion, the renderer
    /// could no longer blend it.
    #[test]
    fn baked_light_survives_the_conversion() {
        let baked = Vector3::new(0.25, 0.5, 0.75);
        let converted = NativeModelVertex::convert_to_model_vertices(vec![vertex().with_baked_light(baked)], None);

        assert_eq!(converted[0].baked_light, [0.25, 0.5, 0.75]);
        assert_eq!(converted[0].color, [1.0, 1.0, 1.0], "the lightmap must not darken the colour");
    }
}
