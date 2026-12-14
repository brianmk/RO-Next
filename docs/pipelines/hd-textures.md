# HD world textures (albedo override pack)

The HD pack is **not** a renderer feature. It is a folder of the *same* archive paths as the
original world textures, with more pixels. RO-Next resolves every texture by path and mounts
folder archives, so the pack is purely data plus one line in `client/game_archives.ron`.

Scope: GND ground textures and the building/prop textures referenced by RSM models placed on
maps. Sprites, UI and skill-effect textures are out of scope (pixel art must not be
photo-upscaled), and so are normal maps (a separate material channel, not albedo).

Measured on `CondaRo-client` (2026-12-02):

| | files | size |
| --- | --- | --- |
| `data.grf` | 149,167 | 11.46 GiB raw |
| all textures | 53,079 | 3.46 GiB |
| UI textures | 20,988 | 1.47 GiB |
| skill-effect textures | 21,122 | 973 MiB |
| **world albedo (in scope)** | **~10,969** | **1.07 GiB** |

Per map: `prontera` resolves 217 unique textures / 8.8 MiB (100 of them 256x256), `prt_fild08`
65 / 2.8 MiB. The whole `texture\필드바닥` field-ground set (grass/dirt/road tiling) is 1,082
files / 71.7 MiB.

## Pipeline

`tools/hd_pack.py` (Pillow + numpy, no GPU needed for the plumbing):

```bash
# 1. resolve the textures a set of maps references (uses the world_textures binary)
tools/hd_pack.py dump --client /path/to/client --maps prt_fild08 prontera --staging .hd-work

# 2. upscale into an overlay (data/texture/...)
tools/hd_pack.py upscale --staging .hd-work --overlay .hd-work/overlay \
    --engine realesrgan --scale 4 --model realesrgan-x4plus     # GPU
tools/hd_pack.py upscale --staging .hd-work --overlay .hd-work/overlay \
    --engine lanczos --scale 2                                  # CPU fallback

# 3. QA: colour fidelity, wrap-edge seams, sharpness
tools/hd_pack.py qa --staging .hd-work --overlay .hd-work/overlay --report .hd-work/qa

# 4. install: copy the pack next to the game archives and patch client/game_archives.ron
#    (--pack-path is both the directory and the archive entry; keep it outside the
#    patcher-managed client root so updates cannot delete it)
tools/hd_pack.py install --overlay .hd-work/overlay --client /path/to/client --pack-path ../game/hd/

# 5. prove the override through RO-Next's own file loader
tools/hd_pack.py verify --client /path/to/client --overlay .hd-work/overlay --negative

# revert: remove the pack and its archive-list entry
tools/hd_pack.py uninstall --client /path/to/client --pack-path ../game/hd/
```

`--maps-all` dumps every map in the game archive (deduplicated in the staging tree), and
`upscale` is incremental: a texture is re-processed only when its source pixels, engine or
scale change.

## Running the client with the pack

The client resolves `client/game_archives.ron` relative to its **working directory**, so the pack
only has to be listed in the archive list of whichever client dir you launch:

| client | cwd | archive entry | pack location |
| --- | --- | --- | --- |
| patcher install (`linux-patcher/ro-next`, launched by the patcher or `./ro-next`) | the client root | `../game/hd/` | `CondaRo-client/game/hd` (next to `data.grf`, outside the patched root) |
| dev build (`cargo run` from `CondaRO-linux/ro-next/ro-next`) | the crate dir | `hd/` | `hd` symlink to the same `CondaRo-client/game/hd` |

Keep the pack outside the directory the patcher scans (`linux-patcher/ro-next`). The patcher hashes
and can re-download every file in its root that is not in its `exclude` list, so a pack inside it
can be replaced or deleted by an update; `../game/` is outside that root and is never scanned.

`client/game_archives.ron` itself *is* scanned by the patcher, so an update can restore the stock
file and drop the `hd/` line. Either re-run `install` after a patch (it is idempotent and only
re-copies changed textures), or add `"client/game_archives.ron"` to the `ro_next` client's
`exclude` and `protect` lists in `linux-patcher/config/patcher-client.json` -- the same pattern the
project already uses for `archive/data/client/skill_effects.ron`.

Confirm the pack is live without logging in:

```bash
cd <client> && RO_NEXT_TEXTURE_LOG=1 ./ro-next -v 2>&1 | grep -E "texture .*(pron-ch1|prt-fie-tree3)"
# texture pron-ch1.bmp: 512x512          (was 256x256 without the pack)
```

`-v` is required: the default log level is `WARN`, and the texture line is `INFO`. The pack takes
effect immediately even without `cache.7z` (textures then decode straight from the BMPs). To bake
the BC7 cache: `./ro-next --sync-cache`, which processes every texture in the archives once and
exits. `cache.7z` is in the patcher's `protect` list, so it survives updates.

