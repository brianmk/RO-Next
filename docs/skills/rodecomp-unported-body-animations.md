# Actor body animations still not reproduced (post-Kaite audit)

Date: 2026-12-09. Source: `github.com/rodecomp/rodecomp` (`RagEffect.cpp`,
`ActorGeometry.cpp`, `Player.cpp`, `RenderObject.cpp`) and
`tools/data/rodecomp_effect_flags.json`; port status from
`ro-next/src/world/effect/port/registry*.rs`.

Kaite (`EF_REFLECTBODY` 419, `render.flags & 0x200`) was the last *ported but
unrendered* flag with a visible animation; it is now implemented with the
official `CRenderObject::RenderAura` pass (four expanding, fading body-sprite
copies behind the actor plus the `0x96` body alpha) in
`ro-next/src/world/entity/common.rs`, launched by `EFST_KAITE` from
`archive/data/client/status_effect_launches.ron`.

This document lists the body animations that remain. They are **not** missing
skill data rows: the official effect ids are already confirmed in
`tools/data/rodecomp_effect_coverage.json`; what is missing is the renderer
side of the `render.flags` contract.

## 1. Render-flag body animations

| flag | official effect | used by | official visual | RO-Next |
| --- | --- | --- | --- | --- |
| `0x8` | `EF_ASSUMPTIO` 375 | `HP_ASSUMPTIO` 361 | white pulse outline (`Player.cpp:1178`) | implemented (`status_pulse_outline`) |
| `0x10` | `EF_BABYBODY` 420/421/540 | `SL_SWOO` 470 | `ScaleByPulse` shrink 0.5-1.0 (`RenderObject.cpp:751-758`) | implemented (`render_pulse_scale`) |
| `0x40` | `EF_SPINEDBODY` 414/466, `EF_LANDBODY` 446 | `TK_TURNKICK` 417, `TK_HIGHJUMP` 426 | body rotation (`ActorGeometry.cpp:205-222`) | implemented (`apply_body_swing`) |
| `0x200` | `EF_REFLECTBODY` 419 | `SL_KAITE` 465 | `RenderAura` 4 trail copies + `0x96` body alpha | implemented this change |
| `0x800` | `EF_ASURABODY` 424/427, `EF_FLOWERCAST` 488 | Soul Link skills, SG comfort | real silhouette outline (`Player.cpp:1139-1190`) | implemented (outline copies) |
| `0x80000` | `EF_UNDEADBODY` 655/656 | Undead property | grey silhouette outline | implemented |
| `0x20` | `EF_PRESSEDBODY` 413 | `TK_DOWNKICK` 415 | vertical squash from `effectPhase` (`ActorGeometry.cpp:129-145`) | ported (`rag_batch_j.rs`), **renderer ignores 0x20** |
| `0x80` | `EF_KICKEDBODY` 415 | `TK_COUNTER` 419 | vertical hop/squash from `effectPhase` (`ActorGeometry.cpp:114-127`) | ported, **renderer ignores 0x80** |
| `0x100` | `EF_HITBODY` 417 | monster hit | white overlay alpha ramp (`GameObject.cpp:403-417`) | **not ported**, no renderer path |
| `0x400` | `EF_GIANTBODY` 422/423 | monster/NPC skills | `ScaleByPulse` grow 1.0-1.5 from `growPhase` (`RenderObject.cpp:760-767`) | **not ported** (no `growPhase`), no renderer path |
| `0x1000` | `EF_4WAYBODY` | 4-way body effects | `RenderBlur`: 4 offset additive copies fading via `effectPhase` (`RenderObject.cpp:1832-1883`) | ported, **renderer ignores 0x1000** |
| `0x2000` | `EF_QUAKEBODY`/2/3/4 | `TK_JUMPKICK` 421 | random per-vertex jitter (`RenderObject.cpp:1885-1907`) | ported, **renderer ignores 0x2000** |
| `0x4000` | `EF_BLUEBODY` 542, `EF_TAE_READY` 449, `EF_HATED` 543, `EF_MADNESS_BLUE` 625, `EF_BLUELIGHTBODY` 1003, `EF_NEW_GRANDCROSS` 1420 | `SL_KAUPE` 464, `SL_KAITE` 465, SG comfort 431-434, `SL_KAIZEL` 462, `SL_KAAHI` 463, `GS_MADNESSCANCEL` 504 | persistent blue additive overlay (`GameObject.cpp:420`) | `draw_tinted_quad` exists but **flags are not bridged**; approximated by body flashes |
| `0x40000` | `EF_MADNESS_RED` 626, `EF_UNK_1398` | `GS_ADJUSTMENT` 505, `GS_GATLINGFEVER` 517 | persistent red additive overlay (`GameObject.cpp:424`) | same partial gap |
| `0x8000` | `EF_RUN` 442 | `TK_RUN` 411 | run footprints (`Player.cpp:2297`, `UpdateFootprints(2)`) | ported, **renderer only records 0x8000** |
| `0x10000` | `EF_JUMPBODY` 445/1072 | jump effects | sprite lift + alpha fade (`Player.cpp:1195-1203`) | ported (`rag/missing.rs`), **renderer ignores 0x10000** |
| `0x20000` | `EF_LANDBODY` 446 | `TK_HIGHJUMP` 426 | landing rise + alpha ramp (`Player.cpp:1205-1218`) | ported, **renderer ignores 0x20000** |
| `0x100000` | `EF_MANHOLE` 823 | manhole skills | sink (`24000/desiredDistance`) + +60° rotation + dark additive (`Player.cpp:1223-1236`, `RenderObject.cpp:2107-2113`) | **not ported**, no renderer path |

