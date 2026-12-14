#language slang 2026

import depth_texture;
import globals;
import forward;
import matrix;
import transform;
import sdsm;

struct ModelBindlessVertexInput {
    uint instance_index : SV_VulkanInstanceID;
    [[vk::location(0)]] var position: float3;
    [[vk::location(1)]] var normal: float3;
    [[vk::location(2)]] var texture_coordinates: float2;
    [[vk::location(3)]] var color: float3;
    [[vk::location(4)]] var texture_index: int;
    [[vk::location(5)]] var wind_affinity: float;
    [[vk::location(6)]] var baked_light: float3;
    [[vk::location(7)]] var ambient_occlusion: float;
    [[vk::location(8)]] var terrain_mask: float;
    [[vk::location(9)]] var blend_west: int;
    [[vk::location(10)]] var blend_east: int;
    [[vk::location(11)]] var blend_south: int;
    [[vk::location(12)]] var blend_north: int;
}

struct ModelBindlessVertexOutput {
    float4 position : SV_Position;
    [[vk::location(0)]] var world_position: float4;
    [[vk::location(1)]] var view_position: float4;
    [[vk::location(2)]] var normal: float3;
    [[vk::location(3)]] var texture_coordinates: float2;
    [[vk::location(4)]] var color: float3;
    [[vk::location(5)]] var texture_index: int;
    [[vk::location(6)]] var baked_light: float3;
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
[[vk::binding(0, 3)]] var textures: Texture2D[];
/// Ground normal maps, indexed exactly like `textures`. Draws without normal
/// maps bind a flat (0, 0, 1) 1x1 texture, so the perturbation is a no-op.
[[vk::binding(1, 3)]] var normal_textures: Texture2D[];
[[vk::binding(2, 3)]] var height_textures: Texture2D[];

/// Flips the green channel if the maps ever need the DirectX convention.
static const var NORMAL_MAP_Y_SIGN: float = 1.0;

/// GND surfaces map their UVs in arbitrary directions and many tiles are
/// mirrored. Taking the tangent frame straight from the UV derivatives mirrors
/// the relief on exactly those tiles, which reads as "inverted normals" in
/// patches. Aligning the frame with the world axes keeps the relief consistent
/// everywhere; ground UVs are axis aligned, so this is a sign flip and not a
/// rotation. Set to false to compare.
static const var WORLD_ALIGNED_NORMAL_FRAME: bool = true;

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
func vs_main(input: ModelBindlessVertexInput) -> ModelBindlessVertexOutput {
    let instance = instance_data[input.instance_index];

    let world_position = mul(instance.world, float4(input.position, 1.0));
    let wind_position = world_position + float4(global_uniforms.animation_timer);
    let offset = float4(sin(wind_position.x), 0.0, sin(wind_position.z), 0.0) * input.wind_affinity;
    let final_world_position = world_position + offset;

    var output: ModelBindlessVertexOutput;
    output.position = mul(global_uniforms.view_projection, final_world_position);
    output.view_position = mul(global_uniforms.view, final_world_position);
    output.world_position = final_world_position;
    output.normal = normalize(mul(instance.inv_world, float4(input.normal, 0.0)).xyz);
    output.texture_coordinates = input.texture_coordinates;
    output.color = input.color;
    output.texture_index = input.texture_index;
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
func opaque_main(input: ModelBindlessVertexOutput) -> float4 {
    return fragment(input);
}

[[shader("pixel")]]
func transparent_main(input: ModelBindlessVertexOutput) -> WboitOutput {
    let fragment_color = fragment(input);

    let weight = clamp(pow(min(1.0, fragment_color.a * 10.0) + 0.01, 3.0) * 1e8 * pow(input.view_position.z * 0.9, 3.0), 1e-2, 3e3);

    var output: WboitOutput;
    output.accumulation = fragment_color * weight;
    output.revealage = fragment_color.a;
    return output;
}

/// Cotangent frame (Schueler) from screen-space derivatives, so no tangent
/// attribute is needed anywhere in the pipeline.
[ForceInline]
func perturb_normal(base_normal: float3, world_position: float3, uv: float2, encoded: float3) -> float3 {
    let tangent_normal = float3(encoded.x * 2.0 - 1.0, (encoded.y * 2.0 - 1.0) * NORMAL_MAP_Y_SIGN, encoded.z * 2.0 - 1.0);

    // A flat map leaves the geometric normal untouched (cheap early out).
    if (length(tangent_normal.xy) < 1.0e-3) {
        return base_normal;
    }

    let dp1 = ddx(world_position);
    let dp2 = ddy(world_position);
    let duv1 = ddx(uv);
    let duv2 = ddy(uv);

    let dp2perp = cross(dp2, base_normal);
    let dp1perp = cross(base_normal, dp1);
    let tangent = dp2perp * duv1.x + dp1perp * duv2.x;
    let bitangent = dp2perp * duv1.y + dp1perp * duv2.y;

    let max_length = max(dot(tangent, tangent), dot(bitangent, bitangent));
    if (max_length < 1.0e-12) {
        return base_normal;
    }

    let inverse_max_length = rsqrt(max_length);
    let t = tangent * inverse_max_length;
    let b = bitangent * inverse_max_length;

    var normal_x = tangent_normal.x;
    var normal_y = tangent_normal.y;

    if (WORLD_ALIGNED_NORMAL_FRAME) {
        if (dot(t, float3(1.0, 0.0, 0.0)) < 0.0) {
            normal_x = -normal_x;
        }
        if (dot(b, float3(0.0, 0.0, 1.0)) < 0.0) {
            normal_y = -normal_y;
        }
    }

    return normalize(t * normal_x + b * normal_y + base_normal * tangent_normal.z);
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


/// Parallax offset mapping. Height maps use 0.5 as the neutral plane, so
/// materials without a height map (flat 0.5 fallback) are unchanged.
func parallax_uv(input: ModelBindlessVertexOutput, uv: float2) -> float2 {
    let height = height_textures[input.texture_index].SampleLevel(texture_sampler, uv, 0.0).r - 0.5;
    if (abs(height) < 0.001) {
        return uv;
    }

    let world_normal = normalize(input.normal);
    let dp1 = ddx(input.world_position.xyz);
    let dp2 = ddy(input.world_position.xyz);
    var tangent = dp1 - world_normal * dot(world_normal, dp1);
    if (length(tangent) < 1e-4) {
        return uv;
    }
    tangent = normalize(tangent);
    let bitangent = normalize(cross(world_normal, tangent));

    let view = normalize(global_uniforms.camera_position.xyz - input.world_position.xyz);
    let view_tangent = float3(dot(view, tangent), dot(view, bitangent), dot(view, world_normal));
    let offset = (view_tangent.xy / max(abs(view_tangent.z), 0.12)) * height * 0.035;
    return uv + offset;
}

func blend_ground(base: float3, input: ModelBindlessVertexOutput, uv: float2) -> float3 {
    if (input.terrain_mask < 0.5) {
        return base;
    }

    let band = 0.08;
    let w_west = 1.0 - smoothstep(0.0, band, uv.x);
    let w_east = 1.0 - smoothstep(0.0, band, 1.0 - uv.x);
    let w_south = 1.0 - smoothstep(0.0, band, uv.y);
    let w_north = 1.0 - smoothstep(0.0, band, 1.0 - uv.y);

    var sum = base;
    var total = 1.0;

    if (input.blend_west >= 0) {
        sum += textures[input.blend_west].Sample(texture_sampler, uv).rgb * w_west;
        total += w_west;
    }
    if (input.blend_east >= 0) {
        sum += textures[input.blend_east].Sample(texture_sampler, uv).rgb * w_east;
        total += w_east;
    }
    if (input.blend_south >= 0) {
        sum += textures[input.blend_south].Sample(texture_sampler, uv).rgb * w_south;
        total += w_south;
    }
    if (input.blend_north >= 0) {
        sum += textures[input.blend_north].Sample(texture_sampler, uv).rgb * w_north;
        total += w_north;
    }

    return sum / total;
}

func fragment(input: ModelBindlessVertexOutput) -> float4 {
    // Stochastic tiling belongs to GND terrain only. Applying world-space UVs
    // to building tops makes roof textures alias into a noisy grain.
    let surface_uv = parallax_uv(input, input.texture_coordinates);

    var diffuse_color: float4;
    var alpha_channel: float;

    if (ALPHA_TO_COVERAGE_ACTIVATED) {
        diffuse_color = textures[input.texture_index].Sample(texture_sampler, surface_uv);
        alpha_channel = diffuse_color.a;
    } else {
        diffuse_color = textures[input.texture_index].Sample(texture_sampler, surface_uv);
        alpha_channel = textures[input.texture_index].SampleLevel(nearest_sampler, surface_uv, 0.0).a;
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
            textures[input.texture_index].GetDimensions(width, height);
            let texture_size = float2(width, height);
            let coverage = saturate(alpha_channel * (1.0 + max(0.0, calculate_mip_level(surface_uv * texture_size)) * MIP_SCALE));
            alpha_channel = saturate((coverage - ALPHA_CUTOFF) / max(fwidth(coverage), 0.0001) + 0.5);
        } else if (alpha_channel == 0.0) {
            discard;
        }

        let normal_sample = normal_textures[input.texture_index].Sample(texture_sampler, surface_uv);
        let base_normal = normalize(input.normal);
        let normal = perturb_normal(base_normal, input.world_position.xyz, surface_uv, normal_sample.rgb);
        // Alpha carries the roughness (flat normal fallback is 1.0, so draws
        // without a material stay fully diffuse).
        // Specular anti-aliasing: raise roughness with the screen-space
        // normal-map variance so distance/minification cannot turn the normal
        // map into a field of camera-dependent sparkles.
        let normal_variance = length(fwidth(normal_sample.rgb));
        let roughness = clamp(max(normal_sample.a, 0.3) + normal_variance * 4.0, 0.3, 1.0);

        // See `model.slang`: the baked lightmap is split into the share that
        // hides indirect light and the share that hides the sun.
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
        if (outside_shadow_range) {
            visibility = 1.0;
        }

        // PBR-lite: GGX distribution, Smith-Schlick visibility and Schlick
        // Fresnel. The material is dielectric with F0 = 0.04.
        let view_direction = normalize(global_uniforms.camera_position.xyz - input.world_position.xyz);
        let half_direction = normalize(light_direction + view_direction);
        let no_l = saturate(dot(normal, light_direction));
        let no_v = saturate(dot(normal, view_direction));
        let no_h = saturate(dot(normal, half_direction));
        let vo_h = saturate(dot(view_direction, half_direction));
        let alpha = max(roughness * roughness, 0.002);
        let alpha2 = alpha * alpha;
        let n_dot_h2 = no_h * no_h;
        let denom = n_dot_h2 * (alpha2 - 1.0) + 1.0;
        let distribution = alpha2 / max(3.14159265 * denom * denom, 1e-5);
        let k = alpha * 0.5;
        let visibility_term = 0.25 / max((no_l * (1.0 - k) + k) * (no_v * (1.0 - k) + k), 1e-4);
        let fresnel = 0.04 + 0.96 * pow(1.0 - vo_h, 5.0);
        let specular = min(distribution * visibility_term * fresnel * no_l, 2.0);
                // Keep 45% of the sun in shadow as a cheap sky/bounce fill:
        // bright outdoor maps have low authored ambient (prt_fild01: 0.3) and
        // the baked lightmap that used to fill shadows was removed, so fully
        // shadowed ground read almost black.
        let sun_visibility = lerp(0.45, 1.0, visibility);
        let directional_light_contribution = directional_light.color.rgb * (light_percent + specular) * sun_visibility * baked_sun;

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

            let point_half_direction = normalize(light_direction + view_direction);
            let point_no_h = saturate(dot(normal, point_half_direction));
            let point_vo_h = saturate(dot(view_direction, point_half_direction));
            let point_n_dot_h2 = point_no_h * point_no_h;
            let point_denom = point_n_dot_h2 * (alpha2 - 1.0) + 1.0;
            let point_distribution = alpha2 / max(3.14159265 * point_denom * point_denom, 1e-5);
            let point_visibility = 0.25 / max((light_percent * (1.0 - k) + k) * (no_v * (1.0 - k) + k), 1e-4);
            let point_fresnel = 0.04 + 0.96 * pow(1.0 - point_vo_h, 5.0);
            let point_specular = min(point_distribution * point_visibility * point_fresnel * light_percent, 2.0);
            let intensity = 10.0;
            let contribution = (light.color.rgb * intensity) * (light_percent + point_specular) * attenuation * visibility;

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

        let light_contributions = saturate(ambient_light_contribution + directional_light_contribution + point_light_contribution + accent_contribution);
        // AO is applied to the final lit color, not to the baked ambient
        // term, so it no longer only appears where the lightmap is shadowed.
        var color = base_color.rgb * light_contributions * terrain_ao;

        if (global_uniforms.enhanced_lighting == 0) {
            color = color_balance(color, -0.01, 0.0, 0.0);
        }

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
