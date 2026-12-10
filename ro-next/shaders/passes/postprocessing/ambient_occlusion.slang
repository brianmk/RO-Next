#language slang 2026

import depth_texture;
import globals;
import screen_space;

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(0, 1)]] var scene_depth: DepthTexture2D;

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

[[shader("pixel")]]
func fs_main(input: FullscreenVertex) -> float4 {
    let size = float2(global_uniforms.forward_size);
    let pixel = clamp(int2(floor(input.position.xy)), int2(0, 0), int2(size) - int2(1, 1));
    let depth = scene_depth.Load(int3(pixel, 0));

    // Reverse-Z: 0 is the far plane (sky), which must stay unoccluded.
    if (depth <= 0.0001) {
        return float4(1.0);
    }

    let centre = view_position(input.uv, depth);
    let dx = ddx(centre);
    let dy = ddy(centre);
    var normal = normalize(cross(dx, dy));
    if (normal.z < 0.0) {
        normal = -normal;
    }

    // Eight horizon taps at two radii. This is cheap and enough for the
    // contact darkening RO's large flat surfaces need; it is not a full GTAO.
    let radius = 18.0;
    var occlusion = 0.0;
    for (var i = 0; i < 8; i++) {
        let angle = float(i) * 0.78539816;
        let offset = float2(cos(angle), sin(angle)) * radius / size;
        let uv = clamp(input.uv + offset, float2(0.001), float2(0.999));
        let p = clamp(int2(floor(uv * size)), int2(0, 0), int2(size) - int2(1, 1));
        let sample_depth = scene_depth.Load(int3(p, 0));

        if (sample_depth <= 0.0001) {
            continue;
        }

        let sample_position = view_position(uv, sample_depth);
        let delta = sample_position - centre;
        let distance = length(delta);

        if (distance < 0.05 || distance > 45.0) {
            continue;
        }

        let horizon = dot(delta / distance, normal);
        occlusion += saturate(horizon - 0.08) * saturate(1.0 - distance / 45.0);
    }

    let ao = saturate(1.0 - (occlusion / 8.0) * 0.65);
    return float4(ao, ao, ao, 1.0);
}
