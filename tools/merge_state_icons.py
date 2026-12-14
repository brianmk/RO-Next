#!/usr/bin/env python3
"""Merge the status-icon tables that the client currently hides behind GRF overrides.

The client loads `data\\luafiles514\\lua files\\stateicon\\stateiconimginfo.lub`
from the highest-priority archive.  `CondaRO.grf` currently shadows the much
larger official `data.grf` table, so statuses that only exist in the official
2019/2021 table never get a buff-bar icon.  The official client also keeps a
hard-coded `GetEFSTImgFileName` fallback switch for a few statuses that are not
in either Lua table.

This tool combines, in priority order:

1. the existing `CondaRO.grf` source table (translations/custom entries win),
2. the official `data.grf` compiled table (missing entries only),
3. the decompiled `GetEFSTImgFileName` fallback switch (missing entries only).

Only icons whose texture actually exists in the client archive chain are
emitted.  The result is written as a **source** Lua table into the client's
`archive/` override, so the game and the extractor both pick it up before the
stale GRF copy.  Keys are numeric EFST ids where the server enum knows the
symbol, which avoids depending on the older `efstids.lub` in CondaRO.grf.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools"))
import extract_status_facts as facts  # noqa: E402

DEFAULT_OUTPUT = REPO / "ro-next/archive/data/luafiles514/lua files/stateicon/stateiconimginfo.lub"
DEFAULT_SWITCH = Path("/home/phantom/Documents/deepseek-harness/default-workspace/rodecomp/Source/Contents/Actors/Resources/StatusIconImages.cpp")
PRIORITY_BY_TYPE = {0: "gold", 1: "red", 2: "blue", 3: "green", 4: "white"}
PRIORITY_BY_CATEGORY = {"Buff": "blue", "Debuff": "red", "Toggle": "green", "System": "white"}


def parse_data_grf_icons(game_dir: Path) -> dict[str, str]:
    """Read the compiled `StateIconImgList` constants from data.grf.

    The compiled Lua stores the table constants as length-prefixed strings:
    `\\x04 <u32 len> <bytes including NUL>`.  The table emits EFST symbol and
    icon filename pairs in order, which is enough to recover the mapping
    without decompiling the bytecode.
    """
    grf_path = game_dir / "data.grf"
    if not grf_path.is_file():
        return {}
    data = facts.Grf(str(grf_path)).read(facts.grf_key(r"data\luafiles514\lua files\stateicon\stateiconimginfo.lub"))
    strings: list[str] = []
    index = 0
    while index < len(data) - 5:
        if data[index] == 4:
            length = int.from_bytes(data[index + 1 : index + 5], "little")
            if 1 < length < 300 and index + 5 + length <= len(data):
                payload = data[index + 5 : index + 5 + length]
                if payload[-1] == 0 and all(32 <= byte < 127 for byte in payload[:-1]):
                    strings.append(payload[:-1].decode())
                    index += 5 + length
                    continue
        index += 1

    result: dict[str, str] = {}
    for position, value in enumerate(strings[:-1]):
        following = strings[position + 1]
        if value.startswith("EFST_") and following.lower().endswith((".tga", ".bmp")):
            result[value] = following
    return result


def parse_switch_icons(path: Path) -> dict[str, tuple[str, str]]:
    """Parse `CSession::GetEFSTImgFileName`'s hard-coded `switch (type)` table."""
    if not path.is_file():
        return {}
    source = path.read_text(encoding="utf-8", errors="replace")
    start = source.find("CSession::GetEFSTImgFileName")
    if start < 0:
        return {}
    section = source[start:]
    result: dict[str, tuple[str, str]] = {}
    parts = re.split(r"\n\s*case\s+([0-4]):\s*\n", section)
    # re.split with one capture group gives [preamble, type, body, type, body, ...]
    for position in range(1, len(parts), 2):
        priority = PRIORITY_BY_TYPE[int(parts[position])]
        body = parts[position + 1]
        for match in re.finditer(r"case\s+(EFST_[A-Z0-9_]+)\s*:", body):
            # Grouped case labels share the next `return` (e.g. the long
            # EFST_PET..EFST_DA_EARPLUG group), so search the whole segment up
            # to the next `break`/closing brace instead of an arbitrary window.
            segment = body[match.end() :]
            stop = len(segment)
            for marker in ("\n      break;", "\n    }", "\n      }"):
                position = segment.find(marker)
                if position >= 0:
                    stop = min(stop, position)
            returned = re.search(r'return\s+"effect\\\\([^"]+)"', segment[:stop])
            if returned:
                icon = returned.group(1)
                result.setdefault(match.group(1), (icon, priority))
    return result


