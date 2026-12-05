#language slang 2026

module weather_scene;

import globals;
import matrix;

static const var PI: float = 3.14159265;
static const var TAU: float = 6.2831853;

// The near-surface cloud deck. It is a thin slab of procedural density just
// above the ground: low enough that the player and buildings poke out of it,
// thick enough that it reads as a volume instead of a screen-space sheet.
static const var CLOUD_BASE_OFFSET: float = 2.0;
static const var CLOUD_THICKNESS: float = 20.0;
static const var CLOUD_EXTINCTION: float = 0.024;
static const var CLOUD_STEP_COUNT: int = 12;
static const var CLOUD_MAXIMUM_DISTANCE: float = 900.0;
static const var CLOUD_COVERAGE_LOW: float = 0.54;
static const var CLOUD_COVERAGE_HIGH: float = 0.70;

// Ground-hugging fog (weather kind 6). The client's standing head anchor is
// 21 world units, so half a character is ~10.5 units: the slab covers the
// legs/ground of a standing character but leaves the torso and head clear.
static const var GROUND_FOG_BASE_OFFSET: float = 0.4;
static const var GROUND_FOG_THICKNESS: float = 10.5;
static const var GROUND_FOG_EXTINCTION: float = 0.20;
static const var GROUND_FOG_STEP_COUNT: int = 10;
static const var GROUND_FOG_MAXIMUM_DISTANCE: float = 420.0;

func hash21(value: float2) -> float {
    var p = frac(float3(value.x, value.y, value.x) * float3(0.1031, 0.1030, 0.0973));
    p += dot(p, float3(p.y, p.z, p.x) + 33.33);
    return frac((p.x + p.y) * p.z);
}

func hash31(value: float3) -> float {
    var p = frac(value * float3(0.1031, 0.1030, 0.0973));
    p += dot(p, float3(p.y, p.z, p.x) + 33.33);
    return frac((p.x + p.y) * p.z);
}

func rotate2(value: float2, angle: float) -> float2 {
    let s = sin(angle);
    let c = cos(angle);
    return float2(value.x * c - value.y * s, value.x * s + value.y * c);
}

func sdEllipse(value: float2, radius: float2) -> float {
    let k = length(value / radius);
    return (k - 1.0) * min(radius.x, radius.y);
}

func sakuraShape(value: float2) -> float {
    // A single cherry-blossom petal with the characteristic notch at the tip.
    let petal = sdEllipse(value, float2(0.085, 0.038));
    let notch = sdEllipse(value - float2(0.0, 0.060), float2(0.025, 0.032));
    return max(petal, -notch);
}

func mapleShape(value: float2) -> float {
    let angle = atan2(value.y, value.x);
    let radius = 0.055 + 0.045 * abs(cos(angle * 2.5)) + 0.018 * abs(cos(angle * 5.0));
    return length(value) - radius;
}

func snowShape(value: float2) -> float {
    // Snow is rendered as a soft round flake. Sharp six-point stars looked
    // like paper cutouts at gameplay scale; a tiny radial modulation keeps a
    // hint of crystal structure without producing visible spikes.
    let radius = length(value);
    let angle = atan2(value.y, value.x);
    return radius - (0.036 + 0.004 * cos(6.0 * angle));
}

func noise2(value: float2) -> float {
    let i = floor(value);
    let f = frac(value);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + float2(1.0, 0.0));
    let c = hash21(i + float2(0.0, 1.0));
    let d = hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

func fbm2(value: float2) -> float {
    var total = 0.0;
    var amplitude = 0.5;
    var p = value;
    for (var i = 0; i < 5; i++) {
        total += noise2(p) * amplitude;
        p = p * 2.03 + float2(17.0, 9.0);
        amplitude *= 0.5;
    }
    return total;
}

