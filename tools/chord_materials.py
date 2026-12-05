#!/usr/bin/env python3
"""Build a PBR texture pack with CHORD (Ubisoft La Forge) through ComfyUI.

CHORD is an inverse-rendering model: it decomposes a texture image into
basecolor, normal, height, roughness and metalness instead of repainting it, so
unlike an img2img pass it keeps the art. It applies circular padding internally,
so a tile that tiles stays tiling.

Licence: the weights are released under the Ubisoft Machine Learning License
(Research-Only - Copyleft). The generated maps are only appropriate for private
use, not for a public distribution of the client.

What it writes into `--out` (the same layout as the HD overlay, so the pack can
be mounted with `RO_NEXT_PROTOTYPE_TEXTURES`):

    data/texture/<dir>/<name>.bmp     basecolor, 1024x1024
    data/texture/<dir>/<name>_n.png   normal RGB, roughness in alpha (the shader
                                      reads `normal_sample.a` as roughness)
    data/texture/<dir>/<name>_h.png   16-bit height, 0.5 = the plane, zero mean

Requirements: a running ComfyUI with `ComfyUI-Chord` and the weights in
`models/checkpoints`, plus `urllib`-level access to its HTTP API.
"""
from __future__ import annotations

import argparse
import json
import time
import urllib.request
from pathlib import Path

import numpy as np
from PIL import Image

WORKFLOW = {
    "1": {"class_type": "ChordLoadModel", "inputs": {"ckpt_name": "chord_v1.safetensors"}},
    "2": {"class_type": "LoadImage", "inputs": {"image": ""}},
    "3": {"class_type": "ChordMaterialEstimation", "inputs": {"chord_model": ["1", 0], "image": ["2", 0]}},
    "4": {"class_type": "SaveImage", "inputs": {"images": ["3", 0], "filename_prefix": "cm_basecolor"}},
    "5": {"class_type": "SaveImage", "inputs": {"images": ["3", 1], "filename_prefix": "cm_normal"}},
    "6": {"class_type": "SaveImage", "inputs": {"images": ["3", 2], "filename_prefix": "cm_roughness"}},
    "7": {"class_type": "SaveImage", "inputs": {"images": ["3", 3], "filename_prefix": "cm_metalness"}},
    "8": {"class_type": "ChordNormalToHeight", "inputs": {"normal": ["3", 1]}},
    "9": {"class_type": "SaveImage", "inputs": {"images": ["8", 0], "filename_prefix": "cm_height"}},
}


