#language slang 2026

import depth_texture;
import globals;
import screen_space;
import transform;

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(0, 1)]] var scene_depth: DepthTexture2DMS;
[[vk::binding(1, 1)]] var previous_ao: Texture2D;

[[shader("vertex")]]
func vs_main(uint vertex_index : SV_VulkanVertexID) -> FullscreenVertex {
    return FullscreenVertex::new(vertex_index);
}

func view_position(uv: float2, depth: float) -> float3 {
    let ndc = float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let clip = float4(ndc, depth, 1.0);
    let view = mul(global_uniforms.inverse_projection, clip);
    return view.xyz / view.w;
}

/// One horizon-based AO estimate at `uv`. Kept separate so the bilateral
/// filter in `fs_main` can evaluate neighbouring pixels with their own depth.
func occlusion_at(uv: float2, depth: float, size: float2) -> float {
    let centre = view_position(uv, depth);
    let dx = ddx(centre);
    let dy = ddy(centre);
    var normal = normalize(cross(dx, dy));
    if (normal.z < 0.0) {
        normal = -normal;
    }

    // Two rings: a short contact ring catches wall/ground junctions (where a
    // single wide radius is too sparse), and the wider ring gives the broad
    // contact darkening RO's large floors need. `size` is the full-resolution
    // depth size; the AO target itself may be smaller.
    var occlusion = 0.0;
    var total_weight = 0.0;
    // Dense multi-ring horizon integration. The near rings provide contact
    // darkening; the far rings provide broad GTAO-like crevice shading.
    for (var ring = 0; ring < 4; ring++) {
        let radius = 4.0 + float(ring) * 4.0;
        let ring_weight = 1.0 / (1.0 + float(ring) * 1.5);
        for (var i = 0; i < 12; i++) {
            let angle = float(i) * 0.5235988;
            let offset = float2(cos(angle), sin(angle)) * radius / size;
            let tap_uv = clamp(uv + offset, float2(0.001), float2(0.999));
            let p = clamp(int2(floor(tap_uv * size)), int2(0, 0), int2(size) - int2(1, 1));
            let sample_depth = scene_depth.Load(int3(p, 0));

            if (sample_depth <= 0.0001) {
                continue;
            }

            let sample_position = view_position(tap_uv, sample_depth);
            let delta = sample_position - centre;
            let distance = length(delta);

            if (distance < 0.05 || distance > 24.0) {
                continue;
            }

            let horizon = dot(delta / distance, normal);
            occlusion += saturate(horizon - 0.08) * saturate(1.0 - distance / 24.0) * ring_weight;
            total_weight += ring_weight;
        }
    }

    return saturate(1.0 - (occlusion / max(total_weight, 1.0)) * 0.65);
}


/// Short screen-space raymarch from the surface toward the sun. This is the
/// contact-shadow term: it catches lamp bases and wall/ground junctions that
/// horizon AO cannot see because the occluder is vertical.
func contact_shadow(uv: float2, surface_depth: float, size: float2) -> float {
    // Disabled until the SSCT march is temporally stable; it currently
    // produces a hard visibility plane and moving bands.
    return 1.0;
    let steps = uint(global_uniforms.brightness.w);
    if (steps == 0) {
        return 1.0;
    }

    // Contact rays are only meaningful for surfaces the sun can hit from
    // above. Running them on vertical walls turns the march into moving bands.
    let centre_view = view_position(uv, surface_depth);
    let dxv = ddx(centre_view);
    let dyv = ddy(centre_view);
    var surface_normal = normalize(cross(dxv, dyv));
    if (surface_normal.z < 0.0) {
        surface_normal = -surface_normal;
    }
    if (abs(surface_normal.y) < 0.4) {
        return 1.0;
    }

    let ndc = float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let world_clip = float4(ndc, surface_depth, 1.0);
    let world4 = mul(global_uniforms.inverse_view_projection, world_clip);
    let world = world4.xyz / world4.w;
    let sun = normalize(global_uniforms.sun_direction.xyz);
    // Grazing sunlight makes the contact ray run almost parallel to the
    // ground and turns it into moving bands; contact shadows are not useful
    // near sunrise/sunset anyway.
    let sun_height = smoothstep(0.15, 0.45, abs(sun.y));
    if (sun_height <= 0.0) {
        return 1.0;
    }
    let start = world + float3(0.0, 0.15, 0.0);
    let march_distance = 1.0;
    var contact = 0.0;

    for (var i = 1; i <= steps; i++) {
        let t = march_distance * float(i) / float(steps);
        let point = start + sun * t;
        let point_clip = mul(global_uniforms.view_projection, float4(point, 1.0));
        if (point_clip.w <= 0.0) {
            break;
        }

        let point_ndc = point_clip.xy / point_clip.w;
        let tap_uv = float2(point_ndc.x * 0.5 + 0.5, 0.5 - point_ndc.y * 0.5);
        if (tap_uv.x <= 0.0 || tap_uv.x >= 1.0 || tap_uv.y <= 0.0 || tap_uv.y >= 1.0) {
            continue;
        }

        let p = clamp(int2(floor(tap_uv * size)), int2(0, 0), int2(size) - int2(1, 1));
        let sampled_depth = scene_depth.Load(p, 0);
        if (sampled_depth <= 0.0001) {
            continue;
        }

        let scene_linear = depth::nonLinearToLinear(sampled_depth);
        let point_linear = depth::nonLinearToLinear(point_clip.z / point_clip.w);
        let difference = point_linear - scene_linear;
        if (difference > 0.02 && difference < 0.8) {
            return 0.0;
        }
    }

    return 1.0;
}

