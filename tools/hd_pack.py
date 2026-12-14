#!/usr/bin/env python3
"""HD world-texture pack for RO-Next -- dump, upscale, QA, install, verify.

The pack is a drop-in overlay folder: every file is the *same* archive path as
the original texture, only with more pixels. RO-Next resolves textures by path
and mounts folder archives, so no engine change is involved.

Pipeline
--------
    # 1. resolve every texture a set of maps references into a staging tree
    tools/hd_pack.py dump --client /path/to/client --maps prt_fild08 prontera \\
        --staging .hd-work

    # 2. upscale them into an overlay (data/texture/...)
    tools/hd_pack.py upscale --staging .hd-work --overlay .hd-work/overlay \\
        --engine realesrgan --scale 4          # GPU
    tools/hd_pack.py upscale --staging .hd-work --overlay .hd-work/overlay \\
        --engine lanczos --scale 2             # CPU fallback

    # 3. per-texture QA: tiling seams, colour drift, sharpness
    tools/hd_pack.py qa --staging .hd-work --overlay .hd-work/overlay \\
        --report .hd-work/qa

    # 4. install into the client (copies hd/, patches client/game_archives.ron)
    tools/hd_pack.py install --overlay .hd-work/overlay --client /path/to/client

    # 5. prove the override end-to-end through RO-Next's own file loader
    tools/hd_pack.py verify --client /path/to/client --overlay .hd-work/overlay

Only Pillow and numpy are required.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from dataclasses import dataclass, asdict
from pathlib import Path, PureWindowsPath

try:
    import numpy as np
    from PIL import Image, ImageFilter
except ImportError:  # pragma: no cover
    sys.exit("Pillow and numpy are required (python3 -m pip install pillow numpy)")

IMAGE_EXTENSIONS = {".bmp", ".tga", ".png", ".jpg", ".jpeg"}

# The client treats BMP pixels as transparent when they match this test
# (`loaders/texture/mod.rs`, taken from RagnarokFileFormats). We must reproduce
# it exactly: the key is re-applied after upscaling, never converted to alpha.
def magenta_key_mask(rgb: np.ndarray) -> np.ndarray:
    red = rgb[..., 0].astype(np.int32)
    green = rgb[..., 1].astype(np.int32)
    blue = rgb[..., 2].astype(np.int32)
    return (red > 0xF0) & (green < 0x10) & (blue > 0x0F)


MAX_TEXTURE_SIZE = 8192


# --------------------------------------------------------------------------- #
# paths and manifests
# --------------------------------------------------------------------------- #


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_json(path: Path, default):
    try:
        return json.loads(path.read_text())
    except (FileNotFoundError, json.JSONDecodeError):
        return default


def write_json(path: Path, data) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")


def staging_manifest(staging: Path) -> dict:
    return read_json(staging / "staging.manifest.json", {"sources": {}})


def overlay_manifest(overlay: Path) -> dict:
    return read_json(overlay / "hd_pack.manifest.json", {"entries": {}})


# --------------------------------------------------------------------------- #
# GRF map enumeration
# --------------------------------------------------------------------------- #


def grf_file_names(grf: Path) -> list[str]:
    """Lists every inner path of a GRF v0x200 archive (only the file table)."""
    with grf.open("rb") as handle:
        header = handle.read(46)
        if not header.startswith(b"Master of Magic"):
            raise SystemExit(f"not a GRF: {grf}")
        table_offset, reserved, file_count, version = struct.unpack("<IIII", header[30:46])
        if version != 0x200:
            raise SystemExit(f"unsupported GRF version {version:#x} in {grf}")
        handle.seek(46 + table_offset)
        compressed_size, _ = struct.unpack("<II", handle.read(8))
        table = zlib.decompress(handle.read(compressed_size))

    names: list[str] = []
    offset = 0
    for _ in range(file_count - reserved - 7):
        end = table.index(b"\0", offset)
        names.append(table[offset:end].decode("cp949", "replace"))
        offset = end + 1 + 17
    return names


def archive_list(client: Path) -> list[str]:
    """Reads the archive list out of client/game_archives.ron."""
    path = client / "client" / "game_archives.ron"
    if not path.is_file():
        return []
    text = path.read_text()
    return re.findall(r'"([^"]+)"', text)


def all_map_names(client: Path) -> list[str]:
    """Every map that has an `.rsw` at the data root of the game archive."""
    for entry in archive_list(client):
        if not entry.lower().endswith(".grf"):
            continue
        grf = (client / entry).resolve()
        if not grf.is_file():
            continue
        maps = set()
        for name in grf_file_names(grf):
            lowered = name.lower()
            if lowered.startswith("data\\") and lowered.endswith(".rsw") and lowered.count("\\") == 1:
                maps.add(PureWindowsPath(name).stem)
        if maps:
            return sorted(maps)
    raise SystemExit("no .grf with maps found -- pass --client (the dir with client/game_archives.ron)")


# --------------------------------------------------------------------------- #
# dump
# --------------------------------------------------------------------------- #


def find_dumper(explicit: str | None) -> list[str]:
    if explicit:
        return [explicit]
    env = os.environ.get("RO_NEXT_WORLD_TEXTURES")
    if env:
        return [env]
    candidates = [
        Path.home() / "Games/ragnarok/CondaRO-linux/ro-next/target/release/world_textures",
        Path.home() / "Games/ragnarok/CondaRO-linux/ro-next/target/debug/world_textures",
    ]
    for candidate in candidates:
        if candidate.is_file():
            return [str(candidate)]
    return ["cargo", "run", "--release", "-p", "ro-next", "--bin", "world_textures", "--"]


def run_dumper(dumper: list[str], client: Path, map_name: str, out_dir: Path) -> tuple[int, int]:
    result = subprocess.run(
        [*dumper, map_name, str(out_dir)],
        cwd=client,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise SystemExit(f"world_textures {map_name} failed:\n{result.stderr or result.stdout}")
    printed = [line for line in result.stdout.splitlines() if line.startswith("wrote ")]
    if printed:
        match = re.search(r"wrote (\d+)/(\d+)", printed[-1])
        if match:
            return int(match.group(1)), int(match.group(2))
    return 0, 0


def command_dump(args) -> int:
    client = Path(args.client).resolve()
    staging = Path(args.staging).resolve()
    sources = staging / "src"
    sources.mkdir(parents=True, exist_ok=True)

    maps = list(args.maps or [])
    if args.maps_all:
        maps.extend(all_map_names(client))
    if not maps:
        raise SystemExit("nothing to do: pass --maps ... or --maps-all")

    dumper = find_dumper(args.dumper)
    manifest = staging_manifest(staging)
    manifest.setdefault("client", str(client))
    manifest.setdefault("dumper", dumper)
    manifest["sources"] = manifest.get("sources", {})

    maps_dir = staging / "maps"
    total_new = 0
    total_seen = 0
    for index, map_name in enumerate(maps, start=1):
        map_dir = maps_dir / map_name
        if map_dir.is_dir() and not args.force:
            shutil.rmtree(map_dir)
        map_dir.mkdir(parents=True, exist_ok=True)
        try:
            written, unique = run_dumper(dumper, client, map_name, map_dir)
        except SystemExit as error:
            print(f"[{index}/{len(maps)}] {map_name}: SKIPPED ({error})", flush=True)
            continue
        total_seen += unique

        new_for_map = 0
        for path in sorted(map_dir.rglob("*")):
            if not path.is_file() or path.suffix.lower() not in IMAGE_EXTENSIONS:
                continue
            relative = path.relative_to(map_dir).as_posix()
            target = sources / relative
            if target.is_file():
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)
            new_for_map += 1

        manifest["sources"].setdefault(map_name, {})
        manifest["sources"][map_name] = {
            "textures": sorted(
                p.relative_to(map_dir).as_posix()
                for p in map_dir.rglob("*")
                if p.is_file() and p.suffix.lower() in IMAGE_EXTENSIONS
            ),
            "new": new_for_map,
        }
        total_new += new_for_map
        print(f"[{index}/{len(maps)}] {map_name}: {written}/{unique} written, {new_for_map} new unique")

    manifest["dumped_at"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    write_json(staging / "staging.manifest.json", manifest)

    unique_files = [p for p in sources.rglob("*") if p.is_file()]
    size = sum(p.stat().st_size for p in unique_files)
    print(f"\nstaging: {len(unique_files)} unique textures, {size / 1048576:.1f} MiB in {sources}")
    return 0


# --------------------------------------------------------------------------- #
# upscaling
# --------------------------------------------------------------------------- #


def shift(array: np.ndarray, dy: int, dx: int) -> np.ndarray:
    return np.roll(np.roll(array, dy, axis=0), dx, axis=1)


def nearest_fill(rgb: np.ndarray, mask: np.ndarray, max_iterations: int = 64) -> np.ndarray:
    """Fills masked pixels from their neighbours (wrapping, so tiling survives).

    Without this the upscaler sees magenta / zero-alpha bleed and invents a
    halo around every cut-out. The filled pixels are masked out again after
    upscaling, so only the *visible* pixels' colours matter.
    """
    if not mask.any():
        return rgb

    known = ~mask
    if known.all():
        return rgb

    filled = rgb.astype(np.float32).copy()
    mean = rgb[known].mean(axis=0) if known.any() else np.zeros(3, np.float32)
    filled[mask] = 0.0
    grow = known.copy()

    for _ in range(max_iterations):
        if grow.all():
            break
        accumulator = np.zeros_like(filled)
        counter = np.zeros(grow.shape, np.float32)
        for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)):
            neighbours = shift(grow, dy, dx)
            accumulator += shift(filled, dy, dx) * neighbours[..., None]
            counter += neighbours
        fresh = (~grow) & (counter > 0)
        if not fresh.any():
            break
        filled[fresh] = accumulator[fresh] / counter[fresh][..., None]
        grow |= fresh

    filled[~grow] = mean
    return np.clip(filled, 0, 255).astype(np.uint8)


def wrap_resize(image: Image.Image, size: tuple[int, int], padding: int, resample) -> Image.Image:
    """Resizes a tiling texture without breaking its wrap-around edges."""
    width, height = image.size
    target_width, target_height = size
    pad_x = min(padding, max(0, width - 1))
    pad_y = min(padding, max(0, height - 1))

    canvas = Image.new(image.mode, (width + 2 * pad_x, height + 2 * pad_y))
    # 3x3 wrapped tiling, then crop the centre: exactly periodic padding.
    for ty in range(3):
        for tx in range(3):
            # The centre copy sits at +padding, so canvas (0, 0) is source
            # (-padding, -padding) and cropping at padding*scale is source (0, 0).
            canvas.paste(image, ((tx - 1) * width + pad_x, (ty - 1) * height + pad_y))

    scale_x = target_width / width
    scale_y = target_height / height
    resized = canvas.resize(
        (round(canvas.width * scale_x), round(canvas.height * scale_y)),
        resample,
    )
    left = round(pad_x * scale_x)
    top = round(pad_y * scale_y)
    return resized.crop((left, top, left + target_width, top + target_height))


def unsharp(image: Image.Image, amount: float, radius: float = 1.0) -> Image.Image:
    if amount <= 0.0:
        return image
    source = np.asarray(image).astype(np.float32)
    blurred = np.asarray(image.filter(ImageFilter.GaussianBlur(radius))).astype(np.float32)
    sharpened = source + amount * (source - blurred)
    return Image.fromarray(np.clip(sharpened, 0, 255).astype(np.uint8))


@dataclass
class UpscaleResult:
    relative: str
    source_size: tuple[int, int]
    target_size: tuple[int, int]
    engine: str
    scale: float
    source_bytes: int
    output_bytes: int
    source_sha: str
    output_sha: str
    has_alpha: bool
    used_key: bool


def target_size_for(size: tuple[int, int], scale: int) -> tuple[int, int]:
    width, height = size
    width = min(width * scale, MAX_TEXTURE_SIZE)
    height = min(height * scale, MAX_TEXTURE_SIZE)
    return max(width, 1), max(height, 1)


def load_source(path: Path) -> tuple[np.ndarray, np.ndarray, bool, bool]:
    """Returns (rgb, alpha-or-None, has_alpha, uses_magenta_key)."""
    with Image.open(path) as image:
        image.load()
        mode = image.mode
        info = dict(image.info)
        rgba = image.convert("RGBA")
    array = np.asarray(rgba)
    rgb = array[..., :3].copy()
    alpha = array[..., 3].copy()
    has_alpha_channel = mode in ("RGBA", "LA", "PA") or "transparency" in info
    has_alpha = has_alpha_channel and bool((alpha < 255).any())
    uses_key = path.suffix.lower() == ".bmp" and bool(magenta_key_mask(rgb).any())
    return rgb, alpha, has_alpha, uses_key


def upscale_lanczos(rgb: np.ndarray, mask: np.ndarray, target: tuple[int, int]) -> tuple[Image.Image, np.ndarray]:
    filled = Image.fromarray(nearest_fill(rgb, mask)) if mask.any() else Image.fromarray(rgb)
    upscaled = wrap_resize(filled, target, padding=8, resample=Image.LANCZOS)
    mask_up = wrap_resize(
        Image.fromarray((mask.astype(np.uint8) * 255)), target, padding=8, resample=Image.NEAREST
    )
    return upscaled, np.asarray(mask_up) > 127


def realesrgan_upscale(
    sources: list[Path], target_root: Path, tool: Path, model: str, work: Path, padding: int
) -> dict[str, Path]:
    """Runs the ncnn CLI once per directory (it is not recursive)."""
    inputs = work / "in"
    outputs = work / "out"
    shutil.rmtree(inputs, ignore_errors=True)
    shutil.rmtree(outputs, ignore_errors=True)

    by_directory: dict[str, list[Path]] = {}
    for source in sources:
        by_directory.setdefault(source.parent.as_posix(), []).append(source)

    converted: dict[str, Path] = {}
    for directory, files in sorted(by_directory.items()):
        relative = Path(directory).relative_to(target_root)
        in_dir = inputs / relative
        out_dir = outputs / relative
        in_dir.mkdir(parents=True, exist_ok=True)
        out_dir.mkdir(parents=True, exist_ok=True)
        for source in files:
            # Pad with wrap so the model sees a seamless border, and hide the
            # magenta key behind neighbour colours so it is not upscaled into a
            # halo. The key is re-applied at the end.
            rgb, _, _, uses_key = load_source(source)
            mask = magenta_key_mask(rgb) if uses_key else np.zeros(rgb.shape[:2], bool)
            filled = nearest_fill(rgb, mask) if mask.any() else rgb
            image = Image.fromarray(filled)
            width, height = image.size
            canvas = Image.new("RGB", (width + 2 * padding, height + 2 * padding))
            for ty in range(3):
                for tx in range(3):
                    canvas.paste(image, ((tx - 1) * width + padding, (ty - 1) * height + padding))
            canvas.save(in_dir / f"{source.name}.png")

        command = [
            str(tool),
            "-i",
            str(in_dir),
            "-o",
            str(out_dir),
            "-s",
            "4",
            "-n",
            model,
            "-f",
            "png",
        ]
        print("  " + " ".join(command), flush=True)
        subprocess.run(command, check=True)
        for source in files:
            produced = out_dir / f"{source.name}.png"
            if produced.is_file():
                converted[source.relative_to(target_root).as_posix()] = produced
    return converted


def command_upscale(args) -> int:
    staging = Path(args.staging).resolve()
    overlay = Path(args.overlay).resolve()
    sources_root = staging / "src"
    if not sources_root.is_dir():
        raise SystemExit(f"no staging tree at {sources_root} -- run `dump` first")

    engine = args.engine
    if engine == "realesrgan":
        tool = Path(args.tool).expanduser()
        if not tool.is_file():
            raise SystemExit(
                f"upscaler not found: {tool}\n"
                "pass --tool /path/to/realesrgan-ncnn-vulkan (needs a working Vulkan device)"
            )

    previous = overlay_manifest(overlay)
    entries = previous.get("entries", {})

    candidates = [p for p in sorted(sources_root.rglob("*")) if p.is_file() and p.suffix.lower() in IMAGE_EXTENSIONS]
    if args.only:
        pattern = re.compile(args.only)
        candidates = [p for p in candidates if pattern.search(p.relative_to(sources_root).as_posix())]
    if args.limit:
        candidates = candidates[: args.limit]
    if not candidates:
        raise SystemExit("no source textures matched")

    # Skip textures whose source did not change since the last run.
    todo: list[Path] = []
    for source in candidates:
        relative = source.relative_to(sources_root).as_posix()
        record = entries.get(relative)
        if record and not args.force and record.get("source_sha") == sha256_file(source) and record.get(
            "engine"
        ) == engine and record.get("scale") == args.scale and (overlay / "data" / relative).is_file():
            continue
        todo.append(source)
    print(f"{len(candidates)} source textures, {len(todo)} to process, engine {engine}, scale x{args.scale}")
    if not todo:
        return 0

    work = Path(args.work or (staging / "work"))
    ai_outputs: dict[str, Path] = {}
    if engine == "realesrgan":
        print("upscaling with realesrgan (this needs a Vulkan device)")
        ai_outputs = realesrgan_upscale(
            todo, sources_root, Path(args.tool).expanduser(), args.model, work / "realesrgan", args.padding
        )

    written = 0
    failed = 0
    started = time.time()
    for index, source in enumerate(todo, start=1):
        relative = source.relative_to(sources_root).as_posix()
        target_path = overlay / "data" / relative
        target_path.parent.mkdir(parents=True, exist_ok=True)

        try:
            with Image.open(source) as image:
                image.load()
                source_size = image.size

            has_alpha = False
            uses_key = False
            if engine == "copy":
                shutil.copy2(source, target_path)
                output_size = source_size
            else:
                target = target_size_for(source_size, args.scale)
                rgb, alpha, has_alpha, uses_key = load_source(source)

                if engine == "lanczos":
                    mask = magenta_key_mask(rgb) if uses_key else np.zeros(rgb.shape[:2], bool)
                    upscaled, mask_up = upscale_lanczos(rgb, mask, target)
                    if uses_key:
                        array = np.asarray(upscaled).copy()
                        array[mask_up] = (255, 0, 255)
                        upscaled = Image.fromarray(array)
                    if has_alpha:
                        # Alpha-aware: resample the alpha channel on its own so
                        # soft TGA/PNG edges survive.
                        alpha_image = Image.fromarray(alpha)
                        alpha_up = wrap_resize(alpha_image, target, padding=8, resample=Image.LANCZOS)
                        upscaled = upscaled.convert("RGBA")
                        upscaled.putalpha(alpha_up)
                    else:
                        upscaled = upscaled.convert("RGB")
                else:  # realesrgan
                    produced = ai_outputs.get(relative)
                    if produced is None:
                        raise RuntimeError("upscaler produced no output")
                    with Image.open(produced) as image:
                        produced_image = image.convert("RGB")
                    width, height = source_size
                    left = args.padding * 4
                    top = args.padding * 4
                    cropped = produced_image.crop((left, top, left + width * 4, top + height * 4))
                    if cropped.size != target:
                        cropped = cropped.resize(target, Image.LANCZOS)
                    upscaled = cropped
                    if uses_key:
                        mask = magenta_key_mask(rgb)
                        mask_up = wrap_resize(
                            Image.fromarray((mask.astype(np.uint8) * 255)), target, padding=8, resample=Image.NEAREST
                        )
                        array = np.asarray(upscaled).copy()
                        array[np.asarray(mask_up) > 127] = (255, 0, 255)
                        upscaled = Image.fromarray(array)
                    if has_alpha:
                        alpha_up = wrap_resize(
                            Image.fromarray(alpha), target, padding=8, resample=Image.LANCZOS
                        )
                        upscaled = upscaled.convert("RGBA")
                        upscaled.putalpha(alpha_up)
                    else:
                        upscaled = upscaled.convert("RGB")

                if args.sharpen > 0.0:
                    upscaled = unsharp(upscaled, args.sharpen)

                output_size = upscaled.size

                suffix = source.suffix.lower()
                if suffix == ".bmp":
                    upscaled.save(target_path, format="BMP")
                elif suffix == ".tga":
                    upscaled.save(target_path, format="TGA")
                elif suffix == ".png":
                    upscaled.save(target_path, format="PNG", optimize=True)
                else:
                    upscaled.convert("RGB").save(target_path, format="JPEG", quality=95, subsampling=0)

            entries[relative] = asdict(
                UpscaleResult(
                    relative=relative,
                    source_size=source_size,
                    target_size=output_size,
                    engine=engine,
                    scale=args.scale,
                    source_bytes=source.stat().st_size,
                    output_bytes=target_path.stat().st_size,
                    source_sha=sha256_file(source),
                    output_sha=sha256_file(target_path),
                    has_alpha=has_alpha if engine != "copy" else False,
                    used_key=uses_key if engine != "copy" else False,
                )
            )
            written += 1
        except Exception as error:  # noqa: BLE001 - one bad texture must not kill the batch
            failed += 1
            print(f"  FAILED {relative}: {error}", file=sys.stderr)

        if index % 25 == 0 or index == len(todo):
            elapsed = time.time() - started
            print(f"  {index}/{len(todo)} done, {failed} failed, {elapsed:.1f}s")

    previous["entries"] = entries
    previous["engine"] = engine
    previous["scale"] = args.scale
    previous["updated_at"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    write_json(overlay / "hd_pack.manifest.json", previous)

    size = sum(p.stat().st_size for p in (overlay / "data").rglob("*") if p.is_file())
    print(f"\nwrote {written} textures ({failed} failed), {size / 1048576:.1f} MiB in {overlay / 'data'}")
    return 1 if failed else 0


# --------------------------------------------------------------------------- #
# QA
# --------------------------------------------------------------------------- #


def laplacian_variance(gray: np.ndarray) -> float:
    kernel = np.array([[0, 1, 0], [1, -4, 1], [0, 1, 0]], dtype=np.float32)
    height, width = gray.shape
    if height < 3 or width < 3:
        return 0.0
    center = gray[1:-1, 1:-1]
    neighbours = (
        gray[:-2, 1:-1] + gray[2:, 1:-1] + gray[1:-1, :-2] + gray[1:-1, 2:]
    )
    response = neighbours - 4.0 * center
    return float(response.var())


def _cut_discontinuity(array: np.ndarray, axis: int, position: int) -> float:
    """Mean absolute difference across a cut through the array."""
    if axis == 1:
        left = array[:, position % array.shape[1]].astype(np.float32)
        right = array[:, (position + 1) % array.shape[1]].astype(np.float32)
    else:
        left = array[position % array.shape[0], :].astype(np.float32)
        right = array[(position + 1) % array.shape[0], :].astype(np.float32)
    return float(np.abs(left - right).mean())


def seam_ratio(array: np.ndarray) -> float:
    """How much worse the wrap-around edge is than a cut anywhere else.

    A tiling texture has no special edge: cutting it at the wrap should look
    like cutting it at any other column/row, so this ratio is ~1 whether or not
    the texture tiles. A texture that *was* tileable and got broken by
    upscaling shows the wrap edge standing out against every other cut.
    """
    height, width = array.shape[:2]
    if height < 8 or width < 8:
        return 1.0

    offsets = [max(1, round(width * fraction)) for fraction in (0.17, 0.31, 0.43, 0.58, 0.69, 0.83)]
    horizontal = [
        _cut_discontinuity(array, 1, position) for position in offsets
    ] + [_cut_discontinuity(array, 0, position) for position in offsets]
    wrap = (_cut_discontinuity(array, 1, -1) + _cut_discontinuity(array, 0, -1)) / 2.0
    middle = float(np.median(horizontal))
    return wrap / max(middle, 1e-6)


def wrap_edge(array: np.ndarray) -> float:
    """Mean absolute discontinuity across the wrap-around edges (both axes)."""
    if array.shape[0] < 2 or array.shape[1] < 2:
        return 0.0
    return float(
        (
            _cut_discontinuity(array, 1, -1)
            + _cut_discontinuity(array, 0, -1)
        )
        / 2.0
    )


def measure(source: Path, produced: Path) -> dict:
    with Image.open(source) as image:
        source_size = image.size
        source_rgb = image.convert("RGB")
        source_array = np.asarray(source_rgb)

    with Image.open(produced) as image:
        produced_image = image.convert("RGB")
        produced_array = np.asarray(produced_image)
        produced_size = image.size

    # Compare at the source resolution: the HD image is smoother by design, so
    # only the *downscaled* HD can be compared fairly against the original.
    reduced = produced_image.resize(source_size, Image.BOX)
    reduced_array = np.asarray(reduced).astype(np.float32)
    reference = source_array.astype(np.float32)
    mse = float(((reference - reduced_array) ** 2).mean())
    psnr = 99.9 if mse <= 1e-9 else 10.0 * math.log10(255.0 * 255.0 / mse)

    source_edge = wrap_edge(source_array)
    reduced_edge = wrap_edge(np.asarray(reduced))
    seam_change = reduced_edge / max(source_edge, 0.5)

    source_luma = np.asarray(source_rgb.convert("L")).astype(np.float32)
    luma_std = float(source_luma.std())
    produced_luma = np.asarray(produced_image.convert("L").resize(source_size, Image.LANCZOS)).astype(np.float32)
    sharpness_gain = laplacian_variance(produced_luma) / max(laplacian_variance(source_luma), 1e-6)

    problems = []
    if seam_change > 1.35 and (reduced_edge - source_edge) > 1.5:
        problems.append("tiling seam")
    if psnr < 30.0:
        problems.append("colour drift")
    if produced_size == source_size:
        problems.append("not upscaled")

    return {
        "source_size": list(source_size),
        "target_size": list(produced_size),
        "psnr": round(psnr, 2),
        "source_wrap": round(source_edge, 2),
        "target_wrap": round(reduced_edge, 2),
        "seam_change": round(seam_change, 3),
        "sharpness_gain": round(sharpness_gain, 3),
        "luma_std": round(luma_std, 2),
        "verdict": "review" if problems else "ok",
        "problems": problems,
    }


def detail_panel(image: Image.Image, fraction: float, out: int, resample) -> Image.Image:
    """Crops the same region of a texture and scales it to a common size.

    The source panel uses NEAREST (the texels the GPU stretches when the
    texture is magnified) and the HD panel uses LANCZOS (the actual detail),
    so the two panels show the same region of the world at the same size.
    """
    width, height = image.size
    crop_width = max(1, int(width * fraction))
    crop_height = max(1, int(height * fraction))
    left = (width - crop_width) // 2
    top = (height - crop_height) // 2
    return image.crop((left, top, left + crop_width, top + crop_height)).resize((out, out), resample)


def contact_sheet(items: list[tuple[Path, Path, str]], path: Path, columns: int = 4) -> None:
    if not items:
        return
    out = 256
    rows = math.ceil(len(items) / columns)
    sheet = Image.new("RGB", (columns * out * 2, rows * out + 24), (18, 18, 20))
    for index, (source, produced, _) in enumerate(items):
        column = index % columns
        row = index // columns
        with Image.open(source) as image:
            original = image.convert("RGB")
        with Image.open(produced) as image:
            upscaled = image.convert("RGB")
        sheet.paste(detail_panel(original, 0.35, out, Image.NEAREST), (column * out * 2, 24 + row * out))
        sheet.paste(detail_panel(upscaled, 0.35, out, Image.LANCZOS), (column * out * 2 + out, 24 + row * out))
    sheet.save(path)


def command_qa(args) -> int:
    staging = Path(args.staging).resolve()
    overlay = Path(args.overlay).resolve()
    report_dir = Path(args.report).resolve()
    report_dir.mkdir(parents=True, exist_ok=True)

    manifest = overlay_manifest(overlay)
    entries = manifest.get("entries", {})
    if not entries:
        raise SystemExit("no overlay manifest -- run `upscale` first")

    rows = []
    for relative, record in sorted(entries.items()):
        source = staging / "src" / relative
        produced = overlay / "data" / relative
        if not source.is_file() or not produced.is_file():
            continue
        metrics = measure(source, produced)
        rows.append({"texture": relative, **metrics})

    ok = [row for row in rows if row["verdict"] == "ok"]
    review = [row for row in rows if row["verdict"] == "review"]
    print(f"{len(rows)} textures: {len(ok)} ok, {len(review)} to review")
    for row in review[:20]:
        print(f"  {row['texture']}: {', '.join(row['problems'])} (psnr {row['psnr']}, wrap {row['source_wrap']} → {row['target_wrap']})")

    summary = {
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "engine": manifest.get("engine"),
        "scale": manifest.get("scale"),
        "textures": len(rows),
        "ok": len(ok),
        "review": len(review),
        "rows": rows,
    }
    write_json(report_dir / "qa.json", summary)

    lines = [
        "# HD texture QA",
        "",
        f"- engine: `{summary['engine']}`, scale: x{summary['scale']}",
        f"- textures: {summary['textures']} ({summary['ok']} ok, {summary['review']} to review)",
        "",
        "| texture | src | target | PSNR | wrap edge (src → hd) | sharpness | verdict |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for row in sorted(rows, key=lambda item: item["psnr"])[:40]:
        lines.append(
            f"| `{row['texture']}` | {row['source_size'][0]}x{row['source_size'][1]} "
            f"| {row['target_size'][0]}x{row['target_size'][1]} | {row['psnr']} "
            f"| {row['source_wrap']} → {row['target_wrap']} | x{row['sharpness_gain']} "
            f"| {row['verdict']} |"
        )
    (report_dir / "qa.md").write_text("\n".join(lines) + "\n")

    # Contact sheet: the worst offenders and a sample of the best, side by side.
    visible = [row for row in rows if row.get("luma_std", 99.0) >= 3.0]
    worst = sorted(visible, key=lambda item: item["psnr"])[:8]
    best = sorted(visible, key=lambda item: -item["psnr"])[:8]
    items = [
        (staging / "src" / row["texture"], overlay / "data" / row["texture"], row["texture"])
        for row in worst + best
    ]
    contact_sheet(items, report_dir / "contact.png", columns=4)
    print(f"wrote {report_dir / 'qa.json'}, {report_dir / 'qa.md'}, {report_dir / 'contact.png'}")
    return 0


# --------------------------------------------------------------------------- #
# install / verify
# --------------------------------------------------------------------------- #


RON_BLOCK = re.compile(r"archives\s*:\s*\[(?P<body>.*?)\]", re.S)


def patch_archive_list(
    client: Path, overlay_entry: str = "hd/", dry_run: bool = False, remove: bool = False
) -> str:
    path = client / "client" / "game_archives.ron"
    if not path.is_file():
        raise SystemExit(f"no archive list at {path}")
    text = path.read_text()
    match = RON_BLOCK.search(text)
    if not match:
        raise SystemExit(f"cannot find the archives list in {path}")

    body = match.group("body")
    entries = re.findall(r'"([^"]+)"', body)
    if remove:
        entries = [entry for entry in entries if entry != overlay_entry]
    elif overlay_entry not in entries:
        entries.append(overlay_entry)

    rendered = "(\n    archives: [\n"
    rendered += "".join(f'        "{entry}",\n' for entry in entries)
    rendered += "    ],\n)\n"

    if dry_run:
        print(rendered)
        return rendered

    backup = path.with_suffix(".ron.bak")
    if not backup.exists():
        shutil.copy2(path, backup)
    path.write_text(rendered)
    print(f"patched {path} (backup: {backup})")
    print(rendered)
    return rendered


def command_install(args) -> int:
    overlay = Path(args.overlay).resolve()
    client = Path(args.client).resolve()
    data = overlay / "data"
    if not data.is_dir():
        raise SystemExit(f"no overlay data at {data}")

    # The pack path doubles as the archive-list entry. Keeping it outside the
    # patch root (e.g. "../game/hd/") means the patcher never scans, rewrites or
    # deletes it -- see docs/pipelines/hd-textures.md.
    args.pack_path = args.pack_path.replace("\\", "/")
    if not args.pack_path.endswith("/"):
        args.pack_path += "/"
    target = (client / args.pack_path).resolve()
    copied = 0
    total_bytes = 0
    if args.dry_run:
        for path in sorted(data.rglob("*")):
            if path.is_file():
                copied += 1
                total_bytes += path.stat().st_size
        print(f"[dry run] would install {copied} textures ({total_bytes / 1048576:.1f} MiB) into {target}")
    else:
        if args.prune and target.is_dir():
            shutil.rmtree(target)
        target.mkdir(parents=True, exist_ok=True)
        for path in sorted(data.rglob("*")):
            if not path.is_file():
                continue
            relative = path.relative_to(data)
            destination = target / "data" / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, destination)
            copied += 1
            total_bytes += path.stat().st_size
        print(f"installed {copied} textures ({total_bytes / 1048576:.1f} MiB) into {target}")
    patch_archive_list(client, overlay_entry=args.pack_path, dry_run=args.dry_run)
    return 0


def command_uninstall(args) -> int:
    client = Path(args.client).resolve()
    target = (client / args.pack_path).resolve()
    if target.is_dir() and not args.dry_run:
        shutil.rmtree(target)
        print(f"removed {target}")
    elif target.is_dir():
        print(f"[dry run] would remove {target}")
    else:
        print(f"nothing to remove at {target}")
    patch_archive_list(client, overlay_entry=args.pack_path, dry_run=args.dry_run, remove=True)
    return 0


def command_verify(args) -> int:
    client = Path(args.client).resolve()
    overlay = Path(args.overlay).resolve()
    manifest = overlay_manifest(overlay)
    entries = manifest.get("entries", {})
    if not entries:
        raise SystemExit("no overlay manifest -- run `upscale` first")

    dumper = find_dumper(args.dumper)
    relative_paths = sorted(entries)
    if args.sample and args.sample < len(relative_paths):
        step = max(1, len(relative_paths) // args.sample)
        relative_paths = relative_paths[::step][: args.sample]

    failures = 0
    print(f"verifying {len(relative_paths)} textures through GameFileLoader (cwd {client})")
    with tempfile.TemporaryDirectory() as temporary:
        for relative in relative_paths:
            archive_path = "data\\" + relative.replace("/", "\\")
            output = Path(temporary) / "probe.bin"
            result = subprocess.run(
                [*dumper, "--raw", archive_path, str(output)],
                cwd=client,
                capture_output=True,
                text=True,
            )
            if result.returncode != 0 or not output.is_file():
                print(f"  FAIL {relative}: {result.stderr.strip() or result.stdout.strip()}")
                failures += 1
                continue
            with Image.open(output) as image:
                size = image.size
            expected = tuple(entries[relative]["target_size"])
            status = "ok" if size == expected else "MISMATCH"
            if size != expected:
                failures += 1
            print(f"  {status:8} {relative}: {size[0]}x{size[1]} (expected {expected[0]}x{expected[1]})")

    if args.negative:
        # A texture from the staging tree that is *not* in the pack must still
        # come back at its original resolution -- this is what proves the
        # overlay did not accidentally swallow the whole archive.
        staging = Path(args.staging).resolve() if args.staging else None
        if staging:
            packed = set(entries)
            candidates = [
                p.relative_to(staging / "src").as_posix()
                for p in (staging / "src").rglob("*")
                if p.is_file() and p.relative_to(staging / "src").as_posix() not in packed
            ]
            if candidates:
                relative = candidates[0]
                archive_path = "data\\" + relative.replace("/", "\\")
                output = Path(tempfile.gettempdir()) / "hd_negative.bin"
                subprocess.run([*dumper, "--raw", archive_path, str(output)], cwd=client, check=False)
                if output.is_file():
                    with Image.open(output) as image:
                        print(f"  control {relative}: {image.size[0]}x{image.size[1]} (original, not in pack)")

    print(f"\n{'FAILED' if failures else 'PASSED'}: {len(relative_paths) - failures}/{len(relative_paths)} overrides resolved")
    return 1 if failures else 0


# --------------------------------------------------------------------------- #
# entry point
# --------------------------------------------------------------------------- #


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    subparsers = parser.add_subparsers(dest="command", required=True)

    dump = subparsers.add_parser("dump", help="resolve the textures of one or more maps")
    dump.add_argument("--client", default=".", help="client dir (contains client/game_archives.ron)")
    dump.add_argument("--maps", nargs="*", default=[], help="map names, e.g. prontera prt_fild08")
    dump.add_argument("--maps-all", action="store_true", help="every map in the game archive")
    dump.add_argument("--staging", required=True, help="staging directory (kept between runs)")
    dump.add_argument("--dumper", default=None, help="path to the world_textures binary")
    dump.add_argument("--force", action="store_true", help="re-dump maps that are already staged")
    dump.set_defaults(func=command_dump)

    upscale = subparsers.add_parser("upscale", help="upscale the staged textures into an overlay")
    upscale.add_argument("--staging", required=True)
    upscale.add_argument("--overlay", required=True)
    upscale.add_argument("--engine", choices=["lanczos", "realesrgan", "copy"], default="lanczos")
    upscale.add_argument("--scale", type=int, choices=[2, 3, 4], default=2)
    upscale.add_argument("--tool", default="~/tools/realesrgan/realesrgan-ncnn-vulkan")
    upscale.add_argument("--model", default="realesrgan-x4plus")
    upscale.add_argument("--padding", type=int, default=32, help="wrap padding in source pixels for the AI engine")
    upscale.add_argument("--sharpen", type=float, default=0.0, help="unsharp mask amount (0 disables)")
    upscale.add_argument("--only", default=None, help="regex filter on the relative path")
    upscale.add_argument("--limit", type=int, default=0)
    upscale.add_argument("--force", action="store_true", help="re-upscale unchanged textures")
    upscale.add_argument("--work", default=None)
    upscale.set_defaults(func=command_upscale)

    qa = subparsers.add_parser("qa", help="measure seams, colour drift and sharpness")
    qa.add_argument("--staging", required=True)
    qa.add_argument("--overlay", required=True)
    qa.add_argument("--report", required=True)
    qa.set_defaults(func=command_qa)

    install = subparsers.add_parser("install", help="copy the overlay into the client and patch the archive list")
    install.add_argument("--overlay", required=True)
    install.add_argument("--client", default=".", help="client dir")
    install.add_argument(
        "--pack-path",
        default="hd/",
        help="pack dir relative to the client root, also the archive entry (default hd/; "
        'use "../game/hd/" to keep the pack outside the patcher root)',
    )
    install.add_argument("--prune", action="store_true", help="delete the previous hd/ before copying")
    install.add_argument("--dry-run", action="store_true")
    install.set_defaults(func=command_install)

    uninstall = subparsers.add_parser("uninstall", help="remove the pack and its archive-list entry")
    uninstall.add_argument("--client", default=".", help="client dir")
    uninstall.add_argument("--pack-path", default="hd/")
    uninstall.add_argument("--dry-run", action="store_true")
    uninstall.set_defaults(func=command_uninstall)

    verify = subparsers.add_parser("verify", help="prove the override through GameFileLoader")
    verify.add_argument("--client", default=".", help="client dir (the running client)")
    verify.add_argument("--overlay", required=True)
    verify.add_argument("--staging", default=None, help="staging dir, for the unpacked control texture")
    verify.add_argument("--dumper", default=None)
    verify.add_argument("--sample", type=int, default=5)
    verify.add_argument("--negative", action="store_true", help="also probe a texture that is NOT in the pack")
    verify.set_defaults(func=command_verify)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