The `0x1`/`0x2`/`0x4` blend/blink flags are not body animations; for persistent
statuses they are implemented through `status_visual_effects.ron`
(`additive`/`scope`, `WeaponBlink`). Their **skill-cast** counterparts
(`EF_REDBODY`, `EF_LIGHTBLADE`, `EF_AURABLADE2`, ...) still fall back to
`BodyFlash`/tint layers.

## 2. Skills whose official effect has no texture (flag/tint-only)

`tools/data/rodecomp_effect_coverage.json` lists 22 skills whose official
effects carry no renderable asset. `SL_KAITE` 465 is resolved by the new
`RenderAura` pass; the remaining 21 are:

`WZ_EARTHSPIKE` 90, `BA_FROSTJOKER` 318, `DC_SCREAM` 326, `LK_BERSERK` 359,
`HW_MAGICCRASHER` 365, `HW_MAGICPOWER` 366, `SN_FALCONASSAULT` 381,
`PF_MINDBREAKER` 402, `PF_MEMORIZE` 403, `TK_HIGHJUMP` 426, `SL_KAUPE` 464,
`SL_SKE` 471, `PF_DOUBLECASTING` 482, `CG_TAROTCARD` 489, `GS_FLING` 501,
`GS_MADNESSCANCEL` 504, `GS_ADJUSTMENT` 505, `GS_GATLINGFEVER` 517,
`NJ_HYOUSENSOU` 537, `CR_SHRINK` 1002, `RG_CLOSECONFINE` 1005.

Most are tints (implemented as body tints/flashes) or the flag rows above.
`TK_HIGHJUMP` 426 (jump/land), `SL_KAUPE` 464 (blue overlay), the three
Gunslinger madness skills and `CR_SHRINK` 1002 depend on section 1.

## 3. Persistent status auras still approximated

* **`EF_MAKEBLUR` afterimages** (Overthrust 25, Overthrust Max 188, Energy
  Coat 31, Spear Quicken 68, One-Hand Quicken 161): the official ghost
  afterimage pass on the weapon/body sprite is approximated by a tinted glow /
  body ghosts.
* **Shadow Form (394)** `EF_CLOAKING3` `SetColor(50,0,0,0)`: only the alpha
  fade is reproduced, not the black silhouette.
* **Blood Sucker (464)** shares `EF_REDBODY` with Berserk but its
  `status_visual_effects.ron` row is still not additive.
* **Kaite (153) blue overlay**: the status now has the `RenderAura` trail and
  the `0x96` body alpha, but the official `EF_BLUEBODY` (`0x4000`)
  persistent blue tint is still approximated by the skill's `BodyFlash`.

## 4. What "ported" already means

`registry_batch_j.rs` ports the effect **bodies** for
`EF_PRESSEDBODY`, `EF_KICKEDBODY`, `EF_4WAYBODY`, `EF_QUAKEBODY`(2/3/4),
`EF_LANDBODY`, `EF_RUN` and `EF_BABYBODY`: each writes the official
`render.flags` / phase register every frame. The visual bridge
(`world/effect/port/visual.rs::apply_render_fields`) writes those fields to the
actor. The missing piece for that group is only the `Common::render` consumer
(squash, four-way blur, jitter, lift, run footprints). `EF_GIANTBODY` 422/423,
`EF_HITBODY` 417 and `EF_MANHOLE` 823 additionally need new effect bodies and a
`growPhase`/`hit`/`sink` field in the entity render state.
