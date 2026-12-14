# RO-Next patcher releases

The Windows/Linux game payload is published as an immutable content release on
the rAthena web host. A release is a snapshot of
`/home/phantom/ragnarok-web/patcher-server/ro-next-files/` plus a manifest; the
live API reads through `patcher-server/current-ro_next`.

## One command

```bash
scripts/publish-ro-next.py --reason "inventory V3 + guild emblem"
```

What it does, in order:

1. Reads the version from `ro-next/Cargo.toml` and refuses to run when the git
   working tree is dirty (a release must exist as a commit).
2. Builds the Linux client (`cargo build --release`) and the Windows client
   (`cargo xwin build --release --target x86_64-pc-windows-msvc`).
3. Stages `RO-Next.exe`, `ro-next`, `ro-next.version` and `archive/` into the
   patcher work directory. `archive/` is mirrored with `rsync --delete`, so data
   files removed from the repo disappear from the payload as well.
4. Publishes an immutable release (`scripts/publish-content-release.sh
   --client ro_next`) and records the new version in
   `patcher-server/config/patcher-server.json` (`version` and `clientVersion`).
5. Verifies the live manifest: the version, the `RO-Next.exe` hash, the Linux
   `ro-next` hash and every `archive/**` hash must match the local build, and
   runs `scripts/patcher-payload-check.py` against the freshly served manifest.
   The script exits non-zero if anything is stale.

`--dry-run` prints the plan and changes nothing; `--skip-build` reuses the
current `target/` artifacts; `--allow-dirty` is only for experiments.

## Drift check

```bash
scripts/patcher-payload-check.py \
  --exe target/x86_64-pc-windows-msvc/release/ro-next.exe \
  --linux target/release/ro-next
```

It fails when:

- the live manifest version differs from `ro-next/Cargo.toml`,
- any `archive/**` file in the repo has a different hash than in the payload,
- `RO-Next.exe` or the Linux `ro-next` differs from the local build,
- a deployment file (`client/game_archives.ron`,
  `defaults/interface_settings.ron`) is missing.

The version comparison is the guard against "built but never published": pull
the repo, bump `ro-next/Cargo.toml`, run `cargo build`, and the check fails
until a matching release is published.

## Deployment specifics (not overwritten by the script)

Keep these files as they are in the payload; the script only ships the binary,
the version marker and `archive/`:

- `client/game_archives.ron` — points at `../game/*.grf` (installer layout).
- `defaults/interface_settings.ron` — seed settings for fresh installs.
- `defaults/window_cache.ron`, `dxcompiler.dll`, `dxil.dll`, docs.

## Rollback

```bash
ssh rathena
cd /home/phantom/ragnarok-web
scripts/publish-content-release.sh --client ro_next --list
scripts/publish-content-release.sh --client ro_next --rollback --to <release-id>
```

Releases live outside the docroot under
`/home/phantom/patcher-releases/ro_next/<release-id>/`; the previous two are
kept.
