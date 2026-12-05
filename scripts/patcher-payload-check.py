#!/usr/bin/env python3
"""Verify that the RO-Next patcher payload ships everything the client needs.

The patcher publishes an immutable release with a manifest of `(path, sha256)`
entries (see `scripts/publish-content-release.sh` on the patcher host). Nothing
in the client build fails when a data file is simply not in that manifest: the
loader logs a warning and the feature silently disappears. That happened once
(the two damage-number files, the monster-motion table and the status-launch
table were all missing from release 0.2.29 because they were added after the
payload was last synced), so this script turns "did the patcher pick up the
change?" into a check with an exit code.

It compares the *sources of truth in this repo* against the published manifest:

    ro-next/archive/**                      -> archive/**
    ro-next/client/game_archives.ron         -> client/game_archives.ron
    ro-next/lua_files.7z                     -> defaults/lua_files.7z
    defaults/**                              -> defaults/**
    <windows exe>                            -> RO-Next.exe

Usage:
    # after a release, against the live API
    scripts/patcher-payload-check.py --exe target/x86_64-pc-windows-msvc/release/ro-next.exe

    # against a manifest file (offline / CI)
    scripts/patcher-payload-check.py --manifest /tmp/ro_next-manifest.json \
        --exe target/x86_64-pc-windows-msvc/release/ro-next.exe \
        --linux target/release/ro-next --expect-version 0.2.30

The manifest version must equal the `ro-next/Cargo.toml` package version, so a
build that was never published (or a payload published from a stale tree) fails
the check instead of silently serving old code.

Exit codes: 0 = payload is complete, 1 = missing/stale files or wrong version,
2 = the manifest could not be read.
"""

from __future__ import annotations

import argparse
import hashlib
import subprocess
import json
import ssl
import sys
import urllib.request
from pathlib import Path

DEFAULT_API = "https://rathena.uspectr.com/patcher-server/api"

#: Payload files that are *deployment-specific*: the released
#: `client/game_archives.ron` points at `../game/*.grf` (the patcher install
#: layout, GRFs live next to the client directory). Only its presence is
#: required; its hash is expected to differ from the repo copy.
PRESENCE_ONLY = ("client/game_archives.ron",)

#: payload path of the Windows client (the release is built for Windows)
EXE_PAYLOAD_PATH = "RO-Next.exe"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def load_manifest(arguments: argparse.Namespace) -> dict:
    if arguments.manifest:
        try:
            return json.loads(Path(arguments.manifest).read_text(encoding="utf-8"))
        except (OSError, ValueError) as error:
            print(f"error: cannot read manifest {arguments.manifest}: {error}", file=sys.stderr)
            raise SystemExit(2)

    url = f"{arguments.api_base}/manifest?client={arguments.client}"
    # The patcher API uses the host's certificate; the release scripts curl it
    # with `-k` for the same reason.
    context = ssl._create_unverified_context()
    try:
        with urllib.request.urlopen(url, timeout=60, context=context) as response:
            return json.loads(response.read().decode("utf-8"))
    except Exception as error:  # noqa: BLE001 - report the real failure to the operator
        print(f"error: cannot fetch {url}: {error}", file=sys.stderr)
        raise SystemExit(2)


def read_cargo_version(repo_root: Path) -> str | None:
    """Package version of the client crate, the value releases must carry."""
    cargo_toml = repo_root / "ro-next" / "Cargo.toml"
    try:
        lines = cargo_toml.read_text(encoding="utf-8").splitlines()
    except OSError:
        return None

    for line in lines:
        stripped = line.strip()
        if stripped.startswith("version = "):
            return stripped.split('"', 2)[1]

    return None


