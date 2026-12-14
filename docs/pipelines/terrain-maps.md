# Terrain maps (height + normal) for ground relief

Tessellation needs a **height map**: the vertex shader displaces each GND surface with it, and a
normal map carries the same relief at every distance (far ground falls back to untessellated
quads under LOD, where the normals are the only relief left). `tools/terrain_maps.py` builds both
from the HD albedo pack, validates them, and writes the per-texture amplitude table.

## What a map is

| file | format | contract |
|---|---|---|
| `<name>_h.png` | 16-bit grayscale | `0.5` = ground plane, zero-mean. `displacement = (sample - 0.5) * 2 * amplitude` |
| `<name>_n.png` | RGB8 | OpenGL convention (Y+), **derived from the height** so shading and geometry agree |
| `terrain_heights.ron` | RON | `(name -> amplitude)` in world units; a GND surface is 10 units square, so `0.28` ≈ 2.8 cm |

Zero-mean matters: GAT collision heights do not move, so a height field that only pushes upward
would sink the player's feet by the full amplitude on every tile.

## Pipeline

```bash
# DeepBump engine (GPL-3.0, external build step -- never bundled in the client)
python3 tools/terrain_maps.py --albedo <overlay>/data/texture --only 필드바닥 \
    --out terrain --engine deepbump --amplitude-scale 4

# model-free fallback (MIT-clean): luminance slopes + Frankot-Chellappa integration
python3 tools/terrain_maps.py --albedo <overlay>/data/texture --only 필드바닥 \
    --out terrain --engine builtin
```

`--amplitude-scale` multiplies the per-material amplitudes before the normals are derived from
the same height, so relief and shading stay consistent. The shipped Prontera/Geffen set and the
dungeon set were both generated with `4` (cobbles `0.28 -> 1.12`, default `0.15 -> 0.6`); the
class table on its own is a quarter of the tuned values.

DeepBump lives outside the repository (`~/tools/deepbump` by default: `cli.py`,
`deepbump256.onnx`, and a venv with `onnxruntime`). Get it from
<https://github.com/HugoTini/DeepBump> (GPL-3.0). It is used only at build time; the generated
PNGs are data.

## The four corrections (each one was measured, not guessed)

1. **Low-frequency cut** (`--tile-cutoff 3`): a texture's painted light/occlusion gradient
   integrates into a large-scale tilt; on a torus that tilt is a sawtooth, so it appears as a
   cliff at every tile edge. Removing a few cycles keeps stone-scale relief.
2. **Height smoothing** (`--height-smooth 2`): a 256² palette texture upscaled to 512 carries
   pixel-scale noise that is not relief; left in, the derived normals point sideways.