func noise3(value: float3) -> float {
    let i = floor(value);
    let f = frac(value);
    let u = f * f * (3.0 - 2.0 * f);

    let n000 = hash31(i);
    let n100 = hash31(i + float3(1.0, 0.0, 0.0));
    let n010 = hash31(i + float3(0.0, 1.0, 0.0));
    let n110 = hash31(i + float3(1.0, 1.0, 0.0));
    let n001 = hash31(i + float3(0.0, 0.0, 1.0));
    let n101 = hash31(i + float3(1.0, 0.0, 1.0));
    let n011 = hash31(i + float3(0.0, 1.0, 1.0));
    let n111 = hash31(i + float3(1.0, 1.0, 1.0));

    let x00 = lerp(n000, n100, u.x);
    let x10 = lerp(n010, n110, u.x);
    let x01 = lerp(n001, n101, u.x);
    let x11 = lerp(n011, n111, u.x);

    return lerp(lerp(x00, x10, u.y), lerp(x01, x11, u.y), u.z);
}

func fbm3(value: float3) -> float {
    var total = 0.0;
    var amplitude = 0.5;
    var p = value;
    for (var i = 0; i < 3; i++) {
        total += noise3(p) * amplitude;
        p = p * 2.03 + float3(17.0, 9.0, 5.0);
        amplitude *= 0.5;
    }
    return total;
}

func windStrength(time: float) -> float {
    // A slow breeze plus occasional sharp gusts.
    let breeze = 0.5 + 0.5 * sin(time * 0.13 + 0.4);
    let gust = pow(max(0.0, sin(time * 0.37 + 1.7)), 8.0);
    return 0.10 + 0.16 * breeze + 0.55 * gust;
}

func gustAt(uv: float2, time: float) -> float2 {
    // A travelling gust cell. Only particles inside its footprint react, so
    // the whole screen doesn't lurch sideways at the same time.
    let center = float2(0.5 + 0.35 * sin(time * 0.13 + 0.7), 0.45 + 0.28 * cos(time * 0.10 + 1.9));
    let delta = (uv - center) * float2(1.0, 1.25);
    let influence = exp(-dot(delta, delta) * 12.0);
    let pulse = pow(max(0.0, sin(time * 0.41 + 0.3)), 6.0);
    let direction = normalize(float2(cos(time * 0.17), 0.22 + 0.22 * sin(time * 0.11)));
    return direction * influence * pulse * 0.10;
}

