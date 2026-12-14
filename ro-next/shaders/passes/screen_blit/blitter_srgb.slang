#language slang 2026

import screen_space;
import globals;
import transform;

[[vk::binding(0, 0)]] var global_uniforms: ConstantBuffer<GlobalUniforms>;
[[vk::binding(0, 1)]] var texture: Texture2D;

[[shader("vertex")]]
func vs_main(uint vertex_index : SV_VulkanVertexID) -> FullscreenVertex {
    return FullscreenVertex::new(vertex_index);
}

[[shader("pixel")]]
func fs_main(FullscreenVertex input) -> float4 {
    let srgb_color = texture.Load(int3(int2(input.position.xy), 0));

    // This path receives the raw sRGB texel (the non-sRGB path explicitly
    // encodes at the end). Decode it, lift luminance in linear space, and
    // encode again, so both surface formats produce the same image.
    let linear_color = color::srgb_to_linear(srgb_color.rgb);
    let brightness = max(global_uniforms.brightness.x, 1.0);
    let luma = dot(linear_color, float3(0.2126, 0.7152, 0.0722));
    let lifted_luma = pow(max(luma, 0.0), 1.0 / brightness);
    let scale = luma > 1e-5 ? lifted_luma / luma : 1.0;
    let lifted_srgb = color::linear_to_srgb(linear_color * scale);
    return float4(lifted_srgb, srgb_color.a);
}