[[shader("pixel")]]
func fs_main(input: FullscreenVertex) -> float4 {
    // The AO target is half resolution, but depth is still full resolution.
    // Derive the full-res pixel from the UV instead of the AO target pixel.
    let size = float2(global_uniforms.forward_size);
    let ao_size = max(size * global_uniforms.brightness.z, float2(1.0));
    let pixel = clamp(int2(floor(input.uv * size)), int2(0, 0), int2(size) - int2(1, 1));
    let depth = scene_depth.Load(pixel, 0);

    // Reverse-Z: 0 is the far plane (sky), which must stay unoccluded.
    if (depth <= 0.0001) {
        return float4(1.0);
    }

    // Depth-aware 5-tap bilateral filter. The centre weight is 1 and each
    // neighbour is weighted by its depth similarity, so contact darkening
    // is smoothed without bleeding across a foreground silhouette.
    let texel = 1.0 / ao_size;
    var ao_sum = occlusion_at(input.uv, depth, size);
    var weight_sum = 1.0;

    for (var i = 0; i < 4; i++) {
        let angle = 0.78539816 + float(i) * 1.57079633;
        let uv = clamp(input.uv + float2(cos(angle), sin(angle)) * texel * 1.5, float2(0.001), float2(0.999));
        let p = clamp(int2(floor(uv * size)), int2(0, 0), int2(size) - int2(1, 1));
        let neighbour_depth = scene_depth.Load(p, 0);
        if (neighbour_depth <= 0.0001) {
            continue;
        }

        let weight = 1.0 / (1.0 + abs(neighbour_depth - depth) * 120.0);
        ao_sum += occlusion_at(uv, neighbour_depth, size) * weight;
        weight_sum += weight;
    }

    let current_ao = saturate(ao_sum / weight_sum * contact_shadow(input.uv, depth, size));

    // Temporal reprojection: reconstruct world position, project it with the
    // previous frame's view-projection and blend the history AO. The history
    // is clamped around the current estimate to suppress ghosting.
    let ndc = float2(input.uv.x * 2.0 - 1.0, 1.0 - input.uv.y * 2.0);
    let world_clip = mul(global_uniforms.inverse_view_projection, float4(ndc, depth, 1.0));
    let world = world_clip.xyz / world_clip.w;
    let prev_clip = mul(global_uniforms.previous_view_projection, float4(world, 1.0));
    let prev_ndc = prev_clip.xy / max(prev_clip.w, 0.0001);
    let prev_uv = float2(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);

    if (prev_uv.x > 0.0 && prev_uv.x < 1.0 && prev_uv.y > 0.0 && prev_uv.y < 1.0) {
        let prev_pixel = clamp(int2(floor(prev_uv * ao_size)), int2(0, 0), int2(ao_size) - int2(1, 1));
        let history = clamp(previous_ao.Load(int3(prev_pixel, 0)).r, current_ao - 0.2, current_ao + 0.2);
        let ao = lerp(current_ao, saturate(history), 0.2);
        return float4(ao, ao, ao, 1.0);
    }

    return float4(current_ao, current_ao, current_ao, 1.0);
}
