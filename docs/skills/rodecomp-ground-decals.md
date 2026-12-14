# Ground decals: the missing `RenderSizedSquare` primitives, footprints and the halo anchor bug

Date: 2026-12-09. Source: `github.com/rodecomp/rodecomp`
(`RagEffect.cpp`, `EffectPrimitiveMotion.cpp`,
`EffectPrimitiveRendering.cpp`), `tools/data/rodecomp_effect_coverage.json`
and `tools/data/windows_client_skill_effects.json`.

`CPlayer::UpdateFootprints` (`RagEffect.cpp:17077-17150`) spawns the official
walking/running footprint dummy effects. Their bodies are a single
`CRagEffect::TexturedRise` call each, which launches **primitive 67**
(`RenderSizedSquare`). Primitive 67 was missing from the port, and with it the
whole `RenderSizedSquare` tail of the family (26, 28, 161; 39/88 were already
ported). This change adds the missing primitives, the four footprint bodies and
the footprint spawner, and fixes a pre-existing anchor bug in the shared
`RenderSizedSquare` renderer.

## The anchor bug (pre-existing, affected halos and level rings)

`RenderSizedSquare` calls the 18-argument `RenderTeiRect` with `f1 = 0`
(`EffectPrimitiveRendering.cpp:5942-6040`), and `RenderTeiRect` adds
`this->render.position` to all four corners when `f1 == 0`
(`:846-852`). The port's `render_sized_square` passed
`add_position = false`, so every sized-square decal was emitted **at the world
origin** instead of under its primitive. That silently broke:

* the `TexturedHalo` decals (prim 39): `EF_BOTTOM_LA` 242 (Land Protector,
  skill `SA_LANDPROTECTOR` 288), `EF_BOTTOM_RUNNER` 671,
  `EF_BOTTOM_TRANSFER` 672, `EF_BOTTOM_SPIDER` 404 (Spider Web), ...
* the `TexturedLevelRing` ring (prim 88, `EF_PRESSURE` 365),
* and the new footprint decals (prim 67).

The fix passes `add_position = true`; a regression test asserts the primitive
anchor is added. Before/after (Land Protector halo, prontera):

![Halo before/after](../images/halo-before-after.png)

Left: old build, no halo under the actor (the decal sat at the map origin).
Right: fixed build, the halo (`effect\aaa copy.bmp`) and the first footprint
decals are under the actor.

## New primitives

| prim | motion | renderer | spawner |
| --- | --- | --- | --- |
| 26 | inline `case 26` (`:8755-8779`), rotate + animate texture | `RenderSizedSquare` | `CRagEffect::Map_MagicZone` / `Map_Pika` |
| 28 | inline `case 28` (`:8729-8753`), two rings rotate +3 deg/frame | `RenderSizedSquare` | `CRagEffect::TexturedDoubleRing` |
| 67 | inline `case 67` (`:9718-9738`), alpha -1 every second frame | `RenderSizedSquare` | `CRagEffect::TexturedRise` |
| 161 | `PrimTwinSpin` (`:5056-5100`), two rings +3 deg/frame, -8 alpha in the last 25 frames | `RenderSizedSquare` | `CRagEffect::TexturedTwinSpin` |

## Footprints (implemented)

* `EF_FOOT` 326 (`foot_l_b.tga`, small), `EF_FOOT2` 327 (`foot_r_b.tga`,
  small), `EF_FOOT3` 447 (`foot_l2.tga`, large), `EF_FOOT4` 448
  (`foot_r2.tga`, large); lifetime 340 frames (`EffectTypes.cpp:335-336`,
  `:456-457`).