func particleLayer(
    uv: float2,
    aspect: float,
    density: float,
    speed: float,
    seed: float,
    shape: uint,
    tint: float3,
    time: float,
    depth: float,
    direction: float2,
    globals: GlobalUniforms
) -> float4 {
    let wind = windStrength(time);
    // Near layers drift faster than far layers, and camera movement shifts
    // them more, which gives the flat screen-space particles parallax depth.
    let parallax = globals.camera_position.xz * (-0.0018 * depth);
    var p = float2(uv.x * aspect, uv.y) + float2(parallax.x, parallax.y * 0.35);
    p += direction * time * (0.020 + speed * 0.55);
    // Screen UV points down. Subtracting from the sample coordinate makes the
    // pattern travel down the screen; the old + was moving petals upward.
    p.y -= time * speed * 1.6;
    let cell = floor(p * density);
    let local_cell = frac(p * density);
    let random = hash21(cell + float2(seed, seed * 1.7));
    let center = float2(0.16 + 0.68 * hash21(cell + float2(1.0, seed)), 0.16 + 0.68 * hash21(cell + float2(seed, 2.0)));
    var local = local_cell - center;
    // Sway and local gust displacement. The gust uses the particle's screen
    // position, so it moves one patch of petals/flakes rather than the field.
    let gust = gustAt(uv + float2(seed * 0.07, seed * 0.04), time);
    local += gust * (0.35 + depth);
    local.x += sin(time * (1.2 + random * 0.9) + random * TAU) * wind * 0.055;

    // 3D tumble: a flat petal/flake is projected through roll (screen-plane
    // spin), yaw (around the vertical axis) and pitch (around the horizontal
    // axis). Dividing by the projected axis lengths makes the particle turn
    // edge-on and open up again, instead of only spinning like a sticker.
    let spin_roll = random * TAU + time * (0.5 + random * 1.1);
    var spin_yaw = random * TAU + time * (0.35 + random * 1.35);
    var spin_pitch = random * TAU + time * (0.28 + random * 1.55);
    if (shape == 2u) {
        // Snow should keep most of its face visible; full edge-on tumbling
        // turns the six arms into thin dashes.
        spin_yaw *= 0.38;
        spin_pitch *= 0.38;
    }
    local = rotate2(local, spin_roll);
    let yaw_cos = max(abs(cos(spin_yaw)), 0.24);
    let pitch_cos = max(abs(cos(spin_pitch)), 0.24);
    local = float2(local.x / yaw_cos, local.y / pitch_cos);

    // Smaller base particles; zooming in makes them slightly larger because
    // the screen-space shader does not inherit the camera projection's scale.
    let zoom = clamp(globals.weather.w, 0.65, 1.6);
    var scale = (0.34 + 0.22 * hash21(cell + float2(3.0, seed))) * (0.62 + depth * 0.55) * zoom;
    if (shape == 2u) {
        // Snowflakes are tiny specks at normal camera distance.
        scale *= 0.42;
    }

    let shaped = local / scale;
    var distance = 0.0;
    if (shape == 0u) {
        distance = sakuraShape(shaped);
    } else if (shape == 1u) {
        distance = mapleShape(shaped);
    } else {
        distance = snowShape(shaped);
    }

    // Depth shading: the near face is a little brighter than the edge.
    let face = smoothstep(0.0, -0.055, distance);
    let shaded = tint * (0.72 + 0.28 * face);
    var alpha = smoothstep(0.012, -0.012, distance) * (0.38 + 0.28 * random) * (0.55 + depth * 0.55);

    if (shape == 2u) {
        // Small soft speck; only a faint atmospheric halo. The previous wide
        // halo made the flakes read as large glowing orbs.
        let radial = length(shaped);
        let core = smoothstep(0.060, 0.0, radial);
        let halo = smoothstep(0.18, 0.0, radial) * (0.010 + 0.008 * depth);
        let snow_alpha = (core * 0.30 + halo) * (0.55 + 0.25 * random) * (0.55 + depth * 0.5);
        let snow_tint = lerp(tint, float3(0.82, 0.88, 1.0), 0.30);
        return float4(snow_tint * (0.82 + 0.18 * core), min(0.34, snow_alpha));
    }

    return float4(shaded, alpha);
}

