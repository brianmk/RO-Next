#!/usr/bin/env python3
"""Build height + normal maps for RO ground textures and validate them.

A "tessellation map" is a height map: the vertex shader displaces with it, and
the normal map carries the same relief at every distance. This tool produces
both from the HD albedo, with two engines:

  * ``deepbump`` -- the DeepBump ONNX network (GPL-3.0, external build step):
    albedo -> normals -> integrated height.
  * ``builtin``  -- no model: luminance slopes -> height by Frankot-Chellappa
    (FFT) integration of the slope field.

Both wrap-pad before processing and then remove the residual tilt that breaks
tiling, so tiling textures stay tileable.

The **normal map is derived from the shipped height**, not shipped from the
network: DeepBump's height and its own normals do not agree under any single
convention (measured: |correlation| 0.55 at best), and a normal map that
disagrees with the displaced geometry shades the bumps inside out. Deriving
both from one field makes the relief consistent by construction.

Heights are 16-bit with 0.5 = the ground plane, so the field is zero-mean and
never lifts a whole tile off the collision grid:

    displacement_world = (sample - 0.5) * 2 * amplitude

    python3 tools/terrain_maps.py --albedo <overlay>/data/texture \\
        --only 필드바닥 --out terrain --engine deepbump --amplitude-scale 4

Outputs:
    <out>/data/texture/<rel>/<name>_n.png   normal map (RGB8, OpenGL, Y+)
    <out>/data/texture/<rel>/<name>_h.png   height map (16-bit, 0.5 = plane)
    <out>/data/client/terrain_heights.ron   per-texture amplitude table
    <out>/qa/qa.{json,md}, <out>/qa/contact.png
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass
from pathlib import Path

import numpy as np
from PIL import Image

IMAGE_EXTENSIONS = {".bmp", ".tga", ".png", ".jpg", ".jpeg"}
GROUND_TILE_WORLD = 10.0

# Amplitude per material class, in world units. Chosen with the user from
# rendered A/B sheets: 0.28 for cobbles is the "worn stone" reading; grass is
# effectively flat because the AI height correctly reports no relief.
MATERIAL_AMPLITUDES = [
    (("도시", "street", "cobble", "brick", "pav"), 0.28),
    (("흙", "dirt", "gravel", "sand"), 0.15),
    (("바위", "rock", "cliff", "stone", "언덕"), 0.20),
    (("초원", "grass", "meadow", "잔디", "풀"), 0.03),
    (("나무", "wood", "deck", "plank"), 0.10),
]
DEFAULT_AMPLITUDE = 0.15

# Base roughness per material class; crevices and low areas read rougher.
MATERIAL_ROUGHNESS = [
    (("도시", "street", "cobble", "brick", "pav"), 0.62),
    (("흙", "dirt", "gravel", "sand"), 0.92),
    (("바위", "rock", "cliff", "stone", "언덕"), 0.58),
    (("초원", "grass", "meadow", "잔디", "풀"), 0.95),
    (("나무", "wood", "deck", "plank"), 0.55),
]
DEFAULT_ROUGHNESS = 0.8


# --------------------------------------------------------------------------- #
# small helpers
# --------------------------------------------------------------------------- #


def wrap_roll(array: np.ndarray, dy: int, dx: int) -> np.ndarray:
    return np.roll(np.roll(array, dy, axis=0), dx, axis=1)


def luminance(rgb: np.ndarray) -> np.ndarray:
    return 0.2126 * rgb[..., 0] + 0.7152 * rgb[..., 1] + 0.0722 * rgb[..., 2]


def blur_wrap(array: np.ndarray, passes: int = 2) -> np.ndarray:
    result = array
    for _ in range(passes):
        result = (
            result
            + wrap_roll(result, 1, 0)
            + wrap_roll(result, -1, 0)
            + wrap_roll(result, 0, 1)
            + wrap_roll(result, 0, -1)
        ) / 5.0
    return result


def normalize01(field: np.ndarray, low_percentile: float = 1.0, high_percentile: float = 99.0) -> np.ndarray:
    low = float(np.percentile(field, low_percentile))
    high = float(np.percentile(field, high_percentile))
    return np.clip((field - low) / max(high - low, 1e-9), 0.0, 1.0)


def integrate_height(dzdx: np.ndarray, dzdy: np.ndarray) -> np.ndarray:
    """Frankot-Chellappa integration of a slope field."""
    rows, columns = dzdx.shape
    fy = np.fft.fftfreq(rows)[:, None]
    fx = np.fft.fftfreq(columns)[None, :]
    denominator = (2.0 * np.pi * fx) ** 2 + (2.0 * np.pi * fy) ** 2
    denominator[0, 0] = 1.0
    spectrum = (-1j * 2.0 * np.pi * fx * np.fft.fft2(dzdx) - 1j * 2.0 * np.pi * fy * np.fft.fft2(dzdy)) / denominator
    spectrum[0, 0] = 0.0
    return np.real(np.fft.ifft2(spectrum))


def make_tileable(height: np.ndarray, cutoff: float = 3.0) -> np.ndarray:
    """Drops the lowest frequencies, which are what break tiling.

    A painted light/occlusion gradient integrates into a large-scale tilt; on a
    torus that tilt is a sawtooth, so it shows up as a cliff at every tile edge.
    Removing a few cycles keeps all stone-scale relief and kills the cliff.
    """
    rows, columns = height.shape
    fy = np.fft.fftfreq(rows)[:, None]
    fx = np.fft.fftfreq(columns)[None, :]
    spectrum = np.fft.fft2(height)
    spectrum[(np.abs(fx) < cutoff / columns) & (np.abs(fy) < cutoff / rows)] = 0.0
    return np.real(np.fft.ifft2(spectrum))


def seal_wrap(height: np.ndarray, band: int = 8) -> np.ndarray:
    """Blends a narrow band across the wrap so the field is continuous there.

    Integration leaves a residual step at the tile edge even when the albedo
    tiles perfectly; blending eight pixels either side removes it without
    touching the rest of the texture.
    """
    rows, columns = height.shape
    band = max(1, min(band, min(rows, columns) // 8))
    out = height.astype(np.float32).copy()

    for i in range(band):
        weight = (band - i) / band
        left = out[:, i].copy()
        right = out[:, columns - 1 - i].copy()
        average = 0.5 * (left + right)
        out[:, i] = (1.0 - weight) * left + weight * average
        out[:, columns - 1 - i] = (1.0 - weight) * right + weight * average

    for i in range(band):
        weight = (band - i) / band
        top = out[i, :].copy()
        bottom = out[rows - 1 - i, :].copy()
        average = 0.5 * (top + bottom)
        out[i, :] = (1.0 - weight) * top + weight * average
        out[rows - 1 - i, :] = (1.0 - weight) * bottom + weight * average

    return out


def wrap_edge_ratio(field: np.ndarray) -> float:
    """Wrap-edge discontinuity versus the median discontinuity of other cuts."""
    if field.shape[0] < 8 or field.shape[1] < 8:
        return 1.0

    def cut(array: np.ndarray, axis: int, position: int) -> float:
        if axis == 1:
            a = array[:, position % array.shape[1]]
            b = array[:, (position + 1) % array.shape[1]]
        else:
            a = array[position % array.shape[0], :]
            b = array[(position + 1) % array.shape[0], :]
        return float(np.abs(a.astype(np.float32) - b.astype(np.float32)).mean())

    offsets = [max(1, round(field.shape[1] * f)) for f in (0.17, 0.31, 0.43, 0.58, 0.69, 0.83)]
    interior = [cut(field, 1, o) for o in offsets] + [cut(field, 0, o) for o in offsets]
    wrap = (cut(field, 1, -1) + cut(field, 0, -1)) / 2.0
    return wrap / max(float(np.median(interior)), 1e-6)


def encode_height_zero_mean(height01: np.ndarray) -> np.ndarray:
    centred = height01 - height01.mean()
    scale = max(float(np.abs(centred).max()), 1e-9)
    return np.clip(centred / (2.0 * scale) + 0.5, 0.0, 1.0)


def normals_from_height(height01: np.ndarray, amplitude: float, size: int = 512, tile_world: float = GROUND_TILE_WORLD):
    """OpenGL-convention normal map (Y+) from a 0..1 height field.

    Slopes are converted to world units first, so the normal map's relief has
    the same physical scale as the displacement the engine applies.
    """
    texel_world = tile_world / size
    # wrap_roll(field, 0, -1) is the texel to the right (x + 1), so this is the
    # real +dh/dx. Getting this backwards mirrors every bump left-to-right, which
    # is invisible in the height map but makes the shaded relief look upside down.
    dzdx = (wrap_roll(height01, 0, -1) - wrap_roll(height01, 0, 1)) * 0.5 * (2.0 * amplitude) / texel_world
    dzdy_down = (wrap_roll(height01, 1, 0) - wrap_roll(height01, -1, 0)) * 0.5 * (2.0 * amplitude) / texel_world
    # (x right, y down, z up): n = (-dz/dx, -dz/dy, 1); OpenGL green is +up,
    # i.e. the negative of the y-down component.
    # OpenGL tangent-space convention: green = +dh/dy_up = -dh/dy_down.
    normal = np.stack([-dzdx, -dzdy_down, np.ones_like(dzdx)], axis=-1)
    return normal / np.maximum(np.linalg.norm(normal, axis=-1, keepdims=True), 1e-9)


def encode_normal(normal: np.ndarray, roughness: np.ndarray) -> np.ndarray:
    """RGB = tangent-space normal, A = roughness (PBR-lite, no extra texture)."""
    rgb = np.clip((normal * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    alpha = np.clip(roughness * 255.0, 0, 255).astype(np.uint8)
    return np.dstack([rgb, alpha])


# --------------------------------------------------------------------------- #
# engines: both return a 0..1 height field
# --------------------------------------------------------------------------- #


def engine_builtin(rgb: np.ndarray) -> np.ndarray:
    strength = 6.0
    lum = blur_wrap(luminance(rgb.astype(np.float32) / 255.0), passes=2)
    dzdx = (wrap_roll(lum, 0, 1) - wrap_roll(lum, 0, -1)) * 0.5 * strength
    dzdy = (wrap_roll(lum, 1, 0) - wrap_roll(lum, -1, 0)) * 0.5 * strength
    return normalize01(integrate_height(dzdx, dzdy))


def deepbump_cli(python: str, deepbump_dir: Path, *arguments: str) -> None:
    command = [python, str(deepbump_dir / "cli.py"), *arguments]
    result = subprocess.run(command, cwd=deepbump_dir, capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"{' '.join(command)} failed:\n{result.stderr or result.stdout}")


def engine_deepbump(rgb: np.ndarray, python: str, deepbump_dir: Path, padding: int, work: Path, label: str) -> np.ndarray:
    rows, columns = rgb.shape[:2]
    padded = Image.new("RGB", (columns + 2 * padding, rows + 2 * padding))
    tile = Image.fromarray(rgb)
    for ty in range(3):
        for tx in range(3):
            padded.paste(tile, ((tx - 1) * columns + padding, (ty - 1) * rows + padding))

    work.mkdir(parents=True, exist_ok=True)
    padded_path = work / f"{label}_padded.png"
    normals_path = work / f"{label}_normal.png"
    height_path = work / f"{label}_height.png"
    padded.save(padded_path)

    # The network sees a wrapped border so its receptive field never runs off a
    # tile edge; the padding is cropped away immediately after.
    deepbump_cli(python, deepbump_dir, str(padded_path), str(normals_path), "color_to_normals", "--color_to_normals-overlap", "MEDIUM")
    with Image.open(normals_path) as image:
        cropped = image.convert("RGB").crop((padding, padding, padding + columns, padding + rows))
    cropped.save(normals_path)

    # Height is integrated from the unpadded, tileable normals: DeepBump's own
    # seamless mode is built for that, and integrating the padded image would
    # reintroduce the crop as a step.
    deepbump_cli(python, deepbump_dir, str(normals_path), str(height_path), "normals_to_height", "--normals_to_height-seamless", "TRUE")
    with Image.open(height_path) as image:
        return normalize01(np.asarray(image.convert("L"), np.float32) / 255.0)


# --------------------------------------------------------------------------- #
# per-texture work
# --------------------------------------------------------------------------- #


@dataclass
class TextureResult:
    relative: str
    size: list[int]
    material: str
    amplitude: float
    relief_strength: float
    source_tiles: bool
    albedo_wrap: float
    height_wrap: float
    slope_strength: float
    verdict: str
    problems: list[str]


def classify_roughness(name: str) -> float:
    lowered = name.lower()
    for needles, roughness in MATERIAL_ROUGHNESS:
        for needle in needles:
            if needle.lower() in lowered:
                return roughness
    return DEFAULT_ROUGHNESS


def classify(name: str) -> tuple[str, float]:
    lowered = name.lower()
    for needles, amplitude in MATERIAL_AMPLITUDES:
        for needle in needles:
            if needle.lower() in lowered:
                return needle, amplitude
    return "default", DEFAULT_AMPLITUDE


def process(source: Path, root: Path, out: Path, args, work: Path) -> TextureResult:
    relative = source.relative_to(root)
    with Image.open(source) as image:
        rgb = np.asarray(image.convert("RGB"), np.uint8)
    rows, columns = rgb.shape[:2]

    if args.engine == "deepbump":
        height01 = engine_deepbump(rgb, args.python, args.deepbump_dir, args.padding, work, relative.stem)
    else:
        height01 = engine_builtin(rgb)

    height01 = normalize01(make_tileable(normalize01(height01), cutoff=args.tile_cutoff))
    # A palette texture upscaled to 512 carries pixel-scale noise that is not
    # real relief; left in, it turns the derived normals sideways and speckles
    # the displacement.
    if args.height_smooth > 0:
        height01 = normalize01(blur_wrap(height01, passes=args.height_smooth))
    height01 = normalize01(seal_wrap(height01, band=args.seal_band))

    material, base_amplitude = classify(relative.stem)
    relief = float(height01.std())
    # The AI reports flatness honestly (grass), so scale the class amplitude by
    # how much relief the field actually has.
    amplitude = round(base_amplitude * min(1.0, max(0.05, relief / 0.10)) * args.amplitude_scale, 3)

    normal = normals_from_height(height01, amplitude, size=columns)

    # Crevices (low height) are rougher than stone tops; the class sets the base.
    roughness = np.clip(classify_roughness(relative.stem) + 0.35 * (0.5 - height01), 0.05, 1.0)
    encoded = encode_height_zero_mean(height01)
    height16 = np.round(encoded * 65535.0).astype(np.uint16)

    target_dir = out / "data" / "texture" / relative.parent
    target_dir.mkdir(parents=True, exist_ok=True)
    Image.fromarray(encode_normal(normal, roughness), "RGBA").save(
        target_dir / f"{relative.stem}_n.png", format="PNG", optimize=True
    )
    Image.fromarray(height16).save(target_dir / f"{relative.stem}_h.png", format="PNG", optimize=True)

    height_wrap = wrap_edge_ratio(encoded)
    albedo_wrap = wrap_edge_ratio(luminance(rgb.astype(np.float32) / 255.0))
    source_tiles = albedo_wrap < 1.3
    slope = float(np.hypot(normal[..., 0], normal[..., 1]).mean())

    problems = []
    # Only blame the height map when the albedo it came from actually tiles:
    # old RO art often does not, and then the seam is inherent (and already
    # visible in the game with the plain albedo).
    if source_tiles and height_wrap > max(1.35, albedo_wrap * 1.4):
        problems.append("height wrap worse than source")
    if slope < 0.02:
        problems.append("relief too weak")

    return TextureResult(
        relative=relative.as_posix(),
        size=[columns, rows],
        material=material,
        amplitude=amplitude,
        relief_strength=round(relief, 4),
        source_tiles=source_tiles,
        albedo_wrap=round(albedo_wrap, 3),
        height_wrap=round(height_wrap, 3),
        slope_strength=round(slope, 4),
        verdict="review" if problems else "ok",
        problems=problems,
    )


# --------------------------------------------------------------------------- #
# QA sheet
# --------------------------------------------------------------------------- #


def decode_normal(image: Image.Image) -> np.ndarray:
    normal = np.asarray(image.convert("RGB"), np.float32) / 255.0 * 2.0 - 1.0
    return normal / np.maximum(np.linalg.norm(normal, axis=-1, keepdims=True), 1e-9)


def contact_sheet(results: list[TextureResult], out: Path, path: Path, limit: int = 12) -> None:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import relief_preview as rp

    cell = (230, 132)
    rows = min(len(results), limit)
    sheet = np.zeros((rows * cell[1] + 8, 4 * cell[0] + 8, 3), np.float32)
    for index, result in enumerate(results[:limit]):
        relative = Path(result.relative)
        with Image.open(out / "qa" / "albedo" / relative) as image:
            albedo = np.asarray(image.convert("RGB"), np.float32) / 255.0
        with Image.open(out / "data" / "texture" / relative.parent / f"{relative.stem}_n.png") as image:
            normal = decode_normal(image)
        with Image.open(out / "data" / "texture" / relative.parent / f"{relative.stem}_h.png") as image:
            encoded = np.asarray(image, np.float32) / 65535.0
        height_world = (encoded - 0.5) * 2.0 * result.amplitude

        # Shade with the decoded normal map in every panel: if the shipped
        # normal disagreed with the displaced geometry we would see it here.
        panels = [
            albedo,
            normal * 0.5 + 0.5,
            np.repeat((encoded * 0.6 + 0.2)[..., None], 3, axis=-1),
            rp.render(albedo, height_world, normal, (0.0, 1.9, 3.2), (0.0, 0.0, 0.0), 45.0, cell, GROUND_TILE_WORLD, True),
        ]
        for column, panel in enumerate(panels):
            resized = np.asarray(
                Image.fromarray((np.clip(panel, 0, 1) * 255).astype(np.uint8)).resize(cell, Image.LANCZOS),
                np.float32,
            ) / 255.0
            top = index * cell[1]
            left = column * cell[0]
            sheet[top:top + cell[1], left:left + cell[0]] = resized
    Image.fromarray((np.clip(sheet, 0, 1) * 255).astype(np.uint8)).save(path)


# --------------------------------------------------------------------------- #
# main
# --------------------------------------------------------------------------- #


def write_amplitude_table(results: list[TextureResult], path: Path) -> None:
    entries = sorted({Path(r.relative).stem: r.amplitude for r in results}.items())
    lines = [
        "// Generated by tools/terrain_maps.py -- per-texture ground displacement.",
        "// `amplitude` is the maximum displacement in world units (a GND surface",
        "// is 10 units square, so 0.28 is about 2.8 cm). The height map is 16-bit",
        "// with 0.5 = the plane: displacement = (sample - 0.5) * 2 * amplitude.",
        "(",
        "    textures: {",
    ]
    for name, amplitude in entries:
        lines.append(f'        "{name}": (amplitude: {amplitude}),')
    lines += ["    },", ")", ""]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--albedo", type=Path, required=True, help="directory of albedo textures (recursively)")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--engine", choices=["deepbump", "builtin"], default="deepbump")
    parser.add_argument("--python", default=str(Path.home() / "tools/deepbump/venv/bin/python"))
    parser.add_argument("--deepbump-dir", type=Path, default=Path.home() / "tools/deepbump")
    parser.add_argument("--padding", type=int, default=64, help="wrap padding in pixels for the AI engine")
    parser.add_argument("--only", default=None, help="regex filter on the relative path")
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--tile-cutoff", type=float, default=3.0, help="low-frequency cycles removed to keep tiling")
    parser.add_argument("--seal-band", type=int, default=8, help="pixels blended across the wrap edge")
    parser.add_argument("--height-smooth", type=int, default=2, help="wrap blur passes on the height before normals")
    parser.add_argument(
        "--amplitude-scale",
        type=float,
        default=1.0,
        help="multiplier on the per-material amplitude, applied before the normals are derived. "
        "The shipped Prontera/Geffen set was generated with 4 (cobbles 0.28 -> 1.12)",
    )
    args = parser.parse_args()

    root = args.albedo.resolve()
    out = args.out.resolve()
    if not root.is_dir():
        raise SystemExit(f"no albedo directory at {root}")
    if args.engine == "deepbump" and not (args.deepbump_dir / "deepbump256.onnx").is_file():
        raise SystemExit(
            f"DeepBump not found in {args.deepbump_dir}; download cli.py + deepbump256.onnx from "
            "github.com/HugoTini/DeepBump (GPL-3.0) or use --engine builtin"
        )

    sources = [p for p in sorted(root.rglob("*")) if p.is_file() and p.suffix.lower() in IMAGE_EXTENSIONS]
    if args.only:
        pattern = re.compile(args.only)
        sources = [p for p in sources if pattern.search(p.relative_to(root).as_posix())]
    if args.limit:
        sources = sources[: args.limit]
    if not sources:
        raise SystemExit("no albedo textures matched")
    print(f"{len(sources)} textures, engine {args.engine}")

    qa_dir = out / "qa"
    work = Path(tempfile.mkdtemp(prefix="terrain_maps_"))
    started = time.time()
    results: list[TextureResult] = []

    def job(source: Path) -> TextureResult:
        relative = source.relative_to(root)
        albedo_copy = qa_dir / "albedo" / relative
        albedo_copy.parent.mkdir(parents=True, exist_ok=True)
        if not albedo_copy.exists():
            with Image.open(source) as image:
                image.convert("RGB").save(albedo_copy)
        return process(source, root, out, args, work)

    try:
        if args.jobs > 1:
            with ThreadPoolExecutor(max_workers=args.jobs) as pool:
                for index, result in enumerate(pool.map(job, sources), start=1):
                    results.append(result)
                    print(f"  [{index}/{len(sources)}] {result.relative}: {result.verdict}")
        else:
            for index, source in enumerate(sources, start=1):
                result = job(source)
                results.append(result)
                print(f"  [{index}/{len(sources)}] {result.relative}: {result.verdict} (amplitude {result.amplitude})")
    finally:
        shutil.rmtree(work, ignore_errors=True)

    ok = [r for r in results if r.verdict == "ok"]
    review = [r for r in results if r.verdict != "ok"]
    elapsed = round(time.time() - started, 1)

    write_amplitude_table(results, out / "data" / "client" / "terrain_heights.ron")
    qa_dir.mkdir(parents=True, exist_ok=True)
    report = {
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "engine": args.engine,
        "elapsed_seconds": elapsed,
        "textures": len(results),
        "ok": len(ok),
        "review": len(review),
        "rows": [asdict(result) for result in results],
    }
    (qa_dir / "qa.json").write_text(json.dumps(report, indent=2) + "\n")

    lines = [
        "# Terrain maps QA",
        "",
        f"- engine: `{args.engine}`, {len(results)} textures in {elapsed}s ({len(ok)} ok, {len(review)} to review)",
        "- height: 16-bit, 0.5 = plane, displacement = (sample - 0.5) * 2 * amplitude",
        "- normal: RGB8, OpenGL (Y+), derived from the height so shading matches geometry",
        "",
        "| texture | size | class | amplitude | relief | source tiles | albedo wrap | height wrap | slope | verdict |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for row in sorted(results, key=lambda r: -r.height_wrap):
        lines.append(
            f"| `{row.relative}` | {row.size[0]}x{row.size[1]} | {row.material} | {row.amplitude} | {row.relief_strength} "
            f"| {'yes' if row.source_tiles else 'NO'} | {row.albedo_wrap} | {row.height_wrap} | {row.slope_strength} | {row.verdict} |"
        )
    (qa_dir / "qa.md").write_text("\n".join(lines) + "\n")

    contact_sheet(results, out, qa_dir / "contact.png")

    print(f"\n{len(results)} textures: {len(ok)} ok, {len(review)} to review ({elapsed}s)")
    print(f"wrote {out / 'data' / 'client' / 'terrain_heights.ron'}")
    print(f"wrote {qa_dir / 'qa.md'} and {qa_dir / 'contact.png'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
