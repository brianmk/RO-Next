#!/usr/bin/env python3
"""Build the current RO-Next tree and publish it as an immutable patcher release.

The patcher serves releases from ``/home/phantom/ragnarok-web`` on the rAthena
host. This script is the single entry point for shipping a new build, so the
payload (Windows exe + Linux binary + archive data), the version recorded in
``patcher-server.json`` and the live manifest cannot drift apart:

1. refuses to run on a dirty git tree (a release must be a commit),
2. builds the Linux and Windows clients from that tree,
3. stages ``RO-Next.exe``, ``ro-next``, ``ro-next.version``, ``archive/``, the
   ``defaults/`` seed files and the first-run ``lua_files.7z`` seed into the
   patcher work directory (``rsync --delete``, so removed data files disappear
   from the payload too),
4. records the version in ``patcher-server.json`` (``version`` and
   ``clientVersion``) and publishes an immutable content release,
5. verifies the live manifest: version, ``RO-Next.exe`` hash and every
   ``archive/`` hash must match the local build before the script exits 0.

Usage:
    scripts/publish-ro-next.py --reason "inventory V3 + guild emblem"
    scripts/publish-ro-next.py --dry-run
    scripts/publish-ro-next.py --skip-build --reason "payload only"

Exit codes: 0 = published and verified, 1 = check/build/publish/verify failed.
"""

from __future__ import annotations

import argparse
import fcntl
import hashlib
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
PACKAGE_DIR = REPO_ROOT / "ro-next"
ARCHIVE_DIR = PACKAGE_DIR / "archive"
DEFAULTS_DIR = REPO_ROOT / "defaults"
LUA_ARCHIVE_PATH = PACKAGE_DIR / "lua_files.7z"
RELEASE_LOCK_PATH = REPO_ROOT / ".git" / "ro-next-release.lock"
API_BASE = "https://rathena.uspectr.com/patcher-server/api"
WINDOWS_TARGET = "x86_64-pc-windows-msvc"
EXE_PAYLOAD_PATH = "RO-Next.exe"
LINUX_PAYLOAD_PATH = "ro-next"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run(command: list[str], *, capture: bool = False) -> str:
    print("+", " ".join(shlex.quote(part) for part in command), flush=True)
    result = subprocess.run(command, check=not capture, text=True, capture_output=capture)

    if capture:
        return result.stdout

    return ""


def ssh(remote: str, command: str, *, capture: bool = False) -> str:
    return run(["ssh", remote, command], capture=capture)


def git_is_clean() -> bool:
    status = run(["git", "-C", str(REPO_ROOT), "status", "--porcelain"], capture=True)
    return not status.strip()


def version_from_cargo() -> str:
    # The package version lives in `ro-next/Cargo.toml`; it is the value that
    # must also appear in `patcher-server.json` and in the live manifest.
    for line in (PACKAGE_DIR / "Cargo.toml").read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("version = "):
            return stripped.split('"', 2)[1]

    raise SystemExit("error: could not read the package version from ro-next/Cargo.toml")