func weatherParticles(uv: float2, kind: uint, time: float, intensity: float, globals: GlobalUniforms) -> float4 {
    let aspect = max(1.0, float(globals.forward_size.x) / max(1.0, float(globals.forward_size.y)));
    var result = float4(0.0);

    if (kind == 1u) {
        // Three parallax layers: far, middle, near.
        result += particleLayer(uv, aspect, 2.4, 0.055, 1.0, 2u, float3(0.82, 0.90, 1.0), time, 0.30, float2(-0.45, 1.0), globals) * 0.55;
        result += particleLayer(uv + float2(0.31, 0.17), aspect, 3.0, 0.085, 4.0, 2u, float3(0.92, 0.96, 1.0), time, 0.62, float2(0.30, 1.0), globals) * 0.78;
        result += particleLayer(uv + float2(0.64, 0.38), aspect, 2.2, 0.12, 9.0, 2u, float3(1.0, 1.0, 1.0), time, 1.0, float2(-0.12, 1.0), globals) * 0.95;
    } else if (kind == 2u) {
        result += particleLayer(uv, aspect, 2.2, 0.035, 2.0, 0u, float3(1.0, 0.72, 0.82), time, 0.30, float2(-0.55, 1.0), globals) * 0.50;
        result += particleLayer(uv + float2(0.43, 0.21), aspect, 3.0, 0.050, 7.0, 0u, float3(1.0, 0.58, 0.74), time, 0.62, float2(0.38, 1.0), globals) * 0.72;
        result += particleLayer(uv + float2(0.72, 0.44), aspect, 2.0, 0.070, 12.0, 0u, float3(1.0, 0.86, 0.90), time, 1.0, float2(-0.18, 1.0), globals) * 0.95;
    } else if (kind == 3u) {
        result += particleLayer(uv, aspect, 1.8, 0.022, 3.0, 1u, float3(0.78, 0.34, 0.12), time, 0.30, float2(-0.50, 1.0), globals) * 0.55;
        result += particleLayer(uv + float2(0.37, 0.41), aspect, 2.6, 0.032, 8.0, 1u, float3(0.92, 0.48, 0.16), time, 0.62, float2(0.32, 1.0), globals) * 0.78;
        result += particleLayer(uv + float2(0.66, 0.23), aspect, 1.9, 0.045, 13.0, 1u, float3(1.0, 0.62, 0.22), time, 1.0, float2(-0.15, 1.0), globals) * 0.95;
    }

    result.a = min(1.0, result.a) * intensity;
    return result;
}

// One layer of drifting noise. The low-frequency domain warp breaks up the
// regular FBM lattice and gives the layer a soft, rolling edge instead of a
// static grain.
func cloudLayer(
    p: float2,
    camera_offset: float2,
    time: float,
    scale: float,
    direction: float2,
    speed: float,
    parallax: float,
    color: float3,
    opacity: float
) -> float4 {
    let base = p * scale + camera_offset * parallax + direction * time * speed;
    let warp = float2(
        fbm2(base * 0.75 + float2(1.7, 9.2) + direction.yx * time * speed * 0.6),
        fbm2(base * 0.75 + float2(8.3, 2.8) - direction * time * speed * 0.5)
    );
    let n = fbm2(base + (warp - 0.5) * 1.35);
    let density = smoothstep(0.34, 0.78, n) * opacity;
    return float4(color, density);
}

func weatherSheets(uv: float2, kind: uint, time: float, intensity: float, globals: GlobalUniforms) -> float4 {
    let aspect = max(1.0, float(globals.forward_size.x) / max(1.0, float(globals.forward_size.y)));
    let p = float2(uv.x * aspect, uv.y);
    // World anchoring: invert Z against the camera scroll so walking north
    // slides the fog south (and walking south slides it north), rather than
    // adding the player's movement to the fog's own drift.
    let camera_offset = float2(globals.camera_position.x, -globals.camera_position.z);

    if (kind == 4u) {
        // The high overcast is deliberately faint: the near-surface cloud deck
        // in `volumetricClouds` carries the weather, not this flat veil.
        let far = cloudLayer(p, camera_offset, time, 1.7, float2(-0.4, 0.9), 0.45, 0.008, float3(0.72, 0.80, 0.94), 0.032 * intensity);
        let near = cloudLayer(p, camera_offset, time, 3.4, float2(0.7, 0.5), 0.80, 0.016, float3(0.84, 0.88, 1.0), 0.040 * intensity);
        let alpha = far.a + near.a * (1.0 - far.a);
        let color = (far.rgb * far.a + near.rgb * near.a) / max(alpha, 0.0001);
        return float4(color, alpha);
    }

    if (kind == 5u) {
        // Three independent fog layers: broad background, rolling middle and
        // fast low wisps. Each has a different direction and parallax factor.
        let far = cloudLayer(p, camera_offset, time, 1.3, float2(-0.35, 0.9), 0.075, 0.010, float3(0.52, 0.61, 0.74), 0.050 * intensity);
        let middle = cloudLayer(p, camera_offset, time, 2.4, float2(0.75, 0.45), 0.125, 0.024, float3(0.64, 0.72, 0.84), 0.040 * intensity);
        let near = cloudLayer(p, camera_offset, time, 4.3, float2(-0.8, 0.2), 0.220, 0.045, float3(0.76, 0.82, 0.92), 0.030 * intensity);

        let alpha = far.a + middle.a * (1.0 - far.a) + near.a * (1.0 - far.a) * (1.0 - middle.a);
        let color = (far.rgb * far.a + middle.rgb * middle.a + near.rgb * near.a) / max(alpha, 0.0001);
        return float4(color, alpha);
    }
    return float4(0.0);
}

