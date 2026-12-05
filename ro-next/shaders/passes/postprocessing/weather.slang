#language slang 2026

import globals;
import screen_space;
import depth_texture;
import weather_scene;

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(0, 1)]] var scene_depth: DepthTexture2D;

[[shader("vertex")]]
func vs_main(uint vertex_index : SV_VulkanVertexID) -> FullscreenVertex {
    return FullscreenVertex::new(vertex_index);
}

[[shader("pixel")]]
func fs_main(input: FullscreenVertex) -> float4 {
    let kind = uint(global_uniforms.weather.x + 0.5);
    if (kind == 0u) {
        return float4(0.0);
    }

    let size = int2(global_uniforms.forward_size.x, global_uniforms.forward_size.y);
    let pixel = clamp(int2(floor(input.position.xy)), int2(0, 0), size - int2(1, 1));
    let depth = scene_depth.Load(int3(pixel, 0));

    // The player camera always looks at the focus point, so a sample a little
    // below the screen centre lands on the ground the player stands on.
    let ground_uv = float2(0.5, 0.62);
    let ground_pixel = clamp(int2(ground_uv * float2(size)), int2(0, 0), size - int2(1, 1));
    let ground_depth = scene_depth.Load(int3(ground_pixel, 0));

    let distance_to_scene = sceneDistance(input.uv, depth, global_uniforms);
    let ground_y = groundHeight(ground_uv, ground_depth, global_uniforms);

    return renderWeather(
        input.uv,
        kind,
        global_uniforms.weather.y,
        global_uniforms.weather.z,
        distance_to_scene,
        ground_y,
        global_uniforms,
    );
}