def api(base: str, path: str, payload: dict | None = None):
    data = json.dumps(payload).encode() if payload is not None else None
    request = urllib.request.Request(base + path, data, {"Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(request, timeout=120))


def wrap_resize(image: Image.Image, size: int) -> Image.Image:
    """Resample without breaking periodicity (3x3 tile, then crop the centre)."""
    source = image.width
    canvas = Image.new("RGB", (source * 3, source * 3))
    for i in range(3):
        for j in range(3):
            canvas.paste(image, (i * source, j * source))
    canvas = canvas.resize((size * 3, size * 3), Image.LANCZOS)
    return canvas.crop((size, size, size * 2, size * 2))


def wrap_ratio(image: np.ndarray) -> float:
    luminance = image.astype(np.float32).mean(axis=2)
    if luminance.shape[0] < 8:
        return 1.0

    def cut(axis: int, position: int) -> float:
        if axis == 1:
            a, b = luminance[:, position % luminance.shape[1]], luminance[:, (position + 1) % luminance.shape[1]]
        else:
            a, b = luminance[position % luminance.shape[0], :], luminance[(position + 1) % luminance.shape[0], :]
        return float(np.abs(a - b).mean())

    offsets = [max(1, round(luminance.shape[1] * f)) for f in (0.17, 0.31, 0.43, 0.58, 0.69, 0.83)]
    interior = [cut(1, o) for o in offsets] + [cut(0, o) for o in offsets]
    return (cut(1, -1) + cut(0, -1)) / 2.0 / max(float(np.median(interior)), 1e-6)


def encode_height_zero_mean(height: np.ndarray) -> np.ndarray:
    """The contract the client's displacement reads: 16-bit, 0.5 = the plane."""
    values = height.astype(np.float32)
    values = (values - values.min()) / max(float(values.max() - values.min()), 1e-6)
    centred = values - values.mean()
    scale = max(float(np.abs(centred).max()), 1e-9)
    return np.round(np.clip(centred / (2.0 * scale) + 0.5, 0.0, 1.0) * 65535.0).astype(np.uint16)


def decompose(base: str, comfy_input: Path, comfy_output: Path, tile: Path, tag: str, size: int, timeout: float) -> dict:
    source = Image.open(tile).convert("RGB")
    payload = wrap_resize(source, size)
    payload.save(comfy_input / f"{tag}.png")

    graph = json.loads(json.dumps(WORKFLOW))
    graph["2"]["inputs"]["image"] = f"{tag}.png"
    for node in ("4", "5", "6", "7", "9"):
        graph[node]["inputs"]["filename_prefix"] = f"{node}_{tag}"
    prompt_id = api(base, "/prompt", {"prompt": graph})["prompt_id"]

    deadline = time.time() + timeout
    while time.time() < deadline:
        time.sleep(2)
        entry = api(base, f"/history/{prompt_id}").get(prompt_id)
        if not entry:
            continue
        if entry.get("status", {}).get("status_str") == "error":
            raise RuntimeError(f"CHORD failed: {json.dumps(entry['status'])[:400]}")
        outputs = {}
        for node in ("4", "5", "6", "7", "9"):
            images = entry.get("outputs", {}).get(node, {}).get("images", [])
            if images:
                outputs[node] = comfy_output / images[0].get("subfolder", "") / images[0]["filename"]
        if len(outputs) == 5:
            return outputs
    raise TimeoutError(f"CHORD timed out for {tile}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--staging", required=True, help="staging dir written by `hd_pack.py dump`")
    parser.add_argument("--out", required=True, help="pack dir to write (mount with RO_NEXT_PROTOTYPE_TEXTURES)")
    parser.add_argument("--comfy", default="http://127.0.0.1:8199")
    parser.add_argument("--comfy-dir", default="/home/phantom/tools/comfyui/ComfyUI")
    parser.add_argument("--terrain-table", default=None, help="restrict to the textures listed in this amplitude table")
    parser.add_argument(
        "--from-pack", default=None,
        help="take the albedo from this pack (data/texture/...) instead of the staging dump, e.g. an "
             "`ai_textures.py` pack whose tiles have already been regenerated to tile",
    )
    parser.add_argument("--size", type=int, default=1024)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--force", action="store_true")
    parser.add_argument("--timeout", type=float, default=300.0)
    parser.add_argument(
        "--keep-basecolor", action="store_true",
        help="keep the input tile as the basecolor and take only normal/height/roughness from CHORD. "
             "CHORD preserves its input's seams but adds a small one of its own on strongly structured "
             "tiles (measured 1.7 -> 3.2), while its normal map stays at the input's level (1.2..1.8), "
             "so a tile that was already regenerated to tile is the better albedo",
    )
    args = parser.parse_args()

    staging = Path(args.staging).resolve()
    sources = staging / "src"
    if not sources.is_dir():
        raise SystemExit(f"no staging tree at {sources}: run `tools/hd_pack.py dump` first")

    out = Path(args.out).resolve()
    comfy_input = Path(args.comfy_dir) / "input"
    comfy_output = Path(args.comfy_dir) / "output"
    comfy_input.mkdir(parents=True, exist_ok=True)

    candidates = sorted(p for p in sources.rglob("*") if p.is_file())
    if args.terrain_table:
        import re
        stems = set(re.findall(r'"([^"]+)":\s*\(amplitude:', Path(args.terrain_table).read_text(encoding="utf-8")))
        candidates = [p for p in candidates if p.stem in stems]
    if args.limit:
        candidates = candidates[: args.limit]
    todo = [p for p in candidates if args.force or not (out / "data" / p.relative_to(sources)).is_file()]

    print(f"{len(candidates)} textures, {len(todo)} to decompose", flush=True)
    from_pack = Path(args.from_pack).resolve() if args.from_pack else None
    rows = []
    for index, tile in enumerate(todo, start=1):
        relative = tile.relative_to(sources)
        # Stage 1 output (a tile that tiles) wins over the raw source.
        if from_pack is not None and (from_pack / "data" / relative).is_file():
            tile = from_pack / "data" / relative
        maps = decompose(args.comfy, comfy_input, comfy_output, tile, f"cm{index:03d}", args.size, args.timeout)

        basecolor = (
            np.asarray(Image.open(tile).convert("RGB").resize((args.size, args.size), Image.LANCZOS))
            if args.keep_basecolor
            else np.asarray(Image.open(maps["4"]).convert("RGB"))
        )
        normal = np.asarray(Image.open(maps["5"]).convert("RGB"))
        roughness = np.asarray(Image.open(maps["6"]).convert("L"))
        height = np.asarray(Image.open(maps["9"]).convert("L"))

        target = out / "data" / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        Image.fromarray(basecolor).save(target, format="BMP")

        normal_rgba = np.dstack([normal, roughness])
        Image.fromarray(normal_rgba, "RGBA").save(target.with_name(f"{target.stem}_n.png"), format="PNG", optimize=True)
        Image.fromarray(encode_height_zero_mean(height)).save(target.with_name(f"{target.stem}_h.png"), format="PNG", optimize=True)

        ratio = wrap_ratio(basecolor)
        rows.append((relative.as_posix(), ratio))
        print(f"  [{index}/{len(todo)}] {relative.as_posix()} basecolor wrap {ratio:.2f}", flush=True)

    if rows:
        worst = sorted(rows, key=lambda r: -r[1])[:5]
        print("worst wrap ratios: " + ", ".join(f"{n} {r:.2f}" for n, r in worst), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