/// Reconstruct the world-space position of the scene at `uv` from its
/// reverse-Z depth buffer value.
func reconstructWorldPosition(uv: float2, depth_value: float, globals: GlobalUniforms) -> float3 {
    let ndc = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth_value, 1.0);
    let world = mul(globals.inverse_view_projection, ndc);
    return world.xyz / world.w;
}

/// Distance from the camera to the opaque scene at `uv`. Sky (reverse-Z depth
/// 0) reports a far distance so the cloud deck still covers it.
public func sceneDistance(uv: float2, depth_value: float, globals: GlobalUniforms) -> float {
    if (depth_value <= 0.0) {
        return 1.0e6;
    }
    return length(reconstructWorldPosition(uv, depth_value, globals) - globals.camera_position.xyz);
}

/// Height of the ground under the player, used to keep the cloud deck anchored
/// to the map instead of an absolute y=0 plane.
public func groundHeight(uv: float2, depth_value: float, globals: GlobalUniforms) -> float {
    if (depth_value <= 0.0) {
        return 0.0;
    }
    return reconstructWorldPosition(uv, depth_value, globals).y;
}

/// World-space direction of the camera ray through `uv`.
func cameraRay(uv: float2, globals: GlobalUniforms) -> float3 {
    let ndc = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let world = mul(globals.inverse_view_projection, ndc);
    return normalize(world.xyz / world.w - globals.camera_position.xyz);
}

/// Density of the near-surface cloud deck at a world position.
func cloudDensity(position: float3, base: float, top: float, time: float) -> float {
    let h = (position.y - base) / (top - base);
    if (h < 0.0 || h > 1.0) {
        return 0.0;
    }

    // Dense just above the ground, tapering into wisps at the top. The sharp
    // lower edge keeps the deck from swallowing the player's feet.
    let profile = smoothstep(0.0, 0.10, h) * (1.0 - smoothstep(0.28, 0.95, h));

    // One low-frequency warp breaks up the lattice; the main field is a
    // three-octave 3D noise so the deck has real vertical structure.
    let drift = float3(time * 1.15, time * 0.05, time * 0.55);
    let q = (position + drift) * 0.10;
    let warp = noise3(q * 0.55 + float3(2.3, 5.1, 8.7)) - 0.5;
    let shape = fbm3(q + float3(warp * 0.85, warp * 0.15, warp * 0.45));

    let coverage = smoothstep(CLOUD_COVERAGE_LOW, CLOUD_COVERAGE_HIGH, shape);
    return profile * coverage * CLOUD_EXTINCTION;
}

/// Density of the low ground fog at a world position.
///
/// Like the cloud deck, but compressed into half a character height and much
/// denser near the ground: almost all extinction happens below the waist, so
/// characters stand out of it while the terrain behind them fades.
func groundFogDensity(position: float3, base: float, top: float, time: float) -> float {
    let h = (position.y - base) / (top - base);
    if (h < 0.0 || h > 1.0) {
        return 0.0;
    }

    // Dense at the ground, thinning only in the upper quarter of the slab.
    let profile = smoothstep(0.0, 0.06, h) * (1.0 - smoothstep(0.70, 1.0, h));

    let drift = float3(time * 0.65, time * 0.02, time * 0.30);
    let q = (position + drift) * 0.16;
    let warp = noise3(q * 0.60 + float3(4.1, 1.7, 6.3)) - 0.5;
    let shape = fbm3(q + float3(warp * 0.70, warp * 0.20, warp * 0.50));

    let coverage = smoothstep(0.30, 0.68, shape);
    return profile * coverage * GROUND_FOG_EXTINCTION;
}

/// Raymarch the ground-hugging fog slab and return premultiplied colour.
func volumetricGroundFog(
    uv: float2,
    distance_to_scene: float,
    ground_y: float,
    time: float,
    intensity: float,
    globals: GlobalUniforms
) -> float4 {
    let base = ground_y + GROUND_FOG_BASE_OFFSET;
    let top = base + GROUND_FOG_THICKNESS;
    let origin = globals.camera_position.xyz;
    let direction = cameraRay(uv, globals);

    if (abs(direction.y) < 0.0001) {
        return float4(0.0);
    }

    var t0 = (base - origin.y) / direction.y;
    var t1 = (top - origin.y) / direction.y;
    if (t0 > t1) {
        let swap = t0;
        t0 = t1;
        t1 = swap;
    }

    t0 = max(t0, 0.0);
    t1 = min(t1, min(distance_to_scene, GROUND_FOG_MAXIMUM_DISTANCE));
    if (t1 <= t0) {
        return float4(0.0);
    }

    let step_size = (t1 - t0) / float(GROUND_FOG_STEP_COUNT);
    let screen_size = float2(float(globals.forward_size.x), float(globals.forward_size.y));
    let jitter = hash21(uv * screen_size + float2(time * 5.0, time * 2.0));

    let ambient = max(globals.ambient_color.rgb, float3(0.04, 0.05, 0.08));
    let fog_enabled = clamp(globals.fog_color.a, 0.0, 1.0);

    var transmittance = 1.0;
    var scattered = float3(0.0);

    for (var i = 0; i < GROUND_FOG_STEP_COUNT; i++) {
        let t = t0 + (float(i) + jitter) * step_size;
        let position = origin + direction * t;
        let density = groundFogDensity(position, base, top, time);
        if (density > 0.0001) {
            let h = saturate((position.y - base) / GROUND_FOG_THICKNESS);
            // The fog is lit from above: brighter towards the top of the slab.
            let shade = lerp(0.58, 0.92, smoothstep(0.0, 1.0, h));
            let luma = dot(ambient, float3(0.299, 0.587, 0.114));
            let night = clamp(globals.moon_fill.a / 0.55, 0.0, 1.0);
            let lit = (0.84 + 0.18 * saturate(luma)) * (1.0 - 0.50 * night);
            var color = float3(0.80, 0.84, 0.90) * shade * lit;

            // Blend into the map fog so the slab has no hard far edge.
            let fog_mix = smoothstep(120.0, 380.0, t) * fog_enabled;
            color = lerp(color, globals.fog_color.rgb, fog_mix);

            let sample_alpha = 1.0 - exp(-density * step_size);
            scattered += transmittance * sample_alpha * color;
            transmittance *= 1.0 - sample_alpha;
            if (transmittance < 0.015) {
                break;
            }
        }
    }

    let alpha = (1.0 - transmittance) * intensity;
    return float4(scattered * intensity, alpha);
}