* `Client::update_footprints` runs every frame and matches the official
  `CPc::Render` conditions (`Player.cpp:2294-2298`):
  * the **walking** decals (`EF_FOOT`/`EF_FOOT2`, interval 12) only spawn while
    the actor has the **Chase Walk** option (`entity.effect_state() & 0x4000`,
    `IsChaseWalking` = `OPTION_CHASEWALK`, bit 14). A normally walking player
    leaves **no** footprints (the first implementation spawned them for every
    moving player; fixed after seeing normal walking leave shoe prints).
  * the **running** decals (`EF_FOOT3`/`EF_FOOT4`, interval 7) spawn while
    `render.flags & 0x8000` and `runStartTick > interval`. The flag comes from
    `EF_RUN` 442, launched by `TK_RUN` 411 (`GameModePackets.cpp:19157-19162`).
  The decal position is the previous frame position and the launch angle is the
  movement direction + 135 degrees (the official
  `LaunchDummyEffect(..., angle)` argument).

## Scan: what needs these primitives

Every `TexturedRise`/`Map_MagicZone`/`TexturedDoubleRing`/`TexturedTwinSpin`
call site in the decompilation (`grep -rn "TexturedRise(\|Map_MagicZone(\|Map_Pika(\|TexturedDoubleRing(\|TexturedTwinSpin("`):

| effect | id | helper | launched by |
| --- | --- | --- | --- |
| `EF_FOOT` | 326 | `TexturedRise` | `CPlayer::UpdateFootprints(1)` (chase walking) |
| `EF_FOOT2` | 327 | `TexturedRise` | `CPlayer::UpdateFootprints(1)` |
| `EF_FOOT3` | 447 | `TexturedRise` | `CPlayer::UpdateFootprints(2)` (`render.flags & 0x8000`) |
| `EF_FOOT4` | 448 | `TexturedRise` | `CPlayer::UpdateFootprints(2)` |
| `EF_LEVEL99_6` | 398 | `TexturedDoubleRing` | level-99 aura (`EF_LEVEL99` family) |
| `EF_GREEN99_6` | 680 | `TexturedDoubleRing` | level-99 green aura |
| `EF_LEVEL99_150` | 881 | `TexturedDoubleRing` | level-99 generic aura |
| `EF_BEGINSPELL_N2` | 831 | `TexturedTwinSpin` | 4th-class skills (`SkillActionSkyEmperor.cpp:204`, `SkillActionSpiritHandler.cpp:310`) |
| `EF_MAP_MAGICZONE` / `2` / `3` / `4` | 650 / 651 / 687 / 688 | `Map_MagicZone` + `Map_Pika` | map scripts / `EffectMaker` (magic zones, `mjin*.tga`, `pikapika2.bmp`) |
| `EF_GLOW4` | 695 | `Map_MagicZone` | map glow |
| `EF_GLOW_BLACK` | 2402 | `Map_MagicZone` | map glow |

Skill scan result (`rodecomp_effect_coverage.json`, 313 skills, plus the
Windows descriptor table): **no learnable pre-renewal skill uses primitives
26/28/161's effects directly.** The only skill path is `TK_RUN` 411 ->
`EF_RUN` 442 -> `0x8000` -> the footprint decals (now rendered). That path was
broken before: the generator had put `EF_RUN` on the unreachable `Ground` lane
(2019 `groundEffectId`) with a target anchor, so `TK_RUN` never spawned the run
body. It is now curated to the `Success`/caster lane
(`GameModePackets.cpp:19157-19162`) and the bogus Ground lane is dropped. The two
`EF_BEGINSPELL_N2` descriptor rows belong to 4th-class skills (ids 5442/5475,
Sky Emperor / Spirit Handler) that do not exist in this pre-renewal server.
The level-99 aura rings are covered by the client's dedicated
`Level99Bubble`/`GroundAura` renderer (`world/effect/aura.rs`), and the map
magic zones are map-side `EffectMaker` spawns (not skills); the primitives are
now available if those map effects are wired later.

## Remaining

The footprint decals fade by design (alpha 150 -> 0 over ~300 frames) and are
drawn on the ground with the normal alpha queue; no remaining known gaps in
this area. The `EF_MAKEBLUR` afterimages and the Shadow Form black silhouette
are still approximated (see `rodecomp-unported-body-animations.md`).
