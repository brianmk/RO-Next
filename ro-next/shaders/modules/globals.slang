#language slang 2026

module globals;

public struct GlobalUniforms {
    public var view_projection: float4x4;
    public var view: float4x4;
    public var inverse_view: float4x4;
    public var inverse_projection: float4x4;
    public var inverse_view_projection: float4x4;
    public var indicator_positions: float4x4;
    public var indicator_color: float4;
    public var ambient_color: float4;
    public var camera_position: float4;
    public var forward_size: uint2;
    public var interface_size: uint2;
    public var pointer_position: uint2;
    public var animation_timer: float;
    public var point_light_count: uint;
    public var enhanced_lighting: uint;
    public var shadow_method: uint;
    public var shadow_detail: uint;
    public var use_sdsm: uint;
    public var stylized_lighting: uint;
    // Scene fog: rgb is the fog colour, a is the "fog enabled" mask.
    public var fog_color: float4;
    // Scene fog distance window (near, far).
    public var fog_range: float2;
    public var _fog_padding: float2;
    // Character/NPC-only night fill: rgb colour, a intensity.
    public var moon_fill: float4;
    // Procedural weather: x kind, y time, z intensity, w seed.
    public var weather: float4;
    // Debug illumination view, one of `LIGHTING_VIEW_*` in `forward.slang`.
    public var lighting_view: uint;
    public var _lighting_view_padding: uint3;
    // Baked GND lightmap strength: x is the share applied to the ambient term,
    // y the share applied to the sun. `1.0` uses the lightmap as authored,
    // `0.0` ignores it (fully dynamic lighting).
    public var baked_light_strength: float2;
    public var _baked_light_padding: float2;
    // Final-image brightness multiplier (x = 1.0 = unchanged), applied by the
    // screen blit after the interface has been composited.
    public var brightness: float4;
    // Direction from the surface toward the sun (world space), for SSCT.
    public var sun_direction: float4;
    public var previous_view_projection: float4x4;
};
