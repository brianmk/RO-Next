#language slang 2026

import depth_texture;
import globals;
import forward;
import directional_shadow;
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


struct ForwardEntityVertexOutput {
    float4 position : SV_Position;
    [[vk::location(0)]] var world_position: float4;
    [[vk::location(1)]] var texture_coordinates: float2;
    [[vk::location(2)]] var normal: float3;
    [[vk::location(3)]] var depth_offset: float;
    [[vk::location(4)]] var curvature: float;
    [[vk::location(5)]] var original_depth_offset: float;
    [[vk::location(6)]] var original_curvature: float;
    [[vk::location(7)]] var color: float4;
    [[vk::location(8)]] var flags: uint;
    [[vk::location(10)]] var extra_light: float4;
    // Ground-level anchor of this sprite part: the sun shadow is sampled here
    // once per part instead of per fragment, so a tall billboard cannot be
    // split into a lit and a shadowed half (e.g. while on a ladder).
    [[vk::location(11)]] var shadow_anchor: float4;
};

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(2, 0)]] var linear_sampler: SamplerState;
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
[[vk::binding(0, 2)]] var instance_data: StructuredBuffer<ForwardEntityInstanceData>;
[[vk::binding(0, 3)]] var texture: Texture2D;

[[vk::constant_id(0)]] const var PASS_MODE: uint;
[[vk::constant_id(1)]] const var ADDITIVE: uint;

[[shader("vertex")]]
func vs_main(input: EntityVertexInput) -> ForwardEntityVertexOutput {
    let instance = instance_data[input.instance_index];
    let vertex = entity_vertex_data(input.vertex_index);
    let frame_part_vertex = mul(instance.frame_part_transform, float4(vertex.position, 1.0));
    let world_position = mul(instance.world, frame_part_vertex);

    var output: ForwardEntityVertexOutput;
    output.world_position = world_position;
    var clip_position = mul(global_uniforms.view_projection, world_position);

    // Screen-space translation of the whole sprite quad, in output pixels
    // (x right, y down). Used by the official body animations that shift the
    // body quad: kicked body (0x80), 4-way blur (0x1000), quake jitter
    // (0x2000), jump/land (0x10000/0x20000) and the manhole sink (0x100000).
    if (any(instance.screen_offset != float2(0.0, 0.0))) {
        let ndc = clip_position.xy / clip_position.w;
        let offset_ndc = float2(
            2.0 * instance.screen_offset.x / global_uniforms.forward_size.x,
            -2.0 * instance.screen_offset.y / global_uniforms.forward_size.y
        );
        clip_position = float4((ndc + offset_ndc) * clip_position.w, clip_position.z, clip_position.w);
    }

    // Assumptio pulse outline: expand the projected sprite box by
    // `screen_expansion` pixels on every edge. The official client expands
    // the screen-space bounding box, not the world-space sprite.
    if (instance.screen_expansion > 0.0) {
        let center_clip = mul(global_uniforms.view_projection, mul(instance.world, float4(0.0, 0.0, 0.0, 1.0)));
        let center_ndc = center_clip.xy / center_clip.w;
        let ndc = clip_position.xy / clip_position.w;
        let expansion = float2(
            2.0 * instance.screen_expansion / global_uniforms.forward_size.x,
            2.0 * instance.screen_expansion / global_uniforms.forward_size.y
        );
        let expanded = ndc + sign(ndc - center_ndc) * expansion;
        clip_position = float4(expanded * clip_position.w, clip_position.z, clip_position.w);
    }

    output.position = clip_position;
    output.texture_coordinates = instance.texture_position + vertex.texture_coordinates * instance.texture_size;

    if (instance.mirror != 0) {
        output.texture_coordinates.x = 1.0 - output.texture_coordinates.x;
    }

    // Entities are lit like a cylinder. The normal at the center points in the view direction
    // (away from the light when lit) and is rotated towards the edges of the sprite.
    let view_direction = global_uniforms.view.getRow(2);
    output.normal = rotateY(float3(view_direction.x, 0.0, view_direction.z), vertex.position.x);

    // Values are represented as proportions ranging from -1 to 1
    let proportion_x = instance.frame_size.x / SPRITE_MAX_SIZE_X;
    let proportion_y = instance.frame_size.y / SPRITE_MAX_SIZE_Y;

    // The depth multiplier and curvature multiplier is derived from the truth table of entity_vertex_data
    // Because we have to transform the vertex of the frame part, we can't use the depth and curvature
    // directly and are using the fact, that y / depth and x / curvature correlate to each other.
    // An offset is also added for frame parts not stay at the same depth.
    output.depth_offset = frame_part_vertex.y * proportion_y + instance.extra_depth_offset;
    output.curvature = frame_part_vertex.x * proportion_x;

    output.original_depth_offset = instance.depth_offset;
    output.original_curvature = instance.curvature;
    output.color = instance.color;
    output.flags = instance.flags;
    output.extra_light = instance.extra_light;
    output.shadow_anchor = mul(instance.world, float4(0.0, 0.0, 0.0, 1.0));
    return output;
}

