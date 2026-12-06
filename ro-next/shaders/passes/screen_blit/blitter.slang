#language slang 2026

import screen_space;
import transform;
import globals;

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(0, 1)]] var texture: Texture2D;

[[shader("vertex")]]
func vs_main(uint vertex_index : SV_VulkanVertexID) -> FullscreenVertex {
    return FullscreenVertex::new(vertex_index);
}

[[shader("pixel")]]
func fs_main(FullscreenVertex input) -> float4 {
    let brightness = max(global_uniforms.brightness.x, 1.0);
    let linear_color = texture.Load(int3(int2(input.position.xy), 0));
    // Gamma-style lift on luminance only, so dark pixels (night maps) gain
    // much more than bright ones without exaggerating the scene's colour tint.
    let luma = dot(linear_color.rgb, float3(0.2126, 0.7152, 0.0722));
    let lifted_luma = pow(max(luma, 0.0), 1.0 / brightness);
    let scale = luma > 1e-5 ? lifted_luma / luma : 1.0;
    let srgb_color = color::linear_to_srgb(linear_color.rgb * scale);
    return float4(srgb_color.rgb, linear_color.a);
}
