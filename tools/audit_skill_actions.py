#!/usr/bin/env python3
"""Audit the client's caster actions against the decompiled official motions.

Sources:
  tools/data/skill_actions_rodecomp.json        official motion per skill
                                           (CSession::GetSkillActionInfo/2)
  tools/data/rodecomp_skill_frame_sequences.json explicit ACT block per skill
                                           (CRenderObject::SetFrameSequence)
  ro-next/archive/data/client/skill_actions.ron

Every skill listed in the decompilation facts must exist in the data file, and
its action must match the official motion mapping
(0=Stand, 2=Attack, 5=Pickup, 7/8=Skill) unless an explicit frame sequence
overrides it (0x58=Attack, 0x60=Skill) or the row is a curated deviation
(`CURATED_FINAL_OVERRIDES` / `CURATED_ACK_OVERRIDES` in
`gen_skill_actions.py`), which the audit imports and reports as
`known deviations` instead of failures.

Usage: ./tools/audit_skill_actions.py
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

# The curated deviations live in the generator so the audit and the data file
# can never disagree about which rows are deliberately off the 2026 table.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gen_skill_actions import CURATED_ACK_OVERRIDES, CURATED_FINAL_OVERRIDES  # noqa: E402

FACTS = Path("tools/data/skill_actions_rodecomp.json")
SEQUENCES = Path("tools/data/rodecomp_skill_frame_sequences.json")
DATA = Path("ro-next/archive/data/client/skill_actions.ron")

MOTION_ACTION = {
    0: "Stand",        # ST_STAND: block 0 for non-local actors, 32 for the local CPc
    2: "Attack",       # weapon-aware swing: ST_ATTACK -> ST_ATTACK2 (88) or 80
    5: "Pickup",       # 24
    7: "Skill",        # 96
    8: "Skill",        # 96
    11: "ReadyFight",  # ST_ATTACKWAIT = 32
    12: "Action(5)",   # ST_THROW = 40
    16: "Skill",       # ST_DANCE = 96
    18: "Action(11)",  # ST_READYSHOT = 88
    19: "Action(5)",   # ST_READYJUMP = 40
    28: "Action(5)",   # ST_THROW2 = 40
    37: "Skill",       # ST_NINJAREADY = 96
    41: "Skill",       # ST_GUNREADY = 96
    42: "Action(5)",   # ST_GUNREADY2 = 40
}


def main() -> int:
    rows = json.loads(FACTS.read_text())["overrides"]
    sequences = json.loads(SEQUENCES.read_text())["sequences"] if SEQUENCES.is_file() else {}
    data = dict(re.findall(r"\(skill: (\d+), action: (\w+(?:\(\d+\))?)", DATA.read_text()))

    expected_by_skill: dict[int, str] = {}
    for name, entry in sequences.items():
        try:
            block = int(entry["block"], 0)
        except (KeyError, TypeError, ValueError):
            continue
        if block % 8 == 0:
            expected_by_skill[entry["skill"]] = f"Action({block // 8})"

    missing: list[int] = []
    mismatches: list[tuple[int, str, str]] = []
    unchecked = 0

    for row in rows:
        skill = int(row["skill"])
        ours = data.get(str(skill))
        expected = expected_by_skill.get(skill) or MOTION_ACTION.get(row.get("motion"))

        if ours is None:
            missing.append(skill)
        elif expected is None:
            unchecked += 1
        elif ours != expected:
            mismatches.append((skill, ours, expected))

    # Deliberate deviations from the official 2026 motion table, mirrored from
    # `CURATED_FINAL_OVERRIDES` and `CURATED_ACK_OVERRIDES` in the generator.
    known_deviations = {skill: reason for skill, (_action, reason) in CURATED_FINAL_OVERRIDES.items()}
    known_deviations.update({skill: reason for skill, (_action, reason) in CURATED_ACK_OVERRIDES.items()})
    known = [row for row in mismatches if row[0] in known_deviations]
    mismatches = [row for row in mismatches if row[0] not in known_deviations]

    print(f"skills with official motion facts: {len(rows)}")
    print(f"  missing from skill_actions.ron:  {len(missing)}")
    print(f"  action mismatches:               {len(mismatches)}")
    print(f"  known deviations:                {len(known)}")
    print(f"  no single-action equivalent:     {unchecked}")
    for skill, _ours, _expected in known:
        print(f"    skill {skill}: known deviation - {known_deviations[skill]}")

    for skill, ours, expected in mismatches:
        print(f"    skill {skill}: ours {ours}, official {expected}")
    for skill in missing:
        print(f"    missing skill {skill}")

    return 1 if missing or mismatches else 0


if __name__ == "__main__":
    raise SystemExit(main())