[[shader("pixel")]]
func opaque_main(input: ForwardEntityVertexOutput) -> ForwardEntityFragmentOutput {
    return fragment(input);
}

[[shader("pixel")]]
func transparent_main(input: ForwardEntityVertexOutput) -> ForwardEntityWboitOutput {
    let frag = fragment(input);

    // Equation from https://casual-effects.blogspot.com/2015/03/implemented-weighted-blended-order.html
    let weight = clamp(pow(min(1.0, frag.color.a * 10.0) + 0.01, 3.0) * 1e8 * pow(frag.depth * 0.9, 3.0), 1e-2, 3e3);

    var output: ForwardEntityWboitOutput;
    output.accumulation = frag.color * weight;
    output.revealage = frag.color.a;
    output.depth = frag.depth;
    return output;
}

[ForceInline]
func fragment(input: ForwardEntityVertexOutput) -> ForwardEntityFragmentOutput {
    uint width, height;
    texture.GetDimensions(width, height);
    let texture_dimensions = float2(width, height);
    let inverse_texture_dimensions = float2(1.0) / texture_dimensions;

    let pixel_info = compute_pixel_weights(
        input.texture_coordinates,
        texture_dimensions,
        inverse_texture_dimensions,
        1.0
    );

    let diffuse_color = sample_bandlimited_pixel(
        texture,
        linear_sampler,
        input.texture_coordinates,
        pixel_info,
        0.0
    );

    var alpha_channel = diffuse_color.a;
    alpha_channel *= input.color.a;

    // Flat silhouette copies of the body (official 0x800/0x80000 outline):
    // unlit instance colour, texture alpha only.
    if ((input.flags & 2u) != 0u) {
        var flat_output: ForwardEntityFragmentOutput;
        // Premultiply in the opaque/WBOIT pipelines so transparent texels write
        // no colour (the old `white + dst` was the rectangular Assumptio veil);
        // the additive pipeline keeps the unpremultiplied colour.
        //
        // Convert the spec constant to a value first, exactly like PASS_MODE: a
        // direct select on ADDITIVE becomes a SPIR-V OpSpecConstantOp that naga
        // rejects ("UnsupportedInstruction(Type, SpecConstantOp)").
        let additive = uint(float(ADDITIVE));
        let additive_value = float(additive);
        let flat_scale = additive_value + (1.0 - additive_value) * alpha_channel;
        flat_output.color = float4(input.color.rgb * flat_scale, alpha_channel);

        // Outline copies are scaled 1-3% and must stay *behind* the body so
        // only their rim shows. A fixed reverse-z bias is safer than the layer
        // depth offset: equal depth let the additive copies flood the whole
        // silhouette, and the offset's view-space sign pushed them in front
        // (solid blue character). Farther = smaller reverse-z depth.
        flat_output.depth = saturate(input.position.z - 0.001);
        return flat_output;
    }

    var output: ForwardEntityFragmentOutput;

    // Workaround until WGPU supports `SpecConstantOp`
    let pass_mode = uint(float(PASS_MODE));

    if (pass_mode == 0 && (alpha_channel == 0.0 || alpha_channel <= (1.0 - ENTITY_OPAQUE_EPSILON))) {
        // Opaque pass can early exit if invisible or transparent pixel was found.
        discard;
    } else if (pass_mode == 1 && (alpha_channel == 0.0 || alpha_channel > (1.0 - ENTITY_OPAQUE_EPSILON))) {
        // Transparent pass can early exit if invisible or opaque pixel was found.
        discard;
    } else {
        // Calculate which tile this fragment belongs to
        let pixel_position = uint2(floor(input.position.xy));
        let tile_x = pixel_position.x / TILE_SIZE;
        let tile_y = pixel_position.y / TILE_SIZE;
        let tile_count_x = (global_uniforms.forward_size.x + TILE_SIZE - 1) / TILE_SIZE;
        let tile_index = tile_y * tile_count_x + tile_x;

        // Get the number of lights affecting this tile
        let light_count = light_count_texture.Load(int3(tile_x, tile_y, 0)).r;

        let normal = normalize(input.normal);

        // Adjust the sprite as if it was standing upright
        let depth_offset = input.depth_offset * input.original_depth_offset;
        let curvature_offset = (0.5 - pow(input.curvature, 2.0)) * input.original_curvature;
        let view_position = mul(global_uniforms.view, input.world_position);
        let adjusted_view_position = view_position - float4(0.0, 0.0, depth_offset + curvature_offset, 0.0);
        let adjusted_world_position = mul(global_uniforms.inverse_view, adjusted_view_position);
        let clip_position = mul(global_uniforms.view_projection, adjusted_world_position);
        let frag_depth = saturate(clip_position.z / clip_position.w);

        // Ambient light plus the night-only character/NPC fill.
        var ambient_light_contribution = global_uniforms.ambient_color.rgb
            + global_uniforms.moon_fill.rgb * global_uniforms.moon_fill.a;

        // Directional light
        let light_direction = normalize(-directional_light.direction.xyz);
        var light_percent = 1.0;

        if (global_uniforms.enhanced_lighting != 0) {
            light_percent = max(dot(light_direction, normal), 0.0);
        }

        // Shadow calculation. The sun shadow is sampled at the sprite part's
        // ground anchor instead of the fragment position: a billboard is tall
        // and can cross a shadow edge, which used to light (or shadow) only
        // half of the character (most visible while climbing a ladder).
        let anchor_clip = mul(global_uniforms.view_projection, input.shadow_anchor);
        let anchor_linear_view_z = depth::nonLinearToLinear(anchor_clip.z / anchor_clip.w);

        var partition_index: uint = 0;
        [unroll]
        for (var i: uint = 0; i < (PARTITION_COUNT - 1); i++) {
            if (anchor_linear_view_z >= directional_light_partitions[i].interval_end) {
                partition_index++;
            }
        }

        let shadow_position = mul(directional_light_partitions[partition_index].view_projection, input.shadow_anchor);
        var shadow_coords = shadow_position.xyz / shadow_position.w;
        let bias = global_uniforms.use_sdsm ? SDSM_ENTITY_DEPTH_BIAS : PPSM_ENTITY_DEPTH_BIAS;
        shadow_coords = float3(
            coordinate_space::clip_to_screen_space(shadow_coords.xy),
            // If the far plane of the shadow is in front of the drawn object, then it's value would be below 0.0.
            // That would create a false shadow, so we need to make sure the value is never below 0.0 so that this
            // phantom shadowing is not occurring (can happen when zooming).
            max(shadow_coords.z, 0.0) + bias
        );

        // Entities don't receive shadows of entities. The billboard of an entity is oriented
        // differently in the shadow map, so it would shadow itself. This also matches fading
        // entities, which never cast shadows onto entities.
        let ignore_entity_occluders = true;

        var visibility: float = 1.0;

        switch (global_uniforms.shadow_method) {
            case 0: {
                visibility = sample_directional_shadow(
                    float3(shadow_coords.xy, partition_index),
                    shadow_coords.z,
                    ignore_entity_occluders,
                    shadow_maps,
                    shadow_translucence,
                    shadow_map_sampler,
                    linear_sampler
                );
                break;
            }
            case 1: {
                uint shadow_width, shadow_height, shadow_depth;
                shadow_maps.GetDimensions(shadow_width, shadow_height, shadow_depth);
                let shadow_map_dimensions = uint2(shadow_width, shadow_height);
                visibility = get_pcf_shadow(partition_index, shadow_coords, shadow_map_dimensions, global_uniforms.shadow_detail, ignore_entity_occluders, shadow_maps, shadow_translucence, shadow_map_sampler, linear_sampler);
                break;
            }
            case 2: {
                visibility = get_pcf_pcss_shadow(partition_index, shadow_coords, ignore_entity_occluders, global_uniforms, directional_light_partitions, shadow_maps, shadow_translucence, shadow_map_sampler, linear_sampler, kernel_uniforms);
                break;
            }
        }

                // Keep 45% of the sun in shadow as a cheap sky/bounce fill:
        // bright outdoor maps have low authored ambient (prt_fild01: 0.3) and
        // the baked lightmap that used to fill shadows was removed, so fully
        // shadowed ground read almost black.
        let sun_visibility = lerp(0.45, 1.0, visibility);
        let directional_light_contribution = directional_light.color.rgb * light_percent * sun_visibility;

        // Point lights
        var point_light_contribution = float3(0.0);
        for (var index = 0; index < light_count; index++) {
            let light_index = tile_light_indices[tile_index].indices[index];
            let light = point_lights[light_index];
            let light_direction_point = normalize(adjusted_world_position.xyz - light.position.xyz);
            let light_percent_point = max(dot(light_direction_point, input.normal), 0.0);
            let light_distance = length(light.position.xyz - adjusted_world_position.xyz);
            let attenuation = calculate_attenuation(light_distance, light.range);
            var visibility_point = 1.0;

            // Only calculate shadows if the light contributes to the fragment.
            if (light.texture_index != 0 && light_percent_point * attenuation > 0.0) {
                let filter = create_point_shadow_filter(
                    adjusted_world_position.xyz,
                    normal,
                    light.position.xyz,
                    light_direction_point,
                    light.texture_index - 1,
                    // Entities don't receive point shadows of entities. The billboard of an entity
                    // is oriented differently in the shadow map, so it would shadow itself.
                    true,
                    global_uniforms,
                    point_shadow_maps,
                    point_shadow_translucence,
                    shadow_map_sampler,
                    linear_sampler,
                    kernel_uniforms
                );
                visibility_point = filter.visibility;
            }

            let intensity = 10.0;
            point_light_contribution += (light.color.rgb * intensity) * light_percent_point * attenuation * visibility_point;
        }

        let base_color = diffuse_color * input.color;

        let lighting_view = debug_lighting_view(
            global_uniforms.lighting_view,
            base_color.rgb,
            ambient_light_contribution,
            directional_light_contribution,
            point_light_contribution,
            float3(1.0, 1.0, 1.0),
            visibility,
            light_count
        );

        if (lighting_view.active) {
            output.color = float4(lighting_view.color, alpha_channel);
            output.depth = frag_depth;
            return output;
        }

        let light_contributions = saturate(ambient_light_contribution + directional_light_contribution + point_light_contribution);
        var color = base_color.rgb * light_contributions;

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

        // Soul Link and similar body tints multiply the shaded character color
        // instead of adding blue light to the ambient term (which turned the
        // whole sprite flat blue).
        if (input.extra_light.a > 0.0) {
            // The colour multiply for Soul Link lives in the status body tint;
            // this term only adds a little brightness back to the tinted
            // sprite. Adding (not multiplying) keeps the palette readable.
            color += input.extra_light.rgb * input.extra_light.a;
        }

        output.color = float4(color, alpha_channel);
        output.depth = frag_depth;
    }

    return output;
}