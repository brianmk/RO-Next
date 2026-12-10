#!/usr/bin/env python3
"""Generate the data-driven status body-visual table.

Inputs:
  * tools/data/rustnarok_status_facts.json (pinned rustnarok status facts; used to
    verify that every visualized status exists in the reference data),
  * the curated classic rows below (colours verified against the previous
    hardcoded status handler and rustnarok-client's status tables).

Output: ro-next/archive/data/client/status_visual_effects.ron

Usage:
    ./tools/gen_status_visuals.py
    ./tools/gen_status_visuals.py --check
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
FACTS = REPO / "tools" / "data" / "rustnarok_status_facts.json"
OUTPUT = REPO / "ro-next" / "archive" / "data" / "client" / "status_visual_effects.ron"

#: The first verified B1 batch: id, tint RGB, priority, source. All are classic
#: 2019 body tints; ground rings/looping effects are a later milestone.
ROWS: list[dict[str, object]] = [
    # Classic body tints.
    {"id": 23, "kind": "loop", "file": "adrenaline.str", "anchor": "Body", "duration_ms": 1000, "tint": (255, 140, 120), "scale": 0.8, "source": "official adrenaline.str looping aura (visible for every character showing the buff; a body tint alone was invisible on other actors)"},
    {"id": 147, "kind": "tint", "tint": (255, 115, 115), "priority": 10, "source": "classic red full-adrenaline tint"},
    {"id": 86, "kind": "tint", "tint": (255, 191, 191), "priority": 20, "source": "official Fury red glow"},
    # Soul Link's official body visual is EF_ASURABODY's blue outline; the
    # status-driven fill keeps the target visibly blue for the whole status
    # instead of depending on the 500-frame skill body.
    {"id": 149, "kind": "tint", "tint": (80, 100, 255), "priority": 25, "source": "EFST_SOULLINK blue character fill; official EF_ASURABODY outline is also launched by status_effect_launches.ron"},
    # Official body tints from the client decompilation (rodecomp): the effect
    # that a status launches calls `SetColor(-1, r, g, b)` on the parent actor.
    {"id": 132, "kind": "tint", "tint": (255, 100, 100), "priority": 30, "additive": True, "scope": "Body", "source": "official EF_REDBODY SetColor(255,100,100) + render.flags |= 1 body blend - EFST_AUTOBERSERK (rodecomp)"},
    {"id": 107, "kind": "tint", "tint": (255, 100, 100), "priority": 30, "additive": True, "scope": "Body", "source": "official EF_REDBODY SetColor(255,100,100) + render.flags |= 1 body blend - EFST_BERSERK (rodecomp)"},
    {"id": 105, "kind": "tint", "tint": (255, 255, 160), "priority": 30, "source": "official EF_LKCONCENTRATION SetColor(255,255,160) (rodecomp)"},
    {"id": 464, "kind": "tint", "tint": (255, 100, 100), "priority": 30, "additive": True, "scope": "Body", "source": "official EF_REDBODY SetColor(255,100,100) + render.flags |= 1 body blend - EFST_BLOOD_SUCKER (rodecomp)"},
    {"id": 448, "kind": "tint", "tint": (182, 89, 255), "priority": 30, "source": "official EF_ENERVATION7 SetColor(182,89,255) - EFST_SATURDAY_NIGHT_FEVER (rodecomp)"},
    {"id": 453, "kind": "tint", "tint": (0, 0, 255), "priority": 30, "source": "official EF_STASIS SetColor(0,0,255) - EFST_BEYOND_OF_WARCRY (rodecomp)"},
    # Aura Blade: `EF_AURABLADE2` sets `render.flags |= 2`, which draws the
    # weapon layer with blend mode 5 (additive). It does not call `SetColor`, so
    # the tint is white (= unchanged) and only the weapon layer is additive.
    {"id": 103, "kind": "tint", "tint": (255, 255, 255), "priority": 30, "additive": True, "scope": "Weapon", "source": "official EF_AURABLADE2 render.flags |= 2: weapon layer blend 5 (rodecomp)"},
    # Cloaking family: the official client calls `SetColor(50, -1, -1, -1)`
    # (alpha 50/255, colour unchanged) for EFS_CLOAKING2 and
    # `SetColor(50, 0, 0, 0)` for Cloaking Clear.
    # Magical Power: the official client sets `render.flags |= 4` in
    # EF_LIGHTBLADE, which draws the weapon layer only every other frame.
    {"id": 113, "kind": "blink", "source": "official EF_LIGHTBLADE render.flags |= 4: weapon layer blinks (rodecomp)"},
    {"id": 360, "kind": "fade", "alpha": 0.20, "source": "official EF_CLOAKING2 SetColor(alpha 50/255) - EFST_CAMOUFLAGE (rodecomp)"},
    {"id": 379, "kind": "fade", "alpha": 0.20, "source": "official EF_CLOAKING2 SetColor(alpha 50/255) - EFST_STEALTHFIELD (rodecomp)"},
    {"id": 394, "kind": "fade", "alpha": 0.20, "tint": (0, 0, 0), "source": "official EF_CLOAKING3 SetColor(alpha 50/255, 0, 0, 0) - EFST_SHADOWFORM (rodecomp); black silhouette + alpha fade"},
    # Classic looping/ground visuals (B1 follow-up). Assets were checked in
    # the CondaRO data.grf: effect/maximizepower.str, effect/twohand.str and
    # effect/ring_blue.tga.
    # Maximum Power is a red body aura. The old `maximizepower.str` loop
    # rendered as one huge flat square over the character, so use the
    # official-style red body tint instead.
    {"id": 26, "kind": "tint", "tint": (255, 80, 70), "priority": 25, "additive": True, "source": "EF_MAXPOWER red character aura (replaces the flat maximizepower.str loop)"},
    {"id": 2, "kind": "loop", "file": "twohand.str", "anchor": "Body", "duration_ms": 1000, "tint": (255, 190, 90), "scale": 0.8, "source": "EF_TWOHANDQUICKEN Two Hand Quicken looping str"},
    {"id": 8, "kind": "ring", "texture": "effect\\ring_blue.tga", "radius": 8.0, "height": 0.5, "duration_ms": 4000, "color": (80, 160, 60), "pulse": 0.2, "source": "Quagmire ground ring"},
]

HEADER = """// Data-driven per-status body visuals for RO-Next.
//
// Generated by `tools/gen_status_visuals.py`; do not edit by hand.
// Regenerate: `./tools/gen_status_visuals.py`
// Check:      `./tools/gen_status_visuals.py --check`
//
// Body tints/fades carry the official SetColor values of the client
// decompilation (rodecomp) where the effect sets one; `additive`/`scope` map
// the official `render.flags` body/weapon blend bits (EF_REDBODY 1,
// EF_AURABLADE2 2). The looping/ground rows are curated. Assets were checked
// against the CondaRO archives.
(
    provenance: "Status sprite visuals: official SetColor values and render.flags blend bits from the client decompilation (github.com/rodecomp/rodecomp) plus the curated classic rows",
    version: 1,
    visuals: [
"""


def render() -> str:
    if not FACTS.exists():
        raise SystemExit(f"missing facts file: {FACTS}")
    facts = json.loads(FACTS.read_text())
    known = {int(row["id"]) for row in facts.get("statuses", [])}
    # EFST_SOULLINK (149) is present in the client status table but not in the
    # pinned rustnarok reference facts; the curated row is still valid.
    known.add(149)
    missing = [int(row["id"]) for row in ROWS if int(row["id"]) not in known]
    if missing:
        raise SystemExit(f"status ids not present in rustnarok facts: {missing}")

    lines = [HEADER]
    for row in ROWS:
        status_id = int(row["id"])
        source = str(row["source"])
        kind = str(row["kind"])
        if kind == "tint":
            red, green, blue = row["tint"]
            if not all(0 <= channel <= 255 for channel in (red, green, blue)):
                raise SystemExit(f"invalid tint for status {status_id}")
            priority = int(row["priority"])
            if priority < 0 or priority > 1000:
                raise SystemExit(f"invalid priority for status {status_id}")
            additive = bool(row.get("additive", False))
            scope = str(row.get("scope", "Body"))
            if scope not in ("Body", "Weapon"):
                raise SystemExit(f"invalid scope for status {status_id}: {scope}")
            if scope == "Weapon" and not additive:
                raise SystemExit(f"weapon scope without additive for status {status_id}")
            lines.append(
                f"        (id: {status_id}, kind: BodyTint(tint: ({red}, {green}, {blue}), "
                f"hold_ms: 0, fade_ms: 0, priority: {priority}, additive: {str(additive).lower()}, "
                f'scope: {scope}), source: "{source}"),\n'
            )
        elif kind == "loop":
            red, green, blue = row["tint"]
            path = str(row["file"]).replace("\\", "\\\\")
            lines.append(
                f"        (id: {status_id}, kind: LoopingEffect(file: \"{path}\", "
                f'anchor: {row["anchor"]}, duration_ms: {row["duration_ms"]}, loop: true, '
                f'tint: ({red}, {green}, {blue}), scale: {row["scale"]}), source: "{source}"),\n'
            )
        elif kind == "blink":
            lines.append(f'        (id: {status_id}, kind: WeaponBlink, source: "{source}"),\n')
        elif kind == "fade":
            alpha = float(row["alpha"])
            if not 0.0 < alpha < 1.0:
                raise SystemExit(f"invalid alpha for status {status_id}")
            tint = row.get("tint")
            if tint is not None:
                red, green, blue = tint
                if not all(0 <= channel <= 255 for channel in (red, green, blue)):
                    raise SystemExit(f"invalid fade tint for status {status_id}")
                tint_field = f"tint: Some(({red}, {green}, {blue}))"
            else:
                tint_field = "tint: None"
            lines.append(
                f'        (id: {status_id}, kind: BodyFade(alpha: {alpha:.2f}, fade_in_ms: 0, fade_out_ms: 0, {tint_field}), source: "{source}"),\n'
            )
        elif kind == "ring":
            red, green, blue = row["color"]
            path = str(row["texture"]).replace("\\", "\\\\")
            lines.append(
                f"        (id: {status_id}, kind: GroundRing(texture: \"{path}\", "
                f'radius: {row["radius"]}, height: {row["height"]}, duration_ms: {row["duration_ms"]}, '
                f'color: ({red}, {green}, {blue}), pulse: {row["pulse"]}), source: "{source}"),\n'
            )
        else:
            raise SystemExit(f"unknown row kind {kind}")
    lines.append("    ],\n)\n")
    return "".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    rendered = render()
    if args.check:
        if not OUTPUT.exists() or OUTPUT.read_text() != rendered:
            print(f"{OUTPUT} is out of date; run ./tools/gen_status_visuals.py", file=sys.stderr)
            raise SystemExit(1)
        print(f"{OUTPUT} is up to date ({len(ROWS)} rows)")
        return

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(rendered)
    print(f"wrote {OUTPUT} ({len(ROWS)} rows)")


if __name__ == "__main__":
    main()
