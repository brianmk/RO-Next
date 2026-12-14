#language slang 2026

import depth_texture;
import globals;
import forward;
import matrix;
import transform;
import sdsm;

func grade_palette_color(color: float3) -> float3 {
    // The original client multiplies palette texels by a single light colour;
    // it does not tone-map or desaturate them. A mild saturation/contrast
    // grade restores that palette pop after linear lighting.
    let luminance = dot(color, float3(0.299, 0.587, 0.114));
    let saturated = lerp(float3(luminance, luminance, luminance), color, 1.12);
    return saturate((saturated - 0.5) * 1.04 + 0.5);
}


struct ModelVertexInput {
    uint instance_index : SV_VulkanInstanceID;
    [[vk::location(0)]] var position: float3;
    [[vk::location(1)]] var normal: float3;
    [[vk::location(2)]] var texture_coordinates: float2;
    [[vk::location(3)]] var color: float3;
    [[vk::location(5)]] var wind_affinity: float;
    [[vk::location(6)]] var baked_light: float3;
    [[vk::location(7)]] var ambient_occlusion: float;
    [[vk::location(8)]] var terrain_mask: float;
    [[vk::location(9)]] var blend_west: int;
    [[vk::location(10)]] var blend_east: int;
    [[vk::location(11)]] var blend_south: int;
    [[vk::location(12)]] var blend_north: int;
}

struct ModelVertexOutput {
    float4 position : SV_Position;
    [[vk::location(0)]] var world_position: float4;
    [[vk::location(1)]] var view_position: float4;
    [[vk::location(2)]] var normal: float3;
    [[vk::location(3)]] var texture_coordinates: float2;
    [[vk::location(4)]] var color: float3;
    [[vk::location(5)]] var baked_light: float3;
    [[vk::location(7)]] var ambient_occlusion: float;
    [[vk::location(8)]] var terrain_mask: float;
    [[vk::location(9)]] var blend_west: int;
    [[vk::location(10)]] var blend_east: int;
    [[vk::location(11)]] var blend_south: int;
    [[vk::location(12)]] var blend_north: int;
}

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(1, 0)]] var nearest_sampler: SamplerState;
[[vk::binding(2, 0)]] var linear_sampler: SamplerState;
[[vk::binding(3, 0)]] var texture_sampler: SamplerState;
[[vk::binding(4, 0)]] var shadow_map_sampler: SamplerComparisonState;
[[vk::binding(0, 1)]] var directional_light: ConstantBuffer<DirectionalLightUniforms>;
[[vk::binding(1, 1)]] var shadow_maps: DepthTexture2DArray;
[[vk::binding(2, 1)]] var point_lights: StructuredBuffer<PointLight>;
[[vk::binding(3, 1)]] var light_count_texture: Texture2D<uint>;
[[vk::binding(4, 1)]] var tile_light_indices: StructuredBuffer<TileLightIndices>;
[[vk::binding(5, 1)]] var point_shadow_maps: DepthTextureCubeArray;
[[vk::binding(6, 1)]] var directional_light_partitions: StructuredBuffer<DirectionalLightPartition>;
[[vk::binding(7, 1)]] var kernel_uniforms: ConstantBuffer<KernelUniforms>;
[[vk::binding(8, 1)]] var shadow_translucence: Texture2DArray;
[[vk::binding(9, 1)]] var point_shadow_translucence: TextureCubeArray;
[[vk::binding(0, 2)]] var instance_data: StructuredBuffer<ModelInstanceData>;
[[vk::binding(0, 3)]] var texture: Texture2D;

[[vk::binding(5, 0)]] var ambient_occlusion_texture: Texture2D;

[[vk::constant_id(0)]] const var ALPHA_TO_COVERAGE_ACTIVATED: bool;
[[vk::constant_id(1)]] const var PASS_MODE: int;


func hash21(p: float2) -> float {
    return frac(sin(dot(p, float2(127.1, 311.7))) * 43758.5453);
}

