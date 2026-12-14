#!/usr/bin/env python3
"""Generate the client data file with the official caster action of every skill.

The official Windows client keeps a hard-coded skill id -> entity action table
and plays that action when a skill is used (attack skills swing the weapon,
stance/buff skills keep the idle pose, trap skills use the pickup animation,
...). The facts are extracted from the official client tables by
`tools/extract_skill_actions.py` into
`tools/data/windows_client_skill_actions.json`, and this generator turns them into a
data file that the client loads at runtime through the regular
`GameFileLoader`:

    ro-next/archive/data/client/skill_actions.ron

The file is embedded with `include_str!` as the compiled fallback, so the data
file and the client cannot drift apart. A server can override the mapping
without rebuilding the client, exactly like the skill effect mapping.

Actions understood by the client (`world::CasterAction`):

* `Attack`     - play the weapon attack animation,
* `Idle`       - keep the idle pose (stance/buff skills and "prevent default"),
* `Pickup`     - play the pickup animation (trap/gather skills),
* `Skill`      - play the casting gesture (default for unlisted skills),
* `ReadyFight` - play the combat-ready stance (official `SM_ENDURE`),
* `Action(n)`  - play ACT action index `n` (rustnarok generic motion table).

Usage:
    ./tools/gen_skill_actions.py            # regenerate the data file
    ./tools/gen_skill_actions.py --check    # fail if the file is out of date
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

DEFAULT_FACTS = Path("tools/data/windows_client_skill_actions.json")
DEFAULT_EXTRA = Path("tools/data/skill_actions_extra.json")
DEFAULT_RODECOMP = Path("tools/data/skill_actions_rodecomp.json")
DEFAULT_GRF2019 = Path("tools/data/grf2019_skill_facts.json")
DEFAULT_SEQUENCES = Path("tools/data/rodecomp_skill_frame_sequences.json")
DEFAULT_USE = Path("tools/data/skill_actions_use.json")

#: Deliberate deviations from the official motion table, applied **last** (after
#: the 2026 `GetSkillActionInfo` facts) so a regeneration keeps them. Each entry
#: is `(action, reason)`; the reason is emitted as a comment above the row.
CURATED_FINAL_OVERRIDES: dict[int, tuple[str, str]] = {
    150: (
        "Idle",
        "TF_BACKSLIDING is an instant movement skill: the official Skill motion "
        "plays the casting gesture and the generic cast sound, which the 2019 "
        "client does not do while back-sliding (it keeps the idle stance).",
    ),
}

#: Attack skills whose 2026 `GetSkillActionInfo` motion falls through to the
#: default `ST_BEGIN_SKILL` (`motion = 8`, the generic casting gesture, block
#: 96). RO Classic Plus and the official Windows action table
#: (`windows_client_skill_actions.json`) both play the weapon-attack animation
#: for every one of them, so the generic gesture is the visibly wrong pose.
#: The ACK lane is overridden and the official 0x09CB lane is kept where it
#: names a real animation (thrown weapon / attack block); where the use table
#: also falls through to the generic `ST_SKILL` gesture (`motion = 7`) the
#: same attack applies to both lanes.
#:
#: Each entry is `(action, reason)`; the reason is emitted as a comment above
#: the row. Applied after the extracted 2026 table so regeneration keeps them.
CP_ATTACK_DEVIATION = (
    "CP attack deviation: Classic Plus/Windows play the weapon swing; the 2026 "
    "ACK motion is the generic skill gesture."
)
CURATED_ACK_OVERRIDES: dict[int, tuple[str, str]] = {
    # skill: (action, reason)
    52: ("Attack", CP_ATTACK_DEVIATION),   # TF_POISON
    136: ("Attack", CP_ATTACK_DEVIATION),  # AS_SONICBLOW
    148: ("Attack", CP_ATTACK_DEVIATION),  # AC_CHARGEARROW
    153: ("Attack", CP_ATTACK_DEVIATION),  # MC_CARTREVOLUTION
    212: ("Attack", CP_ATTACK_DEVIATION),  # RG_BACKSTAP
    214: ("Attack", CP_ATTACK_DEVIATION),  # RG_RAID
    219: ("Attack", CP_ATTACK_DEVIATION),  # RG_INTIMIDATE
    229: ("Attack", CP_ATTACK_DEVIATION),  # AM_DEMONSTRATION
    250: ("Attack", CP_ATTACK_DEVIATION),  # CR_SHIELDCHARGE
    251: ("Attack", CP_ATTACK_DEVIATION),  # CR_SHIELDBOOMERANG
    253: ("Attack", CP_ATTACK_DEVIATION),  # CR_HOLYCROSS
    316: ("Attack", CP_ATTACK_DEVIATION),  # BA_MUSICALSTRIKE
    324: ("Attack", CP_ATTACK_DEVIATION),  # DC_THROWARROW
    366: ("Attack", CP_ATTACK_DEVIATION),  # HW_MAGICPOWER
    368: ("Attack", CP_ATTACK_DEVIATION),  # PA_SACRIFICE
    379: ("Attack", CP_ATTACK_DEVIATION),  # ASC_BREAKER
    398: ("Attack", CP_ATTACK_DEVIATION),  # LK_HEADCRUSH
    399: ("Attack", CP_ATTACK_DEVIATION),  # LK_JOINTBEAT
    406: ("Attack", CP_ATTACK_DEVIATION),  # ASC_METEORASSAULT
    413: ("Attack", CP_ATTACK_DEVIATION),  # TK_STORMKICK
    415: ("Attack", CP_ATTACK_DEVIATION),  # TK_DOWNKICK
}

#: `ACTOR_STATE` id of the 2019 client tables -> our caster action.
#:
#: `CGameActor::SetState` maps the actor state to an ACT action block; the
#: indices below are the blocks of that mapping (ST_ATTACK2 -> block 11,
#: ST_NINJASKILL2/ST_NINJAREADY -> the skill block 12).
GRF2019_MOTION_ACTION = {
    0: "Idle",        # ST_STAND
    2: "Attack",      # ST_ATTACK
    5: "Pickup",      # ST_PICKUP
    7: "Skill",       # ST_SKILL
    8: "Skill",       # ST_BEGIN_SKILL
    9: "Action(11)",  # ST_ATTACK2
    36: "Skill",      # ST_NINJASKILL2 -> block 96 (skill)
    37: "Skill",      # ST_NINJAREADY -> block 96 (skill)
}
DEFAULT_OUTPUT = Path("ro-next/archive/data/client/skill_actions.ron")

#: Client action categories (must match `CasterAction` in
#: `ro-next/src/world/skill_action.rs`).
ACTIONS = ("Attack", "Idle", "Keep", "Pickup", "Skill", "ReadyFight", "Stand")
ACTION_INDEX_PATTERN = re.compile(r"^Action\(\d+\)$")


def validate_action(skill_id: int, action: str, kind: str) -> None:
    if action not in ACTIONS and not ACTION_INDEX_PATTERN.match(action):
        raise SystemExit(f"skill {skill_id}: unsupported {kind} action {action!r}")


def parse_int(value: object, default: int) -> int:
    """Parse decimal/hex string or int; facts use both (`0x2BC`, `1000`, `1`)."""
    try:
        return int(str(value), 0)
    except (TypeError, ValueError):
        return default


def load_facts(path: Path, extra_path: Path | None = None, rodecomp_path: Path | None = None) -> list[tuple[int, str]]:
    payload = json.loads(path.read_text())
    actions: dict[int, str] = {}
    for skill_id, entry in payload["actions"].items():
        action = entry["action"]
        validate_action(int(skill_id), action, "official")
        actions[int(skill_id)] = action

    if extra_path is not None and extra_path.is_file():
        extra = json.loads(extra_path.read_text())

        # Curated additions for skills the official roBrowser dump does not cover
        # (ported from rustnarok-client's per-skill motion tables where the motion
        # maps onto one of our five actions). They only fill gaps: an existing
        # official row always wins.
        for entry in extra.get("actions", []):
            skill_id = int(entry["skill"])
            action = entry["action"]
            validate_action(skill_id, action, "extra")
            actions.setdefault(skill_id, action)

        # Curated corrections of the roBrowser action dump. The official client
        # picks the caster pose from `CSession::GetSkillActionInfo`, whose
        # `motion` is an ACTORSTATEID, not one of the five roBrowser action
        # names. `CGameActor::SetState` maps the state to a (flat) ACT animation
        # index via `ActionBase`/`WeaponActionBase`; this section records the
        # resulting ACT action index where that mapping disagrees with the
        # roBrowser row. An override always wins and must target a skill that
        # some fact table already lists, so a typo cannot add a stray row.
        for entry in extra.get("overrides", []):
            skill_id = int(entry["skill"])
            action = entry["action"]
            validate_action(skill_id, action, "override")
            if skill_id not in actions:
                raise SystemExit(f"skill {skill_id}: override for a skill no fact table lists")
            actions[skill_id] = action

    # Official decompilation table (highest priority): the 2026 client's
    # `CSession::GetSkillActionInfo` motion for every learnable skill, mapped to
    # the ACT action our entity layer plays. This supersedes the roBrowser dump
    # wherever the two disagree (the dump plays the attack animation for ~125
    # skills; the official client plays the cast gesture for most of them).
    if rodecomp_path is not None and rodecomp_path.is_file():
        rodecomp = json.loads(rodecomp_path.read_text())
        for entry in rodecomp.get("overrides", []):
            skill_id = int(entry["skill"])
            action = entry["action"]
            # `motion = 0` is ST_STAND. The local player is a `CPc`, whose
            # `JobActionBase(ST_STAND)` is the armed idle block 32
            # (`Player.cpp:1687`); every other actor is a `CGameActor`, whose
            # `WeaponActionBase(ST_STAND)` is block 0
            # (`RenderObject.cpp:3353`). `Stand` models the latter and lets the
            # handlers keep the armed block for the local player.
            if action == "Idle" and parse_int(entry.get("motion"), -1) == 0:
                action = "Stand"
            validate_action(skill_id, action, "rodecomp")
            actions[skill_id] = action

    # Classic Plus corrections of the cast-ack motion: attack skills the 2026
    # table leaves at the default begin-skill gesture. Applied after the
    # extracted table so a regeneration keeps them.
    for skill_id, (action, _reason) in CURATED_ACK_OVERRIDES.items():
        validate_action(skill_id, action, "curated ack override")
        if skill_id not in actions:
            raise SystemExit(f"skill {skill_id}: curated ack override for a skill no fact table lists")
        actions[skill_id] = action

    # Deliberate deviations win over every extracted fact table.
    for skill_id, (action, _reason) in CURATED_FINAL_OVERRIDES.items():
        validate_action(skill_id, action, "curated final override")
        actions[skill_id] = action

    return sorted(actions.items())


def render(rows: list[tuple[int, str]], provenance: dict) -> str:
    lines = [
        "// Official skill -> caster action mapping for the client.",
        "//",
        "// Generated by `tools/gen_skill_actions.py`; do not edit by hand.",
        "// Regenerate with: `./tools/gen_skill_actions.py`",
        "// Drift check:      `./tools/gen_skill_actions.py --check`",
        "//",
        "// Facts extracted from the official client's skill action assignment",
        "// (`tools/data/windows_client_skill_actions.json`, roBrowserLegacy RE dump of the",
        "// Windows client tables). Only numeric ids and action names are extracted.",
        "//",
        "// Rows corrected by the curated `overrides` section of",
        "// `tools/data/skill_actions_extra.json`: the official client's",
        "// `CSession::GetSkillActionInfo` motion is an ACTORSTATEID, and",
        "// `CGameActor::SetState` maps it to the ACT action index recorded there.",
        "//",
        "// Format: (skill id, action). Actions: Attack, Idle, Pickup, Skill,",
        "// ReadyFight, Stand (see `CasterAction` in `ro-next/src/world/skill_action.rs`).",
        "// Skills that are not listed use `Skill`, the client's default casting",
        "// gesture.",
        "//",
        "// Rows may also carry `use_action`, the pose of the `ZC_USE_SKILL`",
        "// (0x09CB) path, which the official client drives with",
        "// `CSession::GetSkillActionInfo2` (default `motion = 7`). The main",
        "// `action` stays the `ZC_USESKILL_ACK` (0x0B1A) pose from",
        "// `GetSkillActionInfo` (default `motion = 8`); `use_action` is emitted",
        "// only where the two disagree. `Keep` means `SetState(-1)` (no pose",
        "// change).",
        "//",
        "// Rows may also carry the official frame sequence (`SetFrameSequence`):",
        "// (first, last, loop_to, duration_ms, interval_ticks). `interval_ticks` is",
        "// the preceding `SetSequenceInterval(N)` in 60 Hz update ticks (Fury: 30 =",
        "// 500 ms per frame); 0 keeps the ACT frame delay.",
        "//",
        "// `cast_sequence` is the official cast-start pose hold",
        "// (`CGameMode::ApplyActorSkillState`): (first, last, loop_to,",
        "// after_cast_ms, interval_ticks). It is applied when `ZC_USESKILL_ACK`",
        "// starts a cast and lasts the packet cast time + `after_cast_ms`",
        "// (MO_STEELBODY: `duration + 1000`). The Brandish Spear / Bowling Bash",
        "// motion freeze is modelled as the same frame-0 hold of the attack block.",
        "//",
        "// `Stand` is the official `ST_STAND` (`motion = 0`): block 0 for every",
        "// non-local actor, block 32 for the local player (`CPc`). `Idle` stays",
        "// the client's armed idle pose for the curated \"prevent default\" rows.",
        "//",
        "// Rows marked with a comment are deliberate deviations from the official",
        "// 2026 motion table (`CURATED_FINAL_OVERRIDES` and",
        "// `CURATED_ACK_OVERRIDES` in this generator); they are applied last so",
        "// regeneration keeps them. The ACK overrides are the attack skills where",
        "// Classic Plus and the official Windows action table play the weapon",
        "// attack but the 2026 cast-ack motion falls through to the generic",
        "// `ST_BEGIN_SKILL` gesture.",
        "//",
        "// The file is loaded at runtime through the normal client file loader, so a",
        "// server can override it without rebuilding the client; the compiled Rust",
        "// table is only the fallback for missing files.",
        "(",
        f'    provenance: "{provenance["source"]}",',
        "    default_action: Skill,",
        "    actions: [",
    ]
    for skill_id, action, sequence, cast_sequence, use_action in rows:
        if skill_id in CURATED_FINAL_OVERRIDES:
            lines.append(f"        // {CURATED_FINAL_OVERRIDES[skill_id][1]}")
        elif skill_id in CURATED_ACK_OVERRIDES:
            lines.append(f"        // {CURATED_ACK_OVERRIDES[skill_id][1]}")
        fields = [f"skill: {skill_id}", f"action: {action}"]
        if use_action is not None:
            fields.append(f"use_action: {use_action}")
        if sequence is not None:
            first, last, loop_to, duration_ms, interval_ticks = sequence
            fields.append(
                f"sequence: (first: {first}, last: {last}, loop_to: {loop_to}, "
                f"duration_ms: {duration_ms}, interval_ticks: {interval_ticks})"
            )
        if cast_sequence is not None:
            first, last, loop_to, after_cast_ms, interval_ticks = cast_sequence
            fields.append(
                f"cast_sequence: (first: {first}, last: {last}, loop_to: {loop_to}, "
                f"after_cast_ms: {after_cast_ms}, interval_ticks: {interval_ticks})"
            )
        lines.append(f"        ({', '.join(fields)}),")
    lines.extend(["    ],", ")", ""])
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if the committed data file is out of date")
    parser.add_argument("--facts", default=str(DEFAULT_FACTS))
    parser.add_argument("--extra", default=str(DEFAULT_EXTRA))
    parser.add_argument("--rodecomp", default=str(DEFAULT_RODECOMP))
    parser.add_argument("--grf2019", default=str(DEFAULT_GRF2019), help="begin-motion facts of the 2019 GRF tables")
    parser.add_argument("--sequences", default=str(DEFAULT_SEQUENCES), help="official per-skill frame sequences")
    parser.add_argument("--use", default=str(DEFAULT_USE), help="official ZC_USE_SKILL (0x09CB) actions")
    parser.add_argument("--output", default=str(DEFAULT_OUTPUT))
    args = parser.parse_args()

    payload = json.loads(Path(args.facts).read_text())
    rows = load_facts(Path(args.facts), Path(args.extra), Path(args.rodecomp))

    # The 2019 GRF tables carry the begin motion of the skills they cover. They
    # only fill skills no other fact table lists (the curated/exe rows win).
    grf2019_path = Path(args.grf2019)
    if grf2019_path.is_file():
        known = dict(rows)
        for skill_id, entry in json.loads(grf2019_path.read_text())["skills"].items():
            skill = int(skill_id)
            motion = entry.get("begin_motion")
            if motion is None or skill in known:
                continue
            action = GRF2019_MOTION_ACTION.get(int(motion), "Skill")
            validate_action(skill, action, "grf2019")
            known[skill] = action
        rows = sorted(known.items())

    if not rows:
        raise SystemExit("no skill action facts found")

    # Official per-skill frame sequences (`RenderObject.cpp` `SetFrameSequence`
    # and `CGameMode::ReceiveSkillUse`). `interval` is the preceding
    # `SetSequenceInterval(N)` in 60 Hz update ticks (Fury: 30 ticks = 500 ms
    # per frame); 0 means the sequence keeps the ACT frame delay.
    sequences: dict[int, tuple[int, int, int, int, int]] = {}
    cast_sequences: dict[int, tuple[int, int, int, int, int]] = {}
    sequence_actions: dict[int, str] = {}
    sequences_path = Path(getattr(args, "sequences", ""))
    sequence_payload: dict = {}
    if sequences_path.is_file():
        sequence_payload = json.loads(sequences_path.read_text())
        for entry in sequence_payload["sequences"].values():
            try:
                skill = int(entry["skill"])
                block = int(entry["block"], 0)
                first = int(entry["first"], 0)
                last = int(entry["last"], 0)
                loop_to = int(entry["loop_to"], 0)
            except (KeyError, TypeError, ValueError):
                continue
            duration_ms = parse_int(entry.get("duration"), 0)
            interval_ticks = parse_int(entry.get("interval"), 0)
            # `SetSequenceInterval` takes an unsigned char.
            sequences[skill] = (first, last, loop_to, duration_ms, min(max(interval_ticks, 0), 255))

            # An explicit frame sequence names the official ACT block; it
            # replaces the motion-derived action (0x58 attack, 0x60 skill,
            # 0x20 ready-fight block of LK_AURABLADE).
            if block % 8 == 0:
                sequence_actions[skill] = f"Action({block // 8})"

    # Official cast-start holds (`ApplyActorSkillState`). The duration is the
    # packet's cast time plus `after_cast_ms`; a `freeze` entry has no block of
    # its own (the action row selects the attack block).
    for entry in sequence_payload.get("cast_sequences", {}).values():
        try:
            skill = int(entry["skill"])
            first = int(entry["first"], 0)
            last = int(entry["last"], 0)
            loop_to = int(entry["loop_to"], 0)
        except (KeyError, TypeError, ValueError):
            continue
        after_cast_ms = parse_int(entry.get("after_cast_ms"), 0)
        interval_ticks = parse_int(entry.get("interval"), 0)
        cast_sequences[skill] = (
            first,
            last,
            loop_to,
            after_cast_ms,
            min(max(interval_ticks, 0), 255),
        )

    # `GetSkillActionInfo2` actions for the 0x09CB path. The field is emitted
    # only where it differs from the cast-ack action, so most rows stay short.
    use_actions: dict[int, str] = {}
    use_path = Path(getattr(args, "use", ""))
    if use_path.is_file():
        for entry in json.loads(use_path.read_text())["actions"]:
            skill = int(entry["skill"])
            action = entry["action"]
            # `GetSkillActionInfo2` motion 0 is the same ST_STAND pose as the
            # cast table; keep the local-player distinction.
            if action == "Idle" and parse_int(entry.get("motion"), -1) == 0:
                action = "Stand"
            validate_action(skill, action, "use")
            use_actions[skill] = action

    rendered_rows = []
    for skill, action in rows:
        rendered_action = sequence_actions.get(skill, action)
        # A frame sequence names the official ACT block itself. It overrides
        # both motion tables, so the 0x09CB row must keep the same block and
        # only the cast/use difference of the motion remains relevant.
        if skill in sequences:
            use_action = None
        elif skill in CURATED_FINAL_OVERRIDES:
            # The deviation applies to both the cast-ack and the 0x09CB path,
            # so no separate `use_action` row is emitted.
            use_action = None
        elif skill in CURATED_ACK_OVERRIDES:
            # Keep the official 0x09CB pose where it names a real animation
            # (thrown weapon, attack block). Where the use table also falls
            # through to the generic cast gesture, the CP attack applies to
            # both lanes and no `use_action` row is emitted.
            use_action = use_actions.get(skill)
            if use_action in (None, "Skill") or use_action == rendered_action:
                use_action = None
        else:
            use_action = use_actions.get(skill)
            if use_action == rendered_action:
                use_action = None
        rendered_rows.append((skill, rendered_action, sequences.get(skill), cast_sequences.get(skill), use_action))
    rows = rendered_rows

    content = render(rows, payload["provenance"])
    output = Path(args.output)

    if args.check:
        current = output.read_text() if output.is_file() else ""
        if current != content:
            print(f"error: {output} is out of date; run ./tools/gen_skill_actions.py", file=sys.stderr)
            return 1
        print(f"{output} is up to date ({len(rows)} entries)")
        return 0

    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(content)
    summary = {
        action: sum(1 for _id, value, _sequence, _cast_sequence, _use in rows if value == action) for action in ACTIONS
    }
    print(f"{output}: {len(rows)} entries {summary}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