def expected_files(repo_root: Path) -> dict[str, Path]:
    files: dict[str, Path] = {}

    archive = repo_root / "ro-next" / "archive"
    if not archive.is_dir():
        print(f"error: archive directory not found: {archive}", file=sys.stderr)
        raise SystemExit(2)
    for path in sorted(archive.rglob("*")):
        if path.is_file():
            files["archive/" + path.relative_to(archive).as_posix()] = path

    # Release seed defaults: the patcher copies these into a fresh client
    # (including `client/window_cache.ron`), so the payload must ship them with
    # the exact bytes committed in this tree.
    defaults = repo_root / "defaults"
    if not defaults.is_dir():
        print(f"error: defaults directory not found: {defaults}", file=sys.stderr)
        raise SystemExit(2)
    for path in sorted(defaults.rglob("*")):
        if path.is_file():
            files["defaults/" + path.relative_to(defaults).as_posix()] = path

    # First-run Lua seed (generated from the game archives; the patcher only
    # copies it into a fresh client when `lua_files.7z` is missing).
    lua_seed = repo_root / "ro-next" / "lua_files.7z"
    if not lua_seed.is_file():
        print(f"error: Lua seed archive not found: {lua_seed}", file=sys.stderr)
        raise SystemExit(2)
    files["defaults/lua_files.7z"] = lua_seed

    return files


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--client", default="ro_next")
    parser.add_argument("--api-base", default=DEFAULT_API)
    parser.add_argument("--manifest", help="read a manifest JSON file instead of the live API")
    parser.add_argument("--repo-root", default=str(Path(__file__).resolve().parents[1]))
    parser.add_argument("--exe", help="Windows client binary to compare against RO-Next.exe")
    parser.add_argument("--linux", help="Linux client binary to compare against the payload `ro-next`")
    parser.add_argument("--no-cargo-version", action="store_true", help="skip the ro-next/Cargo.toml version check")
    parser.add_argument("--hd-dir", help="HD world-texture overlay to compare against payload `hd/`")
    parser.add_argument("--require-hd", action="store_true", help="fail unless payload game_archives.ron mounts hd/")
    parser.add_argument("--expect-version", help="fail unless the manifest version equals this")
    parser.add_argument("--quiet-extra", action="store_true", help="do not list payload-only files")
    arguments = parser.parse_args()

    manifest = load_manifest(arguments)
    published = {entry["path"]: entry for entry in manifest.get("files", [])}

    problems: list[str] = []

    version = manifest.get("version")
    if arguments.expect_version and str(version) != str(arguments.expect_version):
        problems.append(f"version: manifest says {version!r}, expected {arguments.expect_version!r}")

    if not arguments.no_cargo_version:
        cargo_version = read_cargo_version(Path(arguments.repo_root))
        if cargo_version is None:
            problems.append("version: could not read the package version from ro-next/Cargo.toml")
        elif str(version) != cargo_version:
            problems.append(
                f"version: manifest says {version!r}, ro-next/Cargo.toml says {cargo_version!r} "
                "(the published patch does not match this build)"
            )

    repo_root = Path(arguments.repo_root)
    local = expected_files(repo_root)
    for payload_path, local_path in sorted(local.items()):
        entry = published.get(payload_path)
        if entry is None:
            problems.append(f"missing from payload: {payload_path} ({local_path.relative_to(repo_root)})")
            continue
        digest = sha256(local_path)
        if entry.get("hash") != f"sha256:{digest}":
            problems.append(
                f"stale in payload: {payload_path} "
                f"(local {digest[:12]}, payload {str(entry.get('hash'))[:19]})"
            )

    for payload_path in PRESENCE_ONLY:
        if payload_path not in published:
            problems.append(f"missing from payload: {payload_path} (deployment-specific file)")

    if arguments.exe:
        exe = Path(arguments.exe)
        if not exe.is_file():
            print(f"error: executable not found: {exe}", file=sys.stderr)
            return 2
        entry = published.get(EXE_PAYLOAD_PATH)
        digest = sha256(exe)
        if entry is None:
            problems.append(f"missing from payload: {EXE_PAYLOAD_PATH}")
        elif entry.get("hash") != f"sha256:{digest}":
            problems.append(
                f"stale in payload: {EXE_PAYLOAD_PATH} "
                f"(local {digest[:12]}, payload {str(entry.get('hash'))[:19]})"
            )

    if arguments.hd_dir:
        hd_dir = Path(arguments.hd_dir)
        if not hd_dir.is_dir():
            print(f"error: HD overlay not found: {hd_dir}", file=sys.stderr)
            return 2

        hd_files = [path for path in hd_dir.rglob("*") if path.is_file()]
        for path in hd_files:
            payload_path = "hd/" + path.relative_to(hd_dir).as_posix()
            entry = published.get(payload_path)
            if entry is None:
                problems.append(f"missing from payload: {payload_path}")
                continue
            if entry.get("hash") != f"sha256:{sha256(path)}":
                problems.append(f"stale in payload: {payload_path}")

        print(f"HD overlay: {len(hd_files)} files compared")

    if arguments.require_hd:
        entry = published.get("client/game_archives.ron")
        if entry is None:
            problems.append("missing from payload: client/game_archives.ron")
        else:
            url = entry.get("url", "")
            if url.startswith("/"):
                url = arguments.api_base.split("/patcher-server", 1)[0] + url
            try:
                data = subprocess.run(["curl", "-sk", url], capture_output=True, text=True, check=True).stdout
            except Exception as error:  # noqa: BLE001
                problems.append(f"could not download client/game_archives.ron: {error}")
            else:
                if '"hd/"' not in data:
                    problems.append("client/game_archives.ron does not mount hd/")

    if arguments.linux:
        linux = Path(arguments.linux)
        if not linux.is_file():
            print(f"error: Linux executable not found: {linux}", file=sys.stderr)
            return 2
        entry = published.get("ro-next")
        if entry is None:
            problems.append("missing from payload: ro-next (Linux client)")
        elif entry.get("hash") != f"sha256:{sha256(linux)}":
            problems.append(f"stale in payload: ro-next (Linux client, local {sha256(linux)[:12]})")

    hd_payload = {path for path in published if path.startswith("hd/")}
    extra = sorted(
        set(published)
        - set(local)
        - set(PRESENCE_ONLY)
        - hd_payload
        - ({EXE_PAYLOAD_PATH, "ro-next"} if arguments.exe or arguments.linux else set())
    )
    if extra and not arguments.quiet_extra:
        print(f"payload-only files (not shipped from this repo, informational): {len(extra)}")
        for path in extra:
            print(f"  {path}")

    print(f"manifest version {version}, release {manifest.get('release_id')}, {len(published)} files")

    if problems:
        print(f"FAIL: {len(problems)} problem(s)")
        for problem in problems:
            print(f"  {problem}")
        return 1

    print("OK: the payload ships every file this repo expects")
    return 0


if __name__ == "__main__":
    sys.exit(main())
