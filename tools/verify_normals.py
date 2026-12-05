#!/usr/bin/env python3
"""Check that baked normal maps agree with the reference (DeepBump) normals.

A mirrored gradient in the normal-map generator is invisible in the height field
but flips the relief left-to-right, which reads as "upside down" shading in the
engine. This script re-runs DeepBump for every texture and correlates it against
the baked normal map per channel, so a sign error cannot slip through again.

Usage:
    python3 tools/verify_normals.py --maps hd/data/texture --albedo .hd-work/overlay/data/texture

Exit code 0 when every checked texture correlates positively on both channels.
"""

from __future__ import annotations

import argparse
import importlib.util
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def load_pipeline(path: Path):
    spec = importlib.util.spec_from_file_location("terrain_maps", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules["terrain_maps"] = module
    spec.loader.exec_module(module)
    return module


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--maps", required=True, type=Path, help="directory with the baked _n.png files")
    parser.add_argument("--albedo", required=True, type=Path, help="directory with the source textures")
    parser.add_argument("--python", default=str(Path.home() / "tools/deepbump/venv/bin/python"))
    parser.add_argument("--deepbump", default=str(Path.home() / "tools/deepbump"), type=Path)
    parser.add_argument("--work", default="/tmp/normal-convention", type=Path)
    parser.add_argument("--min-correlation", default=0.3, type=float)
    arguments = parser.parse_args()

    pipeline = load_pipeline(Path(__file__).with_name("terrain_maps.py"))

    sources = {}
    for path in arguments.albedo.rglob("*"):
        if path.is_file() and path.suffix.lower() in {".bmp", ".tga", ".png", ".jpg"}:
            sources[path.stem] = path

    baked = {}
    for path in arguments.maps.rglob("*_n.png"):
        baked[path.stem.removesuffix("_n")] = path

    checked = 0
    failures = []
    print(f"{'texture':18} {'corr R':>8} {'corr G':>8}  verdict")

    for stem, source in sorted(sources.items()):
        normal_path = baked.get(stem)
        if normal_path is None:
            continue

        rgb = np.asarray(Image.open(source).convert("RGB"))
        pipeline.engine_deepbump(rgb, arguments.python, arguments.deepbump, 64, arguments.work, stem)

        reference = np.asarray(Image.open(arguments.work / f"{stem}_normal.png").convert("RGB"), np.float32) / 255.0
        ours = np.asarray(Image.open(normal_path).convert("RGB"), np.float32) / 255.0
        rows = min(reference.shape[0], ours.shape[0])
        columns = min(reference.shape[1], ours.shape[1])

        correlations = []
        for channel in (0, 1):
            a = reference[:rows, :columns, channel].ravel()
            b = ours[:rows, :columns, channel].ravel()
            correlations.append(float(np.corrcoef(a, b)[0, 1]))

        red, green = correlations
        ok = red >= arguments.min_correlation and green >= arguments.min_correlation
        checked += 1

        if not ok:
            failures.append((stem, red, green))

        print(f"{stem:18} {red:+8.3f} {green:+8.3f}  {'ok' if ok else 'MISMATCH'}")

    print(f"\n{checked} textures checked, {len(failures)} mismatching")
    return 0 if not failures and checked else 1


if __name__ == "__main__":
    raise SystemExit(main())