3. **Wrap seal** (`--seal-band 8`): integration leaves a residual step at the tile edge even when
   the albedo tiles perfectly. Eight pixels blended either side removes it (measured 1.5x worse
   than the albedo's own wrap edge before, 0.0 after).
4. **Normals derived from the height**: DeepBump's height and its *own* normal map disagree under
   any single convention (best |correlation| 0.55, plain 0.02), which would shade the bumps inside
   out. Never ship the network's normals next to an integrated height.

## QA gate

`qa/qa.md` + `qa/qa.json` + `qa/contact.png` (albedo / normal / height / displaced preview per
texture). Verdicts:

- `height wrap worse than source` — only when the *albedo* tiles (`albedo wrap < 1.3`) but the
  height does not.
- `relief too weak` — mean world-space slope `< 0.02`; the texture would be flat anyway.

The `source tiles` column is an asset fact worth keeping: several old RO ground textures do not
tile (e.g. `prt_도시01`, `prt_도시03`, `prt_초원06`), so they show a seam in-game today,
independently of displacement.

## Current run (Prontera field-ground set)

```
23 textures, engine deepbump, 23 ok / 0 to review, 20 s
19 MiB of maps (512x512, 16-bit heights + RGB8 normals)
```

Amplitudes: `prt_도시*` 0.28, `prt_바위*` / `prt_언덕*` 0.20, `prt_흙*` 0.15, `prt_초원*` 0.03
(grass is effectively flat — the AI height correctly reports no relief, and grass needs blade
geometry, not displacement).

## Engine side: the prototype (implemented)

The maps are consumed by a CPU-baked prototype in the map loader. Both shading layers are
user-facing now (Graphics Settings, persisted in `client/graphics_settings.ron`):

| setting | options | effect |
| --- | --- | --- |
| Terrain detail | Off / Low / High / Ultra | GND subdivision 2/4/8 with height-map displacement |
| Grass detail | Off / Low / Medium / High | 2/4/8 procedural blades per grassy tile |

Environment variables (`RO_NEXT_TERRAIN`, `RO_NEXT_GRASS`, plus the `_FORCE`
variants) still override the settings for tests.

One correctness detail that cost a debugging round: some GND surfaces are wound
the other way round, which produced **down-facing normals**; after normal
smoothing the shaded ground looked randomly lit "from the wrong side" in patches.
`loaders/map/vertices.rs::upward()` now forces every ground normal to face up.

At map load, `loaders/map/terrain.rs` reads `data\client\terrain_heights.ron`, resolves
`<name>_h.png` for each ground texture (only where the amplitude is non-zero and the file exists),
and `loaders/map/vertices.rs` subdivides each **top** surface into a displaced grid. Walls stay as
two triangles.

Design points:

- **Displacement fades to zero at the surface border** (smoothstep over the parametric distance),
  so adjacent tiles and adjacent materials never crack — this replaces the "world-space sampling"
  requirement at the cost of the outer ring of each 10-unit tile staying flat.
- **The displacement is baked into the mesh**, so every pass that draws the ground (forward *and*
  the directional-shadow pass) sees it automatically. Shadow parity, which was the riskiest part
  of a shader-side implementation, is free.
- Normals are recomputed per triangle and smoothed as before, so the relief shades with the existing
  pipeline. The shipped `_n.png` maps are redundant for this prototype and become useful when the
  displacement moves to the shader (LOD: far ground falls back to flat quads and needs the normal
  map for relief).

Verified: `cargo test -p ro-next --lib -- terrain` (6 tests: amplitude table parsing, path
derivation, wrapping height samples, grid triangle count, border sealing, normalized normals) and
a runtime run on the live client, which logs
`terrain: subdivision 4 on, 11 of 12 ground textures have a height map` for Prontera.

Cost per map, measured and derived from the 52-byte vertex format:

| setting | triangles / top surface | Prontera (28,498 tops) | vertex memory |
| --- | --- | --- | --- |
| Low (2x2) | 8 | ~228k | ~12 MiB |
| High (4x4) | 32 | ~714k vertices / ~912k triangles | ~45 MiB |
| Ultra (8x8) | 128 | ~2.86M vertices / ~3.6M triangles | ~180 MiB |

Measured on the Geffen menu map (13,903 top surfaces): tessellation takes ~130 ms at Ultra and
logs `terrain: subdivision 8 on, 10 of 10 ground textures have a height map` plus
`terrain: tessellated 13903 surfaces, largest height map offset 0.593 world units`.

## LOD and culling (implemented)

The ground is a single mesh only when terrain is off. With terrain on and bindless support, the map
is split into **16x16 tile chunks** (160 world units square) and each chunk is built twice:

| level | subdivision | triangles per top surface | used when |
| --- | --- | --- | --- |
| near | the `Terrain detail` setting (2/4/8) | 8 / 32 / 128 | chunk centre closer than `LOD_DISTANCE` (480 units) |
| far | 2x2 | 8 | farther away |

Both levels live in the same vertex/index buffers, so the renderer selects one with an index range
(`ModelInstruction`), no extra buffers, no draw-call explosion. Measured on the Geffen menu map:
`terrain: tessellated 27806 surfaces, largest height map offset 0.593 world units, 64 LOD chunks`.

Chunks are additionally **frustum culled** with the same `Frustum::new(camera.view_projection_matrix())`
test the object culling uses; the chunk AABB is padded by 2 units so displaced ground is never culled
early. The shadow passes deliberately keep the **near** level for every chunk, so the casters do not
depend on the camera that renders the visible frame.

Non-bindless GPUs keep the single-level path (the per-texture sub-mesh split cannot carry ranges).

## Prototype mode: generated ground textures

`tools/ai_textures.py` regenerates ground textures with SDXL instead of upscaling
them, and `RO_NEXT_PROTOTYPE_TEXTURES` makes the client use that pack:

```bash
# stage the textures of the maps you want (hd_pack.py does the archive work)
python3 tools/hd_pack.py dump --client <client> --maps pay_dun00 prontera --staging .ai-work

# regenerate them; the pack layout matches the HD overlay
python3 tools/ai_textures.py --staging .ai-work --out <client>/game/ai --ground-only

# use the pack; without the variable the client loads the normal textures
RO_NEXT_PROTOTYPE_TEXTURES=1 ./ro-next
```

What it does differently from the upscale path:

* **Tiling by construction.** Every convolution in the UNet and the VAE is
  switched to circular padding, so the model never sees a border. The init image
  is resampled by tiling 3x3 and cropping, because a plain LANCZOS resize breaks
  periodicity before the model is even involved.
* **Strength follows the source.** img2img inherits its init image's seams.
  Payon Cave's floor textures measure wrap ratios of 1.1, 2.9, 4.9 and 9.1 — three
  of the four do not tile at all — and the strength needed to break an inherited
  seam is proportional: 0.35 -> 6.5, 0.55 -> 2.5, 0.75 -> 1.5, 0.90 -> 1.05 on the
  worst one. The tool therefore picks 0.35 / 0.65 / 0.90 from the source's own
  wrap ratio.
* **Palette transfer.** Mean and standard deviation per channel are moved onto
  the source, otherwise the model's far more saturated palette stops matching the
  map around it.

A texture whose source does not tile cannot be repaired by upscaling at all, so
this is the only path that fixes the seams the original RG art already has.

### Second stage: CHORD for the material maps

`tools/chord_materials.py` runs Ubisoft's CHORD through a running ComfyUI and
adds normal, height and roughness. Its basecolor is *worse* at the tile edge than
the stage-1 albedo (measured 1.7 -> 3.2 on a strongly structured tile) because it
preserves the seams of its input and adds a small one of its own, while its
normal map stays at the input's level (1.2..1.8). So the order is:

```bash
python3 tools/ai_textures.py    --staging .ai-work --out <client>/game/ai --ground-only
python3 tools/chord_materials.py --staging .ai-work --out <client>/game/ai \
        --from-pack <client>/game/ai --keep-basecolor --ground-only
```

`--keep-basecolor` keeps the stage-1 albedo and takes only the material maps,
which is the combination that tiles *and* carries a real roughness channel. The
roughness ends up in the normal map's alpha because that is what the shader
reads; metalness is written by CHORD but the client has no channel for it.

## What is still missing
- **Material seams**: the border falloff is now a fixed 0.75 world units (it used to be 25% of the
  tile, i.e. 2.5 units of flat ground on every tile), which removes the plateau but leaves a thin
  ramp at material borders.
- **Collision mismatch**: the displacement is visual only. Entity positions and walkability come
  from the GAT heights, which do not move, so on strongly displaced ground (amplitudes around 1.0)
  characters can float above or sink into the visible surface. The zero-mean height contract keeps
  this symmetric, but it is still visible.
- Per-map texture coverage: height maps exist for the Prontera field-ground set and the Geffen menu
  map (33 ground textures total); every other map gets no displacement.
- Per-material blending: amplitude is per texture with a smoothstep edge falloff, so the outer ring
  of each 10-unit tile stays flat and material borders are audible as a slight plateau.