func value_noise(p: float2) -> float {
    let i = floor(p);
    let f = frac(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + float2(1.0, 0.0));
    let c = hash21(i + float2(0.0, 1.0));
    let d = hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

[[shader("vertex")]]
func vs_main(input: ModelVertexInput) -> ModelVertexOutput {
    let instance = instance_data[input.instance_index];

    let world_position = mul(instance.world, float4(input.position, 1.0));
    let wind_position = world_position + float4(global_uniforms.animation_timer);
    let offset = float4(sin(wind_position.x), 0.0, sin(wind_position.z), 0.0) * input.wind_affinity;
    let final_world_position = world_position + offset;

    var output: ModelVertexOutput;
    output.position = mul(global_uniforms.view_projection, final_world_position);
    output.view_position = mul(global_uniforms.view, final_world_position);
    output.world_position = final_world_position;
    output.normal = normalize(mul(instance.inv_world, float4(input.normal, 0.0)).xyz);
    output.texture_coordinates = input.texture_coordinates;
    output.color = input.color;
    output.baked_light = input.baked_light;
    output.ambient_occlusion = input.ambient_occlusion;
    output.terrain_mask = input.terrain_mask;
    output.blend_west = input.blend_west;
    output.blend_east = input.blend_east;
    output.blend_south = input.blend_south;
    output.blend_north = input.blend_north;
    return output;
}

[[shader("pixel")]]
func opaque_main(input: ModelVertexOutput) -> float4 {
    return fragment(input);
}

[[shader("pixel")]]
func transparent_main(input: ModelVertexOutput) -> WboitOutput {
    let fragment_color = fragment(input);

    let weight = clamp(pow(min(1.0, fragment_color.a * 10.0) + 0.01, 3.0) * 1e8 * pow(input.view_position.z * 0.9, 3.0), 1e-2, 3e3);

    var output: WboitOutput;
    output.accumulation = fragment_color * weight;
    output.revealage = fragment_color.a;
    return output;
}

[ForceInline]
func toon_ramp(value: float, steps: float) -> float {
    let scaled = saturate(value) * steps;
    let lower = floor(scaled);
    let fraction = scaled - lower;
    let edge = smoothstep(0.35, 0.65, fraction);
    return (lower + edge) / steps;
}

[ForceInline]

func stochastic_uv(world_position: float4, normal: float3, uv: float2) -> float2 {
    // Only upward-facing world surfaces (GND ground, roofs) get stochastic
    // tiling; vertical walls and props keep their authored UVs.
    if (normal.y < 0.7) {
        return uv;
    }

    let world_uv = world_position.xz * 0.1;
    let cell = floor(world_uv * 0.25);
    let offset = float2(hash21(cell), hash21(cell + float2(7.1, 3.3)));
    return world_uv + offset;
}


func blend_ground(base: float3, input: ModelVertexOutput, uv: float2) -> float3 {
    // The non-bindless fallback only has the current texture bound, so it
    // cannot sample the neighbour materials; the bindless path does the blend.
    return base;
}

func fragment(input: ModelVertexOutput) -> float4 {
    // Stochastic tiling belongs to GND terrain only. Applying world-space UVs
    // to building tops makes roof textures alias into a noisy grain.
    let surface_uv = input.texture_coordinates;

    var diffuse_color: float4;
    var alpha_channel: float;

    if (ALPHA_TO_COVERAGE_ACTIVATED) {
        diffuse_color = texture.Sample(texture_sampler, surface_uv);
        alpha_channel = diffuse_color.a;
    } else {
        diffuse_color = texture.Sample(texture_sampler, surface_uv);
        alpha_channel = texture.SampleLevel(nearest_sampler, surface_uv, 0.0).a;
    }

    // Border blending disabled until it can be made edge-local without
    // introducing broad bands.

    var fragment_color = float4(0.0);

    // Workaround until WGPU supports `SpecConstantOp`
    let pass_mode = uint(float(PASS_MODE));

    if (pass_mode == 0 && alpha_channel == 0.0) {
        discard;
    } else if (pass_mode == 1 && (alpha_channel == 0.0 || alpha_channel <= (1.0 - MODEL_OPAQUE_EPSILON))) {
        discard;
    } else if (pass_mode == 2 && (alpha_channel == 0.0 || alpha_channel > (1.0 - MODEL_OPAQUE_EPSILON))) {
        discard;
    } else {
        let pixel_position = uint2(floor(input.position.xy));
        let tile_x = pixel_position.x / TILE_SIZE;
        let tile_y = pixel_position.y / TILE_SIZE;
        let tile_count_x = (global_uniforms.forward_size.x + TILE_SIZE - 1) / TILE_SIZE;
        let tile_index = tile_y * tile_count_x + tile_x;

        let light_count = light_count_texture.Load(int3(tile_x, tile_y, 0)).r;

        if (ALPHA_TO_COVERAGE_ACTIVATED) {
            uint width, height;
            texture.GetDimensions(width, height);
            let texture_size = float2(width, height);
            let coverage = saturate(alpha_channel * (1.0 + max(0.0, calculate_mip_level(surface_uv * texture_size)) * MIP_SCALE));
            alpha_channel = saturate((coverage - ALPHA_CUTOFF) / max(fwidth(coverage), 0.0001) + 0.5);
        } else if (alpha_channel == 0.0) {
            discard;
        }

        let normal = normalize(input.normal);

        // The baked GND lightmap is split in two: the share that hides indirect
        // light (static occlusion, always applied) and the share that hides the
        // sun (the shadow the map editor baked in, faded out at night so no
        // shadow survives after the sun is gone).
        // TODO(weather): rename the vertex `baked_light` channel to a wetness /
        // puddle mask and use it for rain puddles. It still carries the old GND
        // lightmap, but the baked shadow contribution is disabled: the map's
        // baked darkening appears in places that are not actually shadowed.
        let baked_ambient = float3(1.0, 1.0, 1.0);
        let baked_sun = float3(1.0, 1.0, 1.0);

        // Terrain AO is a separate vertex factor so it can be toggled without
    // touching the authored lightmap. It only exists on ground vertices;
    // characters and effects use the entity shaders and never see it.
    let ao_uv = input.position.xy / float2(global_uniforms.forward_size);
    let screen_ao = ambient_occlusion_texture.Sample(linear_sampler, ao_uv).r;
    // The per-tile terrain factor is not applied: it darkens entire GND tiles
    // and reads as rectangular "baked shadows". Screen-space AO and SSCT are
    // the only occlusion terms now.
    let object_contact_ao = lerp(1.0, input.ambient_occlusion, global_uniforms.brightness.y);
    let terrain_ao = object_contact_ao * lerp(1.0, screen_ao, global_uniforms.brightness.y);
    let ambient_light_contribution = global_uniforms.ambient_color.rgb * baked_ambient;

        let light_direction = normalize(-directional_light.direction.xyz);
        let light_percent = max(dot(light_direction, normal), 0.0);

        let linear_view_z = depth::nonLinearToLinear(input.position.z);
        // Beyond the last cascade there is no shadow data. Keep the sun
        // lighting the ground instead of sampling outside the map (which used
        // to cut illumination off when zoomed far out).
        let outside_shadow_range = linear_view_z > directional_light_partitions[PARTITION_COUNT - 1].interval_end;

        var partition_index: uint = 0;
        [unroll]
        for (var i: uint = 0; i < (PARTITION_COUNT - 1); i++) {
            if (linear_view_z >= directional_light_partitions[i].interval_end) {
                partition_index++;
            }
        }

        // Bias with the geometric normal, not the normal-mapped one: a
        // perturbed normal can point away from the sun and offset the receiver
        // into the shadow map (stippled acne on textured top faces).
        // Pure receiver-plane bias: a world-space normal offset is unreliable
        // on stairs and normal-mapped faces, where it can move the receiver
        // into its own shadow map. The screen-space depth gradient below is
        // the whole bias.
        let displacement_N = float3(0.0);
        let displacement_L = float3(0.0);
        let biased_world_position = input.world_position + float4(displacement_N + displacement_L, 0.0);

        let depth_bias = global_uniforms.use_sdsm ? SDSM_CONSTANT_DEPTH_BIAS : PPSM_CONSTANT_DEPTH_BIAS;

        let shadow_position = mul(directional_light_partitions[partition_index].view_projection, biased_world_position);
        var shadow_coords = shadow_position.xyz / shadow_position.w;
        shadow_coords = float3(
            coordinate_space::clip_to_screen_space(shadow_coords.xy),
            max(shadow_coords.z, 0.0)
        );
        // Slope-scaled receiver bias: a flat top face can have a large depth
        // gradient across one pixel, which a constant bias cannot cover and
        // which shows up as stippled shadow acne.
        let slope_bias = max(abs(ddx(shadow_coords.z)), abs(ddy(shadow_coords.z))) * 3.0;
        shadow_coords.z += depth_bias + slope_bias;

        var visibility: float = 1.0;

        switch (global_uniforms.shadow_method) {
            case 0: {
                visibility = shadow_maps.SampleCmp(
                    shadow_map_sampler,
                    float3(shadow_coords.xy, partition_index),
                    shadow_coords.z
                );
                break;
            }
            case 1: {
                uint width, height, depth;
                shadow_maps.GetDimensions(width, height, depth);
                let shadow_map_dimensions = uint2(width, height);
                visibility = get_pcf_shadow(partition_index, shadow_coords, shadow_map_dimensions, global_uniforms.shadow_detail, false, shadow_maps, shadow_translucence, shadow_map_sampler, linear_sampler);
                break;
            }
            case 2: {
                visibility = get_pcf_pcss_shadow(partition_index, shadow_coords, false, global_uniforms, directional_light_partitions, shadow_maps, shadow_translucence, shadow_map_sampler, linear_sampler, kernel_uniforms);
                break;
            }
        }

        let translucence = shadow_translucence.SampleLevel(linear_sampler, float3(shadow_coords.xy, partition_index), 0.0).r;
        visibility *= translucence;

                // Keep 45% of the sun in shadow as a cheap sky/bounce fill:
        // bright outdoor maps have low authored ambient (prt_fild01: 0.3) and
        // the baked lightmap that used to fill shadows was removed, so fully
        // shadowed ground read almost black.
        let sun_visibility = lerp(0.45, 1.0, visibility);
        let directional_light_contribution = directional_light.color.rgb * light_percent * sun_visibility * baked_sun;

        var point_light_contribution = float3(0.0);
        var accent_contribution = float3(0.0);
        for (var index = 0; index < light_count; index++) {
            let light_index = tile_light_indices[tile_index].indices[index];
            let light = point_lights[light_index];
            let light_direction = normalize(input.world_position.xyz - light.position.xyz);
            let light_percent = max(dot(light_direction, normal), 0.0);
            let light_distance = length(light.position.xyz - input.world_position.xyz);
            let attenuation = calculate_attenuation(light_distance, light.range);
            var visibility = 1.0;

            // Only calculate shadows if the light contributes to the fragment.
            if (light.texture_index != 0 && light_percent * attenuation > 0.0) {
                let filter = create_point_shadow_filter(
                    input.world_position.xyz,
                    normal,
                    light.position.xyz,
                    light_direction,
                    light.texture_index - 1,
                    false,
                    global_uniforms,
                    point_shadow_maps,
                    point_shadow_translucence,
                    shadow_map_sampler,
                    linear_sampler,
                    kernel_uniforms
                );
                let translucence = sample_point_shadow_translucence(filter, point_shadow_translucence, linear_sampler, kernel_uniforms);
                visibility = filter.visibility * translucence;
            }

            let intensity = 10.0;
            let contribution = (light.color.rgb * intensity) * light_percent * attenuation * visibility;

            // Presence lights are added after the stylized banding below, so a
            // pool that dim cannot be quantised away by the cel ramp.
            if ((light.flags & POINT_LIGHT_FLAG_ACCENT) != 0) {
                accent_contribution += contribution;
            } else {
                point_light_contribution += contribution;
            }
        }

        accent_contribution = min(accent_contribution, float3(PRESENCE_LIGHT_LIMIT, PRESENCE_LIGHT_LIMIT, PRESENCE_LIGHT_LIMIT));

        // First terrain-variation layer: break up repeated tiles with a
        // large-scale albedo modulation. Stochastic texture bombing needs the
        // dedicated ground mask / texture array step.
        let macro_variation = 0.92 + 0.08 * value_noise(input.world_position.xz * 0.035);
        // GND surface color carries authored shading and does not follow the
        // sun; use it only for props/models, not for terrain.
        let vertex_tint = lerp(input.color, float3(1.0), input.terrain_mask);
        let base_color = diffuse_color.rgb * vertex_tint * macro_variation;

        let lighting_view = debug_lighting_view(
            global_uniforms.lighting_view,
            base_color.rgb,
            ambient_light_contribution,
            directional_light_contribution,
            point_light_contribution,
            input.baked_light,
            visibility,
            light_count
        );

        if (lighting_view.active) {
            fragment_color = float4(lighting_view.color, diffuse_color.a);
            return fragment_color;
        }

        var light_contributions = saturate(ambient_light_contribution + directional_light_contribution + point_light_contribution);

        if (global_uniforms.stylized_lighting != 0u) {
            // Cel-style lighting: keep the hue of the lit color but collapse
            // its luminance into a small number of hard bands. A tiny floor
            // prevents night-side geometry from becoming pure black.
            let luminance = dot(light_contributions, float3(0.299, 0.587, 0.114));
            let banded = max(toon_ramp(luminance, 4.0), 0.12);
            let scale = banded / max(luminance, 0.0001);
            light_contributions = saturate(light_contributions * scale);

            // Subtle rim light so silhouettes read against the sky.
            let view_direction = normalize(global_uniforms.camera_position.xyz - input.world_position.xyz);
            let rim = pow(1.0 - saturate(dot(normal, view_direction)), 4.0) * 0.08;
            light_contributions = saturate(light_contributions + rim);
        }

        light_contributions = saturate(light_contributions + accent_contribution);

        // AO is applied to the final lit color, not to the baked ambient
        // term, so it no longer only appears where the lightmap is shadowed.
        var color = base_color.rgb * light_contributions * terrain_ao;

        if (global_uniforms.enhanced_lighting == 0) {
            color = color_balance(color, -0.01, 0.0, 0.0);
        }

        color = grade_palette_color(color);

        color = apply_scene_fog(
            color,
            input.world_position.xyz,
            global_uniforms.camera_position.xyz,
            global_uniforms.fog_color,
            global_uniforms.fog_range
        );
        fragment_color = float4(color, diffuse_color.a);
    }

    return fragment_color;
}