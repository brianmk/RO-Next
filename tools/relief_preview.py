#!/usr/bin/env python3
"""Offline preview: normal mapping vs displaced ground geometry.

Renders one real RO ground texture (a GND surface is 10 world units square, so
the texture tiles every 10 units) under two shading models that share the same
lighting:

  * "normal map": flat plane, per-pixel normal from the height gradient.
  * "displaced": ray-marches the same height field, so the result has real
    parallax, self-occlusion and silhouettes -- what a tessellated + displaced
    ground would look like.

Both use the same albedo, light and ambient terms, so the only difference is
geometry. Used to judge whether tessellation is worth it at RO's camera angles.

    python3 tools/relief_preview.py --texture <bmp> --out preview.png
"""

from __future__ import annotations

import argparse
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def sample_wrap(image: np.ndarray, uv: np.ndarray) -> np.ndarray:
    """Bilinear sample of an HxWxC image with wrap addressing (uv in turns)."""
    height, width = image.shape[:2]
    x = (uv[..., 0] % 1.0) * width - 0.5
    y = (uv[..., 1] % 1.0) * height - 0.5
    x0 = np.floor(x).astype(np.int64)
    y0 = np.floor(y).astype(np.int64)
    fx = (x - x0)[..., None]
    fy = (y - y0)[..., None]
    x0m, x1m = x0 % width, (x0 + 1) % width
    y0m, y1m = y0 % height, (y0 + 1) % height
    top = image[y0m, x0m] * (1 - fx) + image[y0m, x1m] * fx
    bottom = image[y1m, x0m] * (1 - fx) + image[y1m, x1m] * fx
    return top * (1 - fy) + bottom * fy


def height_field(albedo: np.ndarray, amplitude: float) -> np.ndarray:
    """A cheap height map derived from luminance (what you get with no authored heights)."""
    luma = 0.299 * albedo[..., 0] + 0.587 * albedo[..., 1] + 0.114 * albedo[..., 2]
    blurred = luma
    for _ in range(2):
        blurred = (
            blurred
            + np.roll(blurred, 1, 0)
            + np.roll(blurred, -1, 0)
            + np.roll(blurred, 1, 1)
            + np.roll(blurred, -1, 1)
        ) / 5.0
    low = np.percentile(blurred, 2.0)
    high = np.percentile(blurred, 98.0)
    normalized = np.clip((blurred - low) / max(high - low, 1e-6), 0.0, 1.0)
    return normalized * amplitude


def normal_from_height(height: np.ndarray, texel_world: float, amplitude: float) -> np.ndarray:
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / (2.0 * texel_world)
    dz = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / (2.0 * texel_world)
    normal = np.stack([-dx, np.ones_like(dx), -dz], axis=-1)
    return normal / np.linalg.norm(normal, axis=-1, keepdims=True)


def build_camera(eye: np.ndarray, target: np.ndarray, fov_deg: float, width: int, height: int):
    forward = target - eye
    forward /= np.linalg.norm(forward)
    right = np.cross(forward, np.array([0.0, 1.0, 0.0]))
    right /= np.linalg.norm(right)
    up = np.cross(right, forward)

    aspect = width / height
    tan_half = math.tan(math.radians(fov_deg) * 0.5)
    ys, xs = np.mgrid[0:height, 0:width].astype(np.float32)
    ndc_x = (xs + 0.5) / width * 2.0 - 1.0
    ndc_y = 1.0 - (ys + 0.5) / height * 2.0
    directions = (
        forward[None, None, :]
        + right[None, None, :] * (ndc_x[..., None] * tan_half * aspect)
        + up[None, None, :] * (ndc_y[..., None] * tan_half)
    )
    directions /= np.linalg.norm(directions, axis=-1, keepdims=True)
    return directions


def shade(albedo, normal, view, light, ambient=0.42, diffuse=0.62, specular=0.12, shininess=24.0):
    ndl = np.clip((normal * light).sum(-1), 0.0, None)
    half = light + view
    half /= np.linalg.norm(half, axis=-1, keepdims=True)
    spec = np.clip((normal * half).sum(-1), 0.0, None) ** shininess
    return albedo * (ambient + diffuse * ndl[..., None]) + specular * spec[..., None]


def render(texture: np.ndarray, height: np.ndarray, normal_map: np.ndarray, eye, target, fov, size, tile_world, displaced):
    width, height_px = size
    directions = build_camera(np.array(eye, np.float32), np.array(target, np.float32), fov, width, height_px)
    origin = np.array(eye, np.float32)
    light = np.array([-0.42, 0.78, 0.46], np.float32)
    light /= np.linalg.norm(light)

    with np.errstate(divide="ignore", invalid="ignore"):
        plane_t = -origin[1] / directions[..., 1]
    hit = np.isfinite(plane_t) & (plane_t > 0)
    points = origin[None, None, :] + directions * np.where(hit, plane_t, 0.0)[..., None]
    uv = points[..., [0, 2]] / tile_world

    if displaced:
        # Relief marching: start on the mean plane (below the surface, because
        # heights are >= 0) and walk back towards the eye until the ray leaves
        # the height field, then bisect the crossing.
        dir_xz = directions[..., [0, 2]]
        max_travel = float(height.max()) / np.maximum(np.abs(directions[..., 1]), 0.06) + 1e-3
        steps = 160
        previous = np.zeros((height_px, width), np.float32)   # last t still below
        current = np.zeros((height_px, width), np.float32)
        crossing = np.zeros((height_px, width), bool)
        travelled = np.zeros((height_px, width), np.float32)
        step = max_travel / steps
        for _ in range(steps):
            travelled = travelled + step
            point_uv = uv - dir_xz * (travelled[..., None] / tile_world)
            surface = sample_wrap(height[..., None], point_uv)[..., 0]
            ray_height = -directions[..., 1] * travelled
            above = ray_height > surface
            new_crossing = above & hit & ~crossing
            previous = np.where(new_crossing, current, previous)
            current = np.where(new_crossing, travelled, current)
            crossing |= new_crossing
            if crossing.all():
                break

        low = previous
        high = current
        for _ in range(10):
            mid = (low + high) * 0.5
            point_uv = uv - dir_xz * (mid[..., None] / tile_world)
            surface = sample_wrap(height[..., None], point_uv)[..., 0]
            ray_height = -directions[..., 1] * mid
            low = np.where(ray_height > surface, low, mid)
            high = np.where(ray_height > surface, mid, high)

        hit_uv = np.where(crossing[..., None], uv - dir_xz * (high[..., None] / tile_world), uv)
        uv = hit_uv
        used_normal = sample_wrap(normal_map, uv)
    else:
        used_normal = sample_wrap(normal_map, uv)

    albedo = sample_wrap(texture, uv)
    view = -directions
    color = shade(albedo, used_normal / np.linalg.norm(used_normal, axis=-1, keepdims=True), view, light)
    color = np.where(hit[..., None], color, np.array([0.06, 0.07, 0.09], np.float32))
    return np.clip(color, 0.0, 1.0)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--texture", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--amplitude", type=float, default=0.35, help="height relief in world units (1 unit ~= 10 cm)")
    parser.add_argument("--tile-world", type=float, default=10.0, help="world size of one texture repeat")
    parser.add_argument("--directx-normals", action="store_true", help="normal map is DirectX (green = down)")
    parser.add_argument("--height-map", type=Path, default=None, help="use this height map (e.g. from DeepBump) instead of deriving one")
    parser.add_argument("--normal-map", type=Path, default=None, help="use this normal map (e.g. from DeepBump) instead of deriving one")
    parser.add_argument("--width", type=int, default=560)
    parser.add_argument("--height", type=int, default=320)
    args = parser.parse_args()

    with Image.open(args.texture) as image:
        albedo = np.asarray(image.convert("RGB"), np.float32) / 255.0

    if args.height_map:
        with Image.open(args.height_map) as image:
            raw = np.asarray(image.convert("L"), np.float32) / 255.0
        low, high = np.percentile(raw, 1.0), np.percentile(raw, 99.0)
        height = np.clip((raw - low) / max(high - low, 1e-6), 0.0, 1.0) * args.amplitude
        print(f"height map {args.height_map.name}: {raw.shape[1]}x{raw.shape[0]}, normalized")
    else:
        height = height_field(albedo, args.amplitude)

    if args.normal_map:
        with Image.open(args.normal_map) as image:
            encoded = np.asarray(image.convert("RGB"), np.float32) / 255.0
        normal_map = encoded * 2.0 - 1.0
        normal_map[..., 1] *= -1.0 if args.directx_normals else 1.0
        normal_map /= np.maximum(np.linalg.norm(normal_map, axis=-1, keepdims=True), 1e-6)
        print(f"normal map {args.normal_map.name}: {encoded.shape[1]}x{encoded.shape[0]}")
    else:
        normal_map = normal_from_height(height, args.tile_world / albedo.shape[1], args.amplitude)

    cameras = [
        ("gameplay (~40 deg)", (0.0, 3.6, 4.2), (0.0, 0.0, 0.0), 45.0),
        ("closer (~31 deg)", (0.0, 1.9, 3.2), (0.0, 0.0, 0.0), 45.0),
    ]

    panels = []
    for label, eye, target, fov in cameras:
        for displaced in (False, True):
            panels.append(render(albedo, height, normal_map, eye, target, fov, (args.width, args.height), args.tile_world, displaced))

    gap = 4
    sheet = np.zeros((args.height * 2 + gap, args.width * 2 + gap, 3), np.float32)
    for index, panel in enumerate(panels):
        row, column = divmod(index, 2)
        sheet[row * (args.height + gap):row * (args.height + gap) + args.height,
              column * (args.width + gap):column * (args.width + gap) + args.width] = panel

    Image.fromarray((sheet * 255.0).astype(np.uint8)).save(args.out)
    print(f"wrote {args.out} (left: normal map, right: displaced geometry)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