## How the override resolves (three rules that matter)

1. **The archive list is ascending priority.** `GameFileLoader::add_archive` inserts at index 0
   (`ro-next/src/loaders/gamefile/mod.rs`) and lookups take the first hit, so the **last** entry
   in `client/game_archives.ron` wins. `hd/` must be listed *after* `data.grf`:
   ```ron
   (
       archives: [
           "../game/data.grf",
           "../game/CondaRO.grf",
           "../game/palettes.grf",
           "archive/",
           "hd/",
       ],
   )
   ```
2. **Never ship DDS.** `cache.7z` is mounted after all game archives, so it has the highest
   priority, and it holds BC7 sidecars named `<original path>.dds`
   (`TextureLoader::try_load_compressed` short-circuits the source image when one exists). Ship
   source BMP/PNG and let the cache bake them. Cache invalidation is per texture:
   `analyze_files` re-bakes when `blake3(decoded pixels)` differs from the hash appended to the
   cached DDS, so replacing a BMP is picked up without deleting `cache.7z`.
3. **Keep the referenced extension.** `load_texture_data` dispatches on the path suffix, so a PNG
   named `.bmp` fails to decode. The pack keeps each file's original name and extension.

## Colour-key and alpha fidelity

- **BMP**: the client treats pixels matching `r > 0xF0 && g < 0x10 && b > 0x0F` as transparent
  *after* decoding. The pipeline cleans that key with a wrapping nearest-neighbour fill before
  upscaling and stamps exact magenta back afterwards, so cut-outs keep crisp, correct edges
  instead of a magenta halo. It is never converted to alpha.
- **TGA/PNG**: the alpha channel is resampled on its own so soft edges survive.
- **JPG**: written back as JPG (quality 95).

## QA gate

`qa` writes `qa.json`, `qa.md` and `contact.png` (before/after crops of the worst and best
textures). Verdicts:

- `colour drift`: PSNR of the HD image downscaled back to the source resolution `< 30 dB`.
- `tiling seam`: the wrap-around edge of the downscaled HD image is more than 1.35x worse *and*
  more than 1.5 levels worse than the source's own wrap edge. Ground textures tile via
  `AddressMode::Repeat`, so this is the metric that catches upscalers breaking tileability.
- `not upscaled`: output dimension equals the source dimension.

Current shipped pack (2026-12-03): 252 textures from `prontera` + `prt_fild08`,
**Real-ESRGAN x4** (`realesrgan-x4plus`, padding 32, no extra sharpen) in
`hd/data/texture/...` (~474 MiB, 1024x1024 for the 256px sources). QA verdicts:
59 ok, 193 review -- the review verdicts are dominated by colour drift
(PSNR of the downscaled HD image vs source), which is expected for a generative
upscaler; 8 textures additionally show a worse wrap edge (tiling seam). The
earlier CPU Lanczos x2 pack had 252/252 ok but gained no detail.

## Size and delivery

Sources are mostly 8-bit paletted BMPs, but upscaled output is 24-bit RGB, so the unpacked
overlay is larger than the source art: 252 textures / 10.1 MiB of source became 118.5 MiB at 2x.
Scale that to the full world set for planning: ~1.5-2 GiB unpacked for the entire game at 2x,
and ~6-8 GiB at 4x. The client's actual VRAM cost is the BC7 cache (1 byte/px + mips), not the
BMPs.

Delivery options, cheapest to largest:

1. ship the overlay as one **`.7z` or `.grf`** and list it in `game_archives.ron` (both archive
   types are supported) — compressed, one download;
2. ship the **folder** and let the patcher sync individual files — simple, but ~2 GiB of BMPs;
3. bake once and ship `cache.7z` — smallest on disk, but it is the client's global cache, so it
   must be rebuilt whenever the pack changes.

Expect a one-time cost on the first launch after installing a pack: the cache decodes every
texture to validate its pixel hash and bakes the changed ones. A large pack can take a while to
sync.

## Limits

- `MAX_TEXTURE_SIZE = 8192` (asserted in `graphics/capabilities.rs`): 4x is safe for sources up
  to 2048 px; larger sources are clamped.
- HD albedo adds detail, not relief. Without normal maps the lighting model is unchanged.
- The GND lightmap is baked into vertex colours, so "better lighting" is modulated by the
  authored map shadow.
- The prototype was built with the CPU engine because this machine currently exposes no Vulkan
  device (`vkEnumeratePhysicalDevices` fails). The AI engine is a flag away:
  `--engine realesrgan --scale 4`.
- The prototype pack is installed in the live client (`<client>/hd`, 118.5 MiB, 252 textures) and
  `hd/` is now the last archive entry there. Because the CPU engine is soft, revert with
  `tools/hd_pack.py uninstall --client <client>` until the AI pass has run.
