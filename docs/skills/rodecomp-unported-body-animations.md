# Actor body animations — port status (post-Kaite audit)

Date: 2026-12-09. Source: `github.com/rodecomp/rodecomp` (`RagEffect.cpp`,
`ActorGeometry.cpp`, `Player.cpp`, `RenderObject.cpp`) and
`tools/data/rodecomp_effect_flags.json`; port status from
`ro-next/src/world/effect/port/registry*.rs`.

Kaite (`EF_REFLECTBODY` 419, `render.flags & 0x200`) was the last *ported but
unrendered* flag with a visible animation. It and the rest of the official
`render.flags` body-animation contract are now implemented; this document is the
remaining-gap inventory.

## 1. Render-flag body animations

| flag | official effect | official visual | status |
| --- | --- | --- | --- |
| `0x1` | `EF_REDBODY` 368, `EF_MEMORIZE` 505, `EF_SHRINK` 599, ... | body blend 5 (additive) + `SetColor` | implemented (flag bridge + tint) |
| `0x2` | `EF_AURABLADE2` 474, ... | weapon layer additive | implemented (flag bridge) |
| `0x4` | `EF_LIGHTBLADE` 382 | weapon layer blinks on alternate frames | implemented (flag bridge) |
| `0x8` | `EF_ASSUMPTIO` 375 | white pulse outline (`Player.cpp:1178`) | implemented (`status_pulse_outline`) |
| `0x10` | `EF_BABYBODY` 420/421/540 | `ScaleByPulse` shrink 0.5-1.0 | implemented (`render_pulse_scale`) |
| `0x20` | `EF_PRESSEDBODY` 413 | vertical squash `ActorGeometry.cpp:129-145` | implemented (`pressed_body_scale`) |
| `0x40` | `EF_SPINEDBODY` 414/466, `EF_LANDBODY` 446 | body rotation (`ActorGeometry.cpp:205-222`) | implemented (`apply_body_swing`) |
| `0x80` | `EF_KICKEDBODY` 415 | vertical hip-hop `ActorGeometry.cpp:114-127` | implemented (`kicked_body_shift`) |
| `0x100` | `EF_HITBODY` 417 | white overlay alpha ramp `GameObject.cpp:403-417` | ported + implemented (`hit_body_overlay_alpha`) |
| `0x200` | `EF_REFLECTBODY` 419 | four expanding/fading body copies + `0x96` body alpha | implemented (`RenderAura`, `kaite_aura_trail`) |
| `0x400` | `EF_GIANTBODY` 422/423 | `ScaleByPulse` grow 1.0-1.5 (`growPhase`) | ported + implemented (`grow_scale`) |
| `0x800` | `EF_ASURABODY` 424/427, `EF_FLOWERCAST` 488 | blue silhouette outline | implemented (outline copies) |
| `0x1000` | `EF_4WAYBODY` | 4 offset additive copies fading by `effectPhase` (`RenderBlur`) | implemented (`four_way_blur`) |
| `0x2000` | `EF_QUAKEBODY`/2/3/4 | random per-quad jitter (`ApplySpriteJitter`) | implemented (`quake_jitter`) |
| `0x4000` | `EF_BLUEBODY` 542, `EF_TAE_READY` 449, `EF_HATED` 543, `EF_MADNESS_BLUE` 625, `EF_BLUELIGHTBODY` 1003, `EF_NEW_GRANDCROSS` 1420 | blue additive overlay (`DrawTintedQuad`) | implemented (flag-selected overlay) |
| `0x8000` | `EF_RUN` 442 | run footprints (`UpdateFootprints(2)` -> dummy effects 447/448) | **remaining**: no footprint decal layer yet; `runStartTick` is recorded |
| `0x10000` | `EF_JUMPBODY` 445/1072 | sprite lift + alpha fade (`Player.cpp:1195-1203`) | ported + implemented (`jump_body_pose`) |
| `0x20000` | `EF_LANDBODY` 446 | landing rise + alpha ramp (`Player.cpp:1205-1218`) | ported + implemented (`land_body_pose`) |
| `0x40000` | `EF_MADNESS_RED` 626, `EF_UNK_1398` | red additive overlay (`DrawTintedQuad`) | implemented (flag-selected overlay) |
| `0x80000` | `EF_UNDEADBODY` 655/656 | grey silhouette outline | implemented |
| `0x100000` | `EF_MANHOLE` 823 | sink + +60 deg rotation + dark additive (`Player.cpp:1223-1236`) | ported + implemented (`manhole_alpha`) |

Implementation notes:

* The screen-space transforms (kicked, 4-way, quake, jump, land, manhole) are
  accumulated per actor and applied as a post-pass over the entity's
  `EntityInstruction`s (`screen_offset`, vertical `world[1]` squash, alpha/tint
  multipliers) before the afterimage ghosts. `EntityInstruction`/
  `ForwardEntityInstanceData` gained `screen_offset` and the forward entity
  shader applies it in NDC (y down, output pixels).
* The sprite-height fractions are derived from the projected body billboard at
  the 720p reference viewport, so the official 480p pixel offsets keep their
  relative size without a hard-coded camera distance.
* `EF_GIANTBODY`/`EF_GIANTBODY2`, `EF_HITBODY` and `EF_MANHOLE` were ported
  (`rag_batch_j.rs`); the giant body also needed the `growPhase` register
  (`render_phase::grow_scale`, bridge in `port/visual.rs`).

## 2. Remaining skill/status gaps

* **Run footprints (`0x8000`)** — the only render-flag visual still missing. The
  official client spawns the dummy effects `EF_FOOT3`/`EF_FOOT4`
  (`effect\foot_l2.tga` / `foot_r2.tga`) every seven steps while a TaeKwon runs
  (`CPlayer::UpdateFootprints(2)`, `RagEffect.cpp:17077-17150`). The client has
  no ground-decal layer or dummy-effect spawn path yet; the run body itself is
  already animated by the movement state.
* **`EF_MAKEBLUR` afterimages** (Overthrust 25, Overthrust Max 188, Energy
  Coat 31, Spear Quicken 68, One-Hand Quicken 161) are approximated by a tinted
  glow; the exact ghost pass on the weapon/body sprite is not reproduced.
* **Shadow Form (394)** `EF_CLOAKING3` `SetColor(50,0,0,0)`: the status row
  reproduces the 0.20 alpha fade; the black silhouette is not applied.
* **Kaite blue layer**: the status now draws the `RenderAura` trail and the
  `0x96` body alpha, and the blue `EF_BLUEBODY` overlay is implemented as a
  flag effect; the persistent status-side blue row is still approximated by the
  skill's `BodyFlash` data.

The flag/tint-only skills from
`tools/data/rodecomp_effect_coverage.json` now animate through the paths above
(`LK_BERSERK` 359, `PF_MEMORIZE` 403, `GS_FLING` 501, `CR_SHRINK` 1002 were the
last four without a ported body mapping; they were added to
`tools/gen_ported_skill_map.py`).