/// Raymarch the near-surface cloud deck and return premultiplied colour.
func volumetricClouds(
    uv: float2,
    distance_to_scene: float,
    ground_y: float,
    time: float,
    intensity: float,
    globals: GlobalUniforms
) -> float4 {
    let base = ground_y + CLOUD_BASE_OFFSET;
    let top = base + CLOUD_THICKNESS;
    let origin = globals.camera_position.xyz;
    let direction = cameraRay(uv, globals);

    if (abs(direction.y) < 0.0001) {
        return float4(0.0);
    }

    var t0 = (base - origin.y) / direction.y;
    var t1 = (top - origin.y) / direction.y;
    if (t0 > t1) {
        let swap = t0;
        t0 = t1;
        t1 = swap;
    }

    t0 = max(t0, 0.0);
    t1 = min(t1, min(distance_to_scene, CLOUD_MAXIMUM_DISTANCE));
    if (t1 <= t0) {
        return float4(0.0);
    }

    let step_size = (t1 - t0) / float(CLOUD_STEP_COUNT);
    let screen_size = float2(float(globals.forward_size.x), float(globals.forward_size.y));
    let jitter = hash21(uv * screen_size + float2(time * 6.0, time * 3.0));

    let ambient = max(globals.ambient_color.rgb, float3(0.04, 0.05, 0.08));
    let fog_enabled = clamp(globals.fog_color.a, 0.0, 1.0);

    var transmittance = 1.0;
    var scattered = float3(0.0);

    for (var i = 0; i < CLOUD_STEP_COUNT; i++) {
        let t = t0 + (float(i) + jitter) * step_size;
        let position = origin + direction * t;
        let density = cloudDensity(position, base, top, time);
        if (density > 0.0001) {
            let h = saturate((position.y - base) / CLOUD_THICKNESS);
            // Light from above: the billow tops are bright, the underside is
            // cooler and darker.
            let shade = lerp(0.72, 1.12, smoothstep(0.05, 0.55, h));
            let luma = dot(ambient, float3(0.299, 0.587, 0.114));
            let night = clamp(globals.moon_fill.a / 0.55, 0.0, 1.0);
            let lit = (0.86 + 0.20 * saturate(luma)) * (1.0 - 0.55 * night);
            var color = float3(0.94, 0.96, 1.0) * shade * lit;

            // Distant cloud melts into the scene fog; the deck has no hard
            // edge against the horizon.
            let fog_mix = smoothstep(380.0, 760.0, t) * fog_enabled;
            color = lerp(color, globals.fog_color.rgb, fog_mix);

            let sample_alpha = 1.0 - exp(-density * step_size);
            scattered += transmittance * sample_alpha * color;
            transmittance *= 1.0 - sample_alpha;
            if (transmittance < 0.015) {
                break;
            }
        }
    }

    let alpha = (1.0 - transmittance) * intensity;
    return float4(scattered * intensity, alpha);
}

/// Everything the weather post-processing pass composites over the scene.
public func renderWeather(
    uv: float2,
    kind: uint,
    time: float,
    intensity: float,
    distance_to_scene: float,
    ground_y: float,
    globals: GlobalUniforms
) -> float4 {
    let particles = weatherParticles(uv, kind, time, intensity, globals);
    let sheets = weatherSheets(uv, kind, time, intensity, globals);
    let over = particles.rgb * particles.a + sheets.rgb * sheets.a;
    let over_alpha = particles.a + sheets.a * (1.0 - particles.a);

    if (kind == 4u) {
        // The near-surface deck sits in front of the faint high overcast.
        let clouds = volumetricClouds(uv, distance_to_scene, ground_y, time, intensity, globals);
        let color = clouds.rgb + (1.0 - clouds.a) * over;
        let alpha = clouds.a + (1.0 - clouds.a) * over_alpha;
        return float4(color, alpha);
    }

    if (kind == 6u) {
        // Dense ground fog: half a character tall, so it hides the ground and
        // the lower legs but leaves the characters themselves visible.
        let fog = volumetricGroundFog(uv, distance_to_scene, ground_y, time, intensity, globals);
        let color = fog.rgb + (1.0 - fog.a) * over;
        let alpha = fog.a + (1.0 - fog.a) * over_alpha;
        return float4(color, alpha);
    }

    let color = particles.rgb * particles.a + sheets.rgb * sheets.a;
    let alpha = particles.a + sheets.a * (1.0 - particles.a);
    return float4(color, alpha);
}