def icon_exists(chain, icon: str) -> bool:
    return facts.client_file_exists(chain, facts.STATUS_ICON_DIRECTORY + "\\" + icon)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--server-root", default=str(REPO.parent / ".." / "rathena"))
    parser.add_argument("--game-dir", default="/home/phantom/Games/ragnarok/CondaRo-client/game")
    parser.add_argument("--archive-dir", default=str(REPO / "ro-next/archive"))
    parser.add_argument("--switch-file", default=str(DEFAULT_SWITCH))
    parser.add_argument("--facts", default=str(REPO / "tools/data/status_facts.json"))
    parser.add_argument("--output", default=str(DEFAULT_OUTPUT))
    args = parser.parse_args()

    facts_document = __import__("json").loads(Path(args.facts).read_text())
    efst_by_name = {entry["name"]: entry["id"] for entry in facts_document["efst_enum"]}
    category_by_id = {row["id"]: row.get("category", "Buff") for row in facts_document["statuses"]}

    # Read the *original* table from CondaRO.grf, never from our own archive
    # override (which would otherwise become the input on the next run).
    source_chain = facts.archive_chain(Path(args.game_dir), None)
    chain = facts.archive_chain(Path(args.game_dir), Path(args.archive_dir))
    conda_source = facts.client_file(source_chain, r"data\luafiles514\lua files\stateicon\stateiconimginfo.lub")
    if not conda_source[1]:
        raise SystemExit("error: CondaRO stateiconimginfo.lub not found")
    conda_entries = facts.parse_stateiconimginfo_lub(conda_source[1].decode("latin-1"))
    data_grf_entries = parse_data_grf_icons(Path(args.game_dir))
    switch_entries = parse_switch_icons(Path(args.switch_file))

    # symbol -> (icon, priority), existing source wins.
    entries: dict[str, tuple[str, str]] = {}
    skipped: list[tuple[str, str]] = []
    for symbol, info in conda_entries.items():
        if icon_exists(chain, info["icon"]):
            entries[symbol] = (info["icon"], info["priority"])
        else:
            skipped.append((symbol, info["icon"]))

    def add(symbol: str, icon: str, priority: str, source: str) -> None:
        if symbol in entries:
            return
        if not icon_exists(chain, icon):
            skipped.append((symbol, icon))
            return
        entries[symbol] = (icon, priority)

    for symbol, icon in data_grf_entries.items():
        status_id = efst_by_name.get(symbol)
        priority = PRIORITY_BY_CATEGORY.get(category_by_id.get(status_id, "Buff"), "blue")
        add(symbol, icon, priority, "data.grf")

    for symbol, (icon, priority) in switch_entries.items():
        add(symbol, icon, priority, "GetEFSTImgFileName")

    by_priority: dict[str, list[tuple[int, str, str]]] = {name: [] for name in PRIORITY_BY_TYPE.values()}
    unknown_symbols: list[tuple[str, str, str]] = []
    for symbol, (icon, priority) in entries.items():
        status_id = efst_by_name.get(symbol)
        if status_id is None:
            unknown_symbols.append((symbol, icon, priority))
        else:
            by_priority[priority].append((status_id, symbol, icon))

    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    lines = [
        "-- Status icon image table, merged for RO-Next.",
        "--",
        "-- The client loads this file from `archive/`, which has priority over the stale",
        "-- `CondaRO.grf` copy and the official `data.grf` compiled table. Existing",
        "-- CondaRO entries win; entries that only exist in `data.grf` or in the official",
        "-- `GetEFSTImgFileName` fallback switch are added. Numeric keys are EFST ids.",
        "--",
        "-- Generated by `tools/merge_state_icons.py`; do not edit by hand.",
        "",
        "PRIORITY_GOLD = 0",
        "PRIORITY_RED = 1",
        "PRIORITY_BLUE = 2",
        "PRIORITY_GREEN = 3",
        "PRIORITY_WHITE = 4",
        "",
        "StateIconImgList = {",
    ]
    for priority_name in ("gold", "red", "blue", "green", "white"):
        rows = sorted(by_priority[priority_name])
        if not rows:
            continue
        lines.append(f"\t[PRIORITY_{priority_name.upper()}] = {{")
        for status_id, _symbol, icon in rows:
            escaped = icon.replace("\\", "\\\\").replace('"', '\\"')
            lines.append(f'\t\t[{status_id}] = "{escaped}",')
        lines.append("\t},")
    lines.append("}")
    if unknown_symbols:
        lines.append("")
        lines.append("-- Client-only EFSTs kept symbolically (no server enum id):")
        for symbol, icon, _priority in sorted(unknown_symbols):
            escaped = icon.replace("\\", "\\\\").replace('"', '\\"')
            lines.append(f'-- EFST_IDs.{symbol} = "{escaped}"')
    # The 2019 client Lua reads EUC-KR byte strings; write the table in the
    # same encoding as the original CondaRO source instead of UTF-8.
    output.write_bytes(("\n".join(lines) + "\n").encode("euc-kr"))

    print(f"wrote {output}: {len(entries)} entries, {len(skipped)} missing textures skipped")
    for symbol, icon in skipped[:20]:
        print(f"  skipped {symbol}: {icon}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
