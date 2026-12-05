#!/usr/bin/env python3
"""Regenerate ground textures with SDXL so they can be compared in prototype mode.

This is the generative path, next to the `hd_pack.py` upscale path:

* img2img keeps the layout of the original tile, so the map still reads as the
  same material; `--strength` decides how much new detail is invented.
* Every convolution in the UNet and the VAE is switched to circular padding, so
  the model never sees a border while denoising. The result tiles by
  construction, which is what the upscale path cannot do: several of the
  original RG textures do not tile at all (measured wrap ratios of 2.9 and 9.1
  on Payon Cave's floor).
* The generated tile is colour-matched to its source, otherwise the model drifts
  towards the far more saturated look it was trained on.

Output layout matches the `hd_pack.py` overlay (`<out>/data/texture/...`), so the
same pack can be mounted as a prototype archive:

    python3 tools/ai_textures.py --staging <dump> --out ../game/ai --ground-only
    RO_NEXT_PROTOTYPE_TEXTURES=1 ro-next

Requires torch + diffusers (a GPU); the repository's normal tests do not need
this. `hd_pack.py dump` produces the staging tree.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

import numpy as np
from PIL import Image

try:
    import torch
    from diffusers import StableDiffusionXLImg2ImgPipeline
except ImportError:  # pragma: no cover - documented above
    raise SystemExit("this tool needs torch and diffusers: pip install torch diffusers transformers accelerate")

MODEL = "stabilityai/stable-diffusion-xl-base-1.0"
NEGATIVE = (
    "perspective, depth of field, drop shadow, vignette, frame, border, text, watermark, "
    "blurry, low contrast, gradient, 3d render, photo of an object"
)
# One prompt per material family, keyed on the texture name. RO ground textures
# are named in Korean for the oldest sets and in latin for the newer ones.
PROMPTS = [
    (("던전", "동굴", "dun", "cave", "underground"), "seamless tileable cave floor, weathered wet stone with moss and gravel"),
    (("바위", "rock", "cliff", "절벽"), "seamless tileable rocky ground, cracked boulders and gravel"),
    (("풀", "초원", "grass", "field", "fild"), "seamless tileable grass and dirt ground, sparse stones"),
    (("도시", "street", "cobble", "brick", "prt"), "seamless tileable cobblestone street, worn paving stones"),
    (("모래", "sand", "beach", "해변"), "seamless tileable damp sand with small stones"),
    (("눈", "snow", "ice", "얼음"), "seamless tileable packed snow and ice ground"),
]
DEFAULT_PROMPT = "seamless tileable RPG ground texture, hand-painted, top-down, even ambient light"
STYLE = ", hand-painted late-90s Korean MMO style, top-down, even ambient light, no lighting gradient"


def prompt_for(stem: str) -> str:
    lowered = stem.lower()
    for needles, text in PROMPTS:
        if any(needle in lowered for needle in needles):
            return text + STYLE
    return DEFAULT_PROMPT + STYLE


def patch_circular(module) -> int:
    count = 0
    for child in module.modules():
        if isinstance(child, torch.nn.Conv2d) and child.padding[0] > 0:
            child.padding_mode = "circular"
            count += 1
    return count


def wrap_resize(image: Image.Image, size: int) -> Image.Image:
    """Resize without breaking periodicity (3x3 tile, then crop the centre)."""
    source = image.width
    canvas = Image.new("RGB", (source * 3, source * 3))
    for i in range(3):
        for j in range(3):
            canvas.paste(image, (i * source, j * source))
    canvas = canvas.resize((size * 3, size * 3), Image.LANCZOS)
    return canvas.crop((size, size, size * 2, size * 2))


def match_palette(generated: np.ndarray, source: np.ndarray) -> np.ndarray:
    """Moves the generated tile onto the source's colour distribution.

    Mean and standard deviation per channel: the model's own palette is much
    more saturated and contrasty than the late-90s originals, and without this
    the regenerated floor stops matching the map around it.
    """
    out = np.empty_like(generated, dtype=np.float32)
    for channel in range(3):
        values = generated[..., channel].astype(np.float32)
        target = source[..., channel].astype(np.float32)
        sigma = values.std() + 1e-6
        out[..., channel] = (values - values.mean()) * (target.std() / sigma) + target.mean()
    return np.clip(out, 0, 255).astype(np.uint8)


def wrap_ratio(image: np.ndarray) -> float:
    luminance = image.astype(np.float32).mean(axis=2)
    if luminance.shape[0] < 8 or luminance.shape[1] < 8:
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


def strength_for(source_ratio: float) -> float:
    """How hard to repaint a texture, decided by whether its source tiles.

    img2img keeps the layout of the init image, and that includes its seams: a
    texture that does not tile stays a texture that does not tile until enough
    of it is repainted. Measured on Payon Cave's floor (source wrap 9.1):
    0.35 -> 6.5, 0.55 -> 2.5, 0.75 -> 1.5, 0.90 -> 1.05, so the two properties
    trade off directly and the strength has to follow the source.
    """
    if source_ratio <= 1.3:
        return 0.35
    if source_ratio <= 3.0:
        return 0.65
    return 0.90


def ground_stems(table_path: Path) -> set[str]:
    text = table_path.read_text(encoding="utf-8")
    return set(re.findall(r'"([^"]+)":\s*\(amplitude:', text))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--staging", required=True, help="staging dir written by `hd_pack.py dump`")
    parser.add_argument("--out", required=True, help="prototype pack dir (mounted as an archive root)")
    parser.add_argument(
        "--strength", type=float, default=None,
        help="fixed img2img strength; by default it follows how badly the source tiles (0.35 / 0.6 / 0.85)",
    )
    parser.add_argument("--size", type=int, default=1024)
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--maps", nargs="*", default=[], help="only textures staged for these maps")
    parser.add_argument("--ground-only", action="store_true", help="only textures in the terrain amplitude table")
    parser.add_argument("--terrain-table", default="../game/hd/data/client/terrain_heights.ron")
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--force", action="store_true")
    parser.add_argument("--flatten", action="store_true", help="remove the lowest frequencies (kills lighting gradients)")
    args = parser.parse_args()

    staging = Path(args.staging).resolve()
    sources = staging / "src"
    if not sources.is_dir():
        raise SystemExit(f"no staging tree at {sources}: run `tools/hd_pack.py dump` first")

    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    manifest_path = out / "ai_textures.manifest.json"
    manifest = json.loads(manifest_path.read_text()) if manifest_path.is_file() else {"textures": {}}

    candidates = sorted(p for p in sources.rglob("*") if p.is_file())
    if args.maps:
        keep = set()
        for map_name in args.maps:
            map_dir = staging / "maps" / map_name
            if map_dir.is_dir():
                keep |= {p.relative_to(map_dir).as_posix() for p in map_dir.rglob("*") if p.is_file()}
        candidates = [p for p in candidates if p.relative_to(sources).as_posix() in keep]
    if args.ground_only:
        stems = ground_stems(Path(args.terrain_table))
        candidates = [p for p in candidates if p.stem in stems]
    if args.limit:
        candidates = candidates[: args.limit]

    todo = [p for p in candidates if args.force or not (out / "data" / p.relative_to(sources)).is_file()]
    strength_note = "fixed" if args.strength is not None else "adaptive"
    print(f"{len(candidates)} textures, {len(todo)} to generate, strength {strength_note}", flush=True)
    if not todo:
        return 0

    pipe = StableDiffusionXLImg2ImgPipeline.from_pretrained(
        MODEL, torch_dtype=torch.float16, variant="fp16", use_safetensors=True
    ).to("cuda")
    pipe.set_progress_bar_config(disable=True)
    print(f"circular padding on {patch_circular(pipe.unet) + patch_circular(pipe.vae)} convolutions", flush=True)

    rows = []
    for index, source_path in enumerate(todo, start=1):
        relative = source_path.relative_to(sources)
        source = Image.open(source_path).convert("RGB")
        source_ratio = wrap_ratio(np.asarray(source))
        strength = args.strength if args.strength is not None else strength_for(source_ratio)
        init = wrap_resize(source, args.size)
        generator = torch.Generator(device="cuda").manual_seed(args.seed)
        result = pipe(
            prompt=prompt_for(source_path.stem), negative_prompt=NEGATIVE, image=init,
            strength=strength, num_inference_steps=max(20, int(30 / max(strength, 0.05))),
            guidance_scale=6.0, generator=generator,
        ).images[0]

        generated = np.asarray(result)
        matched = match_palette(generated, np.asarray(source.resize((args.size, args.size), Image.LANCZOS)))

        if args.flatten:
            rows_fy = np.fft.fftfreq(args.size)[:, None]
            fx = np.fft.fftfreq(args.size)[None, :]
            mask = (np.abs(fx) < 3.0 / args.size) & (np.abs(rows_fy) < 3.0 / args.size)
            flat = np.empty_like(matched, dtype=np.float32)
            for channel in range(3):
                values = matched[..., channel].astype(np.float32)
                mean = values.mean()
                spectrum = np.fft.fft2(values - mean)
                spectrum[mask] = 0.0
                flat[..., channel] = np.real(np.fft.ifft2(spectrum)) + mean
            matched = np.clip(flat, 0, 255).astype(np.uint8)

        target = out / "data" / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        Image.fromarray(matched).save(target, format="BMP")

        ratio = wrap_ratio(matched)
        manifest["textures"][relative.as_posix()] = {
            "strength": round(strength, 2), "source_wrap_ratio": round(source_ratio, 2),
            "size": args.size, "seed": args.seed, "wrap_ratio": round(ratio, 3),
        }
        rows.append((relative.as_posix(), ratio))
        if index % 10 == 0 or index == len(todo):
            manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
            print(f"  [{index}/{len(todo)}] last={relative.as_posix()} strength={strength:.2f} wrap={ratio:.2f}", flush=True)

    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    worst = sorted(rows, key=lambda r: -r[1])[:5]
    print(f"done: {len(rows)} textures, worst wrap ratios: " + ", ".join(f"{n} {r:.2f}" for n, r in worst), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