def binary_version(path: Path) -> str | None:
    """Read the version the binary actually embeds.

    `--skip-build` used to reuse whatever happened to be in `target/`, which
    produced a manifest version that did not match the binaries when another
    session bumped `Cargo.toml` between the build and the release.
    """
    try:
        output = subprocess.run(["strings", str(path)], capture_output=True, text=True, timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        return None

    match = re.search(r"RO-Next\s+(\d+\.\d+\.\d+)\s+starting", output)
    return match.group(1) if match else None


def version_tuple(value: str) -> tuple[int, ...]:
    try:
        return tuple(int(part) for part in value.split("."))
    except ValueError:
        return ()


def acquire_release_lock() -> object:
    """Serialize publishers on this checkout.

    The MCP and the manual `publish-ro-next.py` runs share this lock. Without
    it, two publishers can stage/publish concurrently; the loser then waits for
    its own version/hash in `verify()` while the winner's live manifest is
    already visible, which looks like a hung release.
    """
    handle = open(RELEASE_LOCK_PATH, "w", encoding="utf-8")
    try:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        handle.close()
        raise SystemExit(f"error: another RO-Next release is already running (lock {RELEASE_LOCK_PATH})") from None

    handle.write(str(os.getpid()))
    handle.flush()
    return handle


def fetch_manifest() -> dict:
    # urllib is blocked by the host's Cloudflare rule; the release scripts use
    # curl -k for the same reason (the API is HTTPS with a host-only cert).
    output = run(["curl", "-sk", f"{API_BASE}/manifest?client=ro_next"], capture=True)
    return json.loads(output)


def build(version: str) -> tuple[Path, Path]:
    run(["cargo", "build", "--release", "-p", "ro-next"])
    run(["cargo", "xwin", "build", "--release", "--target", WINDOWS_TARGET, "-p", "ro-next"])

    exe = REPO_ROOT / "target" / WINDOWS_TARGET / "release" / "ro-next.exe"
    linux = REPO_ROOT / "target" / "release" / "ro-next"

    for path in (exe, linux):
        if not path.is_file():
            raise SystemExit(f"error: expected build artifact missing: {path}")

    print(f"build {version}: {exe} ({sha256(exe)[:12]}), {linux} ({sha256(linux)[:12]})")
    return exe, linux


def ensure_hd_mount(remote: str, web_root: str) -> None:
    """The payload archive list is deployment data: make sure it mounts hd/."""
    script = f"""
import json
from pathlib import Path
path = Path({str(web_root + '/patcher-server/ro-next-files/client/game_archives.ron')!r})
text = path.read_text()
if '"hd/"' not in text:
    text = text.replace('        "archive/",\\n', '        "archive/",\\n        "hd/",\\n')
    path.write_text(text)
    print("mounted hd/ in payload game_archives.ron")
else:
    print("payload already mounts hd/")
"""
    subprocess.run(["ssh", remote, "python3 -"], input=script, text=True, check=True)


def stage(remote: str, web_root: str, exe: Path, linux: Path, version: str, hd_dir: Path | None) -> None:
    payload = f"{web_root}/patcher-server/ro-next-files"

    ssh(remote, f"install -d {shlex.quote(payload)}")

    for local, name in ((exe, EXE_PAYLOAD_PATH), (linux, LINUX_PAYLOAD_PATH)):
        run([
            "rsync",
            "-a",
            "-e",
            "ssh",
            str(local),
            f"{remote}:{payload}/{name}",
        ])

    with tempfile.NamedTemporaryFile("w", delete=False, prefix="ro-next.version.") as handle:
        handle.write(version)
        version_file = Path(handle.name)

    # rsync -a preserves the mode: a 0600 temp file would make the web server
    # return 500 when the patcher downloads ro-next.version.
    os.chmod(version_file, 0o644)

    try:
        run(["rsync", "-a", "-e", "ssh", str(version_file), f"{remote}:{payload}/ro-next.version"])
    finally:
        version_file.unlink()

    # --delete keeps the payload identical to the repo: files removed from
    # `ro-next/archive` must disappear from the release as well.
    run([
        "rsync",
        "-a",
        "--delete",
        "-e",
        "ssh",
        f"{ARCHIVE_DIR}/",
        f"{remote}:{payload}/archive/",
    ])

    # Seed defaults are shipped with every release: the patcher copies
    # `defaults/window_cache.ron` into a fresh `client/window_cache.ron` on
    # first install, and the same files are the authoritative defaults for
    # existing players when a layout is missing. `--delete` keeps the payload
    # from serving a stale default window layout.
    run([
        "rsync",
        "-a",
        "--delete",
        "-e",
        "ssh",
        f"{DEFAULTS_DIR}/",
        f"{remote}:{payload}/defaults/",
    ])
    print(f"staged defaults from {DEFAULTS_DIR} ({sum(1 for _ in DEFAULTS_DIR.rglob('*') if _.is_file())} files)")

    # The converted Lua archive is a first-run seed, not a patched file: the
    # patcher copies it into a fresh client when the file is missing, and the
    # client regenerates it from the GRFs if it is ever deleted or invalid.
    # Shipping it avoids a first launch that cannot create the archive (for
    # example a read-only Windows install directory).
    if not LUA_ARCHIVE_PATH.is_file():
        raise SystemExit(f"error: expected Lua seed archive missing: {LUA_ARCHIVE_PATH}")
    # Ship it below `defaults/` (a managed path), never as `lua_files.7z` itself:
    # the client-generated `lua_files.7z` in the client root is excluded and
    # protected, and the patcher seeds the root copy from this default only when
    # it is missing.
    run(["rsync", "-a", "-e", "ssh", str(LUA_ARCHIVE_PATH), f"{remote}:{payload}/defaults/lua_files.7z"])
    print(f"staged Lua seed archive {LUA_ARCHIVE_PATH} ({LUA_ARCHIVE_PATH.stat().st_size} bytes)")

    if hd_dir is not None:
        run([
            "rsync",
            "-a",
            "--delete",
            "-e",
            "ssh",
            f"{hd_dir}/",
            f"{remote}:{payload}/hd/",
        ])
        ensure_hd_mount(remote, web_root)
        print(f"staged HD overlay from {hd_dir} ({sum(1 for _ in hd_dir.rglob('*') if _.is_file())} files)")

    print(f"staged payload in {remote}:{payload}")


def set_config_version(remote: str, web_root: str, version: str) -> None:
    # The script must go over stdin: `python3 - <script>` would pass the script
    # as argv after the "-" and silently execute an empty program.
    script = f"""
import json
from pathlib import Path
path = Path({str(web_root + '/patcher-server/config/patcher-server.json')!r})
config = json.loads(path.read_text())
client = config["clients"]["ro_next"]
client["version"] = {version!r}
client["clientVersion"] = f"RO-Next {version} (Rust/wgpu)"
path.write_text(json.dumps(config, indent=4) + "\\n")
print("config version", client["version"])
"""
    print(f"+ ssh {remote} python3 - (update patcher config version to {version})", flush=True)
    result = subprocess.run(["ssh", remote, "python3 -"], input=script, text=True, check=True)
    if result.returncode != 0:
        raise SystemExit("error: could not update patcher-server.json")


def publish(remote: str, web_root: str, reason: str) -> None:
    ssh(
        remote,
        "cd {} && scripts/publish-content-release.sh --client ro_next --reason {}".format(
            shlex.quote(web_root), shlex.quote(reason)
        ),
    )


def verify(exe: Path, linux: Path, version: str, timeout: float, hd_dir: Path | None) -> None:
    exe_hash = sha256(exe)
    linux_hash = sha256(linux)
    deadline = time.monotonic() + timeout
    manifest: dict = {}

    while time.monotonic() < deadline:
        manifest = fetch_manifest()
        live_version = str(manifest.get("version") or "")

        # Another publisher may have shipped a newer version while this one
        # was staging. Do not sit in the loop for the whole timeout: no amount
        # of waiting will make the live manifest go back to `version`.
        if live_version and live_version != version and version_tuple(live_version) > version_tuple(version):
            raise SystemExit(
                f"error: live version {live_version} superseded {version}; another release won the race"
            )

        files = {entry["path"]: entry.get("hash", "") for entry in manifest.get("files", [])}
        if (
            str(manifest.get("version")) == version
            and files.get(EXE_PAYLOAD_PATH) == f"sha256:{exe_hash}"
            and files.get(LINUX_PAYLOAD_PATH) == f"sha256:{linux_hash}"
        ):
            break

        time.sleep(2)
    else:
        raise SystemExit(
            "error: live manifest did not match the new build "
            f"(version {manifest.get('version')!r}, wanted {version!r}, exe hash not confirmed)"
        )

    with tempfile.NamedTemporaryFile("w", delete=False, suffix=".json") as handle:
        json.dump(manifest, handle)
        manifest_path = Path(handle.name)

    try:
        run([
            sys.executable,
            str(REPO_ROOT / "scripts" / "patcher-payload-check.py"),
            "--manifest",
            str(manifest_path),
            "--exe",
            str(exe),
            "--linux",
            str(linux),
            "--expect-version",
            version,
        ] + (["--hd-dir", str(hd_dir), "--require-hd"] if hd_dir is not None else []))
    finally:
        manifest_path.unlink()

    # The manifest hash check cannot see file permissions; the patcher also
    # downloads `ro-next.version` directly, which exposed a 0600 file as a 500.
    entries = {entry["path"]: entry for entry in manifest.get("files", [])}
    version_entry = entries.get("ro-next.version")
    if version_entry is None:
        raise SystemExit("error: payload has no ro-next.version")

    url = version_entry.get("url", "")
    if url.startswith("/"):
        url = API_BASE.split("/patcher-server", 1)[0] + url

    result = subprocess.run(["curl", "-sk", "-w", "\n%{http_code}", url], capture_output=True, text=True)
    body, _, status = result.stdout.rpartition("\n")
    if status.strip() != "200" or body.strip() != version:
        raise SystemExit(f"error: ro-next.version download failed (HTTP {status.strip()}, body {body.strip()!r})")

    # Texture names in the official data can contain literal `..` segments
    # (`gid..(side).bmp`); these must stay downloadable without opening a
    # traversal hole. Download one such file as a smoke test.
    tricky = next((entry for path, entry in entries.items() if ".." in path), None)
    if tricky is not None:
        url = tricky.get("url", "")
        if url.startswith("/"):
            url = API_BASE.split("/patcher-server", 1)[0] + url
        code = subprocess.run(
            ["curl", "-sk", "-o", "/dev/null", "-w", "%{http_code}", url],
            capture_output=True,
            text=True,
        ).stdout.strip()
        if code != "200":
            raise SystemExit(f"error: dot-dot filename download failed (HTTP {code}): {tricky.get('path')}")

    print(f"verified release {version}: live manifest matches the local build")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reason", default="RO-Next build", help="release reason recorded in release.json")
    parser.add_argument("--remote", default="rathena", help="ssh host serving the patcher")
    parser.add_argument("--web-root", default="/home/phantom/ragnarok-web", help="patcher web root on the remote host")
    parser.add_argument("--skip-build", action="store_true", help="reuse the existing build artifacts")
    parser.add_argument("--allow-dirty", action="store_true", help="allow uncommitted changes (not for releases)")
    parser.add_argument("--dry-run", action="store_true", help="print the plan without building or publishing")
    parser.add_argument("--verify-timeout", type=float, default=120.0, help="seconds to wait for the live manifest")
    parser.add_argument(
        "--hd-dir",
        default=os.environ.get("RO_NEXT_HD_DIR", "/home/phantom/Games/ragnarok/CondaRo-client/game/hd"),
        help="HD world-texture overlay to ship as payload `hd/` (set empty to skip)",
    )
    arguments = parser.parse_args()

    version = version_from_cargo()
    print(f"RO-Next release {version} from {REPO_ROOT}")

    if not arguments.allow_dirty and not arguments.dry_run and not git_is_clean():
        raise SystemExit("error: the working tree is dirty; commit the release content first (or pass --allow-dirty)")

    try:
        current = fetch_manifest()
        current_version = str(current.get("version"))
    except Exception as error:  # noqa: BLE001 - the operator needs the real reason
        raise SystemExit(f"error: cannot read the live manifest: {error}")

    if current_version != version:
        print(f"live version {current_version} -> publishing {version}")
    else:
        print(f"live version is already {version}; a new release will still be published")

    hd_dir = Path(arguments.hd_dir) if arguments.hd_dir else None
    if hd_dir is not None and not hd_dir.is_dir():
        raise SystemExit(f"error: HD overlay not found: {hd_dir} (pass --hd-dir, or --hd-dir '' to skip)")

    if arguments.dry_run:
        print(f"dry-run: would build, stage{', HD pack from ' + str(hd_dir) if hd_dir else ''}, publish and verify")
        return 0

    # Hold this for the whole stage/publish/verify sequence. It is released
    # automatically when the process exits, including on an exception.
    release_lock = acquire_release_lock()

    if arguments.skip_build:
        exe = REPO_ROOT / "target" / WINDOWS_TARGET / "release" / "ro-next.exe"
        linux = REPO_ROOT / "target" / "release" / "ro-next"
        for path in (exe, linux):
            if not path.is_file():
                raise SystemExit(f"error: --skip-build but artifact is missing: {path}")

            found = binary_version(path)
            if found != version:
                raise SystemExit(
                    f"error: --skip-build artifact {path.name} reports {found!r}, expected {version}; "
                    "rebuild or drop --skip-build"
                )

        print(f"reusing {exe} ({sha256(exe)[:12]}) and {linux} ({sha256(linux)[:12]})")
    else:
        exe, linux = build(version)

    stage(arguments.remote, arguments.web_root, exe, linux, version, hd_dir)
    # The release manifest embeds the version from patcher-server.json, so the
    # config must be updated *before* publishing (there is a brief window where
    # the API reports the new version with the previous manifest).
    set_config_version(arguments.remote, arguments.web_root, version)
    publish(arguments.remote, arguments.web_root, arguments.reason)
    verify(exe, linux, version, arguments.verify_timeout, hd_dir)

    return 0


if __name__ == "__main__":
    sys.exit(main())
