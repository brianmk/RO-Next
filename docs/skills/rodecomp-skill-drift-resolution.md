# Skill-effect id drift: corroborating the 2019 ids against our own client

Follow-up to `docs/skills/rodecomp-skill-status-aura-audit.md` sections 4.2 and 5. The
2026 decompilation (`rodecomp`, Ragexe 2026-02-19) and the 2019-era skill table
our data uses (`tools/data/windows_client_skill_effects.json`, from roBrowserLegacy's
`SkillEffect.js`) map some skills to different effect ids. This note records, per
remaining drift skill, which id the **2019 CondaRO client** plays, and the
evidence from our own 2019 artifacts.

## Evidence sources (2019 side)

| source | what it proves | file |
| --- | --- | --- |
| `CondaRO.exe` ASCII strings | the 2019 client compiles the effect implementation whose asset paths appear | `/home/phantom/Games/ragnarok/CondaRO-linux/client/game/CondaRO.exe` |
| `CondaRO.exe` EUC-KR strings | Korean asset paths (`.spr`, `.str`) of the same implementations | same |
| `data.grf` → `data\luafiles514\lua files\skilleffectinfolist\effectid.lub` | the 2019 client's own effect-id enum for effects reachable from Lua (`EF_HITLINE4 = 429`, `EF_HITLINE5 = 430`, `EF_FLOWERCAST = 488`, `EF_BLUECASTING = 441`, `EF_BEGINSPELL = 12`, ...) | `data.grf` |
| roBrowserLegacy `SkillEffect.js` | per-skill field → effect id in the 2019-era table | `tools/data/windows_client_skill_effects.json` |
| roBrowserLegacy `EffectTable.js` | the 2019-era effect implementation + its own description of the effect (`name`) | `tools/data/windows_client_effect_layers.json` |

The effect **implementations** are taken from the decompiled 2026 client for the
chosen id (`effect_defs.json` in the audit workspace; every id still exists in
the decompilation). Asset string presence in `CondaRO.exe` proves the 2019 client
implements the effect that draws that asset; when the 2026 candidate's only asset
is shared between many effects it does not discriminate, so the effect's own
2019-era description (`EffectTable.name`) is used as the primary evidence.

## Decisions

| skill | 2026 id | 2019 id | decision | evidence |
| --- | --- | --- | --- | --- |
| 268 `MO_STEELBODY` | 261 `EF_GUMGANG2` | 254 `EF_STEELBODY` | **254** | `EffectTable` names 254 *"Mental Strength (Visual Effect)"* (the skill's English name); the 2019 table maps the skill to 254; `CondaRO.exe` has `effect\super1..5.bmp` (`0x71F17B..0x71F1CB`) |
| 270 `MO_EXPLOSIONSPIRITS` | 203 + 261 | 12 + 261 | **add 203** | `GameModePackets.cpp:18837` launches `EF_GUMGANG` (203); `EffectTable` names 203 *"Fury (Visual Effect)"* (the skill is Fury); `super1..5.bmp` present in the exe |
| 364 `HW_SOULDRAIN` | 378 + 379 | 217 `EF_ENERGYDRAIN` | **217** | `EffectTable`: 217 = *"EF_ENERGYDRAIN (Wizard Soul Drain)"*; its implementation renders `이팩트\particle1` (same asset as 378); `CondaRO.exe` has the EUC-KR `이팩트` (0x6C8960) and `particle1.spr` (0x71DD5F) |
| 374 `PF_SOULCHANGE` | 384 + 385 + 407 | 384 + 385 | **add 407** | `GameModePackets.cpp:19078-19079` launches `EF_SOULCHANGE` on caster and target; the name matches the skill and its only asset is the `.str` `사람효과`, present once in `CondaRO.exe` (EUC-KR, 0x71D858) |
| 417 `TK_TURNKICK` | 429 `EF_HITLINE4` + 466 `EF_SPINEDBODY2` | 414 `EF_SPINEDBODY` | **render 429** | `JobInheritance.cpp:2440-2441` launches `EF_SPINEDBODY2` + `EF_HITLINE4` on the target; `EF_HITLINE4 = 429` is in the 2019 `effectid.lub`; the sibling `TK_DOWNKICK` (415) already renders the equivalent `EF_HITLINE6` `white02` layer. 414/466 are the same (versioned) sprite spin, which draws no texture |
| 419 `TK_COUNTER` | 415 + 430 | — (symbolic) | **render 430** | `JobInheritance.cpp:3176-3177` launches `EF_KICKEDBODY` + `EF_HITLINE5`; `EF_HITLINE5 = 430` is in the 2019 `effectid.lub`; the tuned `new_counter_slash` `.str` layers are kept |
| 431/432/433 `SG_*_COMFORT` | 488 + 543 | 441 `EF_BLUECASTING` | **441** | `EffectTable` names 441 *"Blue cast aura (Comfort skills, Star Emperor skills)"*; the 2019 table maps all three Comfort skills to 441; its `ring_blue` cylinder is already rendered by the committed rows. The 2026 `EF_HATED (543)` pok1/pok3 additions are 2026-only |
| 434 `SG_HATE` | 543 `EF_HATED` | 487 `EF_BLACKDEVIL` (ground) | **543** | `GameModePackets.cpp:19222` launches `EF_HATED` on the target and the effect name matches `SG_HATE`; `EF_BLACKDEVIL` has no name relation to Hate; `pok1.tga`/`pok3.tga` present in the exe (0x7195DF/0x7195EF) |
| 457 `SL_ASSASIN` | 424 + 503 | — (symbolic) | **render 503** | `GameModePackets.cpp:19433-19437` groups every SL_* link buff on `EF_SOULLINK` + `EF_ASURABODY`; the 2019 table itself maps the siblings `SL_BLACKSMITH`/`SL_SOULLINKER`/`SL_HIGH` to `[424, 503]`; `soul_i..u` are unique to `EF_SOULLINK` and present in the exe |
| 459 `BS_ADRENALINE2` | 98 `EF_HASTEUP` | — | **98** | `GameModePackets.cpp:18854` groups `BS_ADRENALINE`/`BS_ADRENALINE2` on `EF_HASTEUP`; the 2019 table maps `BS_ADRENALINE` to the same 98 and `EffectTable` names 98 *"Adrenaline Rush"* |
| 460 `SL_HUNTER` | 424 + 503 | — (symbolic) | **render 503** | same evidence as `SL_ASSASIN` |
| 468 `SL_STUN` | 429 + 555 | 555 `EF_STIN3` | **render 429** | `JobInheritance.cpp:2461-2466` launches `EF_STIN3` on the source and `EF_HITLINE4` on the target; `EF_HITLINE4 = 429` is in the 2019 `effectid.lub`; `EffectTable` names 555 *"Estun"* (the skill) |

The songs (306-313, 319-322, 327-330) and `PR_TURNUNDEAD` / `AS_ENCHANTPOISON` /
`AS_SPLASHER` were already resolved this way before this note (audit section 5).

## Data changes

* `tools/data/rodecomp_skill_facts.json` - 11 new/updated rows (268, 270, 364, 374,
  417, 419, 434, 457, 459, 460, 468); each row carries its evidence string.
* `tools/data/skill_effects_rodecomp.ron` - regenerated (135 skills / 212 layers).
* `ro-next/archive/data/client/skill_effects.ron` - regenerated (524 phases /
  793 layers). Only layers are added or replaced by the official implementation;
  the 364 row's legacy `pok3` projectile approximation is superseded by the
  effect's real asset (`이팩트\particle1`), matching how existing overlay rows
  supersede legacy primitives.
* `tools/data/rodecomp_effect_coverage.json` - the version-correct `used_effect_ids`/
  `used_assets` for 268 (254), 364 (217), 431-433 (441).

Coverage (`./tools/audit_rodecomp_coverage.py`): complete **283** (was 269),
partial **0** (was 11), uncovered **5** (was 8), flag_only 12, no_effect 157.
The 5 remaining uncovered skills are deliberately unchanged (see below).

## Resolved in 0.2.149

| skill | decision | implementation |
| --- | --- | --- |
| 428/429/430 `SG_*_WARM` | **2019 id 488 `EF_FLOWERCAST`** (2019 table, sound `T_안락한마법`; the 2026 ids are 2026-only) | ported `EF_FLOWERCAST` 488 + primitive 108 (`PP_FLOWERCAST`, `PrimFlowerCast`) and mapped all three skills to it |
| 487 `CG_LONGINGFREEDOM` | **2019 id 500 `EF_CHEMICALBODY`** (2019 table) | mapped to the already ported `ChemicalBody`; its blue body tint/blend is rendered by the flag path |
| 304 `BD_ADAPTATION` | **no 2026 dance body**: the 2019 table has no entry and `EF_DANCE2` does not match a cast-speed self-buff; keep the small 2019-era cast flash of `skill_effects.ron` | dropped the `EF_DANCE2` mapping (`CURATED_REMOVED_LANES` in `gen_ported_skill_map.py`) |

`TK_HIGHJUMP` (426), `SL_KAUPE` (464) and the other `flag_only` skills remain
sprite-level effects (section 4.4), not an id-drift problem; they are covered by
the body-flag renderer now.

## Round 2: Classic Plus `SkillEffect.js` identity audit

Source of truth for this round is the RO Classic Plus client's 2019-era
`SkillEffect.js` / `EffectTable.js` tables (the same tables
`tools/data/windows_client_skill_effects.json` is extracted from), with the
implementation for the chosen id taken from the decompiled client
(`rodecomp`) when the 2019-era row has no layers of its own. Effect names come
from `rodecomp/Source/Contents/Effects/Core/EffectTypes.h`; the 2026 launch
sites below are `GameModePackets.cpp` / `JobInheritance.cpp` /
`SkillActionInfo.cpp`.

### Mapped to the 2019 id (ported body exists)

| skill | 2019 field -> id | was | implementation |
| --- | --- | --- | --- |
| 21 `MG_THUNDERSTORM` | `groundEffectIdByLevel` -> `EF_THUNDERSTORM` 30 | `Hit` lane (phase-fallback: `groundEffectIdByLevel` is not a `FIELD_PHASE` key) | curated `Ground` lane; the bogus "storm on every hit" lane is gone |
| 136 `AS_SONICBLOW` | `effectId` -> `EF_SONICBLOW2` 143 | `EF_SONICBLOW` 121 (wrong field: 121 is `effectIdOnCaster`) | ported `EF_SONICBLOW2` (`.str` clip player, `SonicBlow.str`); the companion `hitEffectId` `EF_SONICBLOWHIT` 122 stays on `Hit` |
| 137 `AS_GRIMTOOTH` | `releaseEffectId` -> `EF_GRIMTOOTH` 123, `hitEffectId` -> `EF_GRIMTOOTHATK` 132 | `Hit` -> `EF_GRIMTOOTH` 123 | `Release` -> ported `Grimtooth` (travels from the caster), `Hit` -> ported `Grimtoothatk` |
| 266 `MO_INVESTIGATE` | `effectId` -> `EF_CHIMTO` 267 | `EF_TEIHIT2` 264 (companion body) | ported `EF_CHIMTO` (`JobInheritance.cpp:2232-2245` launches both; the named body is primary) |
| 375 `PF_SOULBURN` | `effectId` -> `EF_SOULBURN` 406 | `EF_MAGICCRASHER` 380 (companion body) | ported `EF_SOULBURN` (`GameModePackets.cpp:19082-19090` launches both) |
| 462 `SL_KAIZEL` | `effectId` -> `EF_KAIZEL` 590 | `EF_HATED` 543 (coverage listed `[543, 590]`, generator took the first) | ported `EF_KAIZEL` (`GameModePackets.cpp:19237-19243` launches both) |

### Expressed through the committed descriptor row (id not ported)

* **80 `WZ_FIREPILLAR`**: the 2019 `effectId` is `EF_FIREPILLAR` 96 (not
  ported). The committed `Success` descriptor row is exactly that effect's 2019
  layers (`firepillar.str` + `effect\wizard_fire_pillar_a.wav`,
  `EffectTable.js:3377-3386`), so the wrong `EF_FIREPILLARBOMB` 97 mapping on
  `Success` is dropped. `Hit` keeps `EF_FIREPILLARBOMB` 97, which is the 2019
  `hitEffectId`.
* **141 `AS_SPLASHER`**: the 2019 `effectId` is `EF_SPLASHER` 129 (not ported).
  The committed `Success` descriptor row is that effect's 2019 layers
  (`venomsplasher.str` + `effect\assasin_venomsplasher.wav`,
  `EffectTable.js:3758-3763`), so the wrong `EF_ENCHANTPOISON` 125 mapping is
  dropped. This supersedes the `AS_SPLASHER -> EF_ENCHANTPOISON (125)` line
  of `docs/skills/rodecomp-skill-status-aura-audit.md` section 5.
* **468 `SL_STUN`**: the 2019 `effectId` is `[EF_STIN3 (555), 'ef_sl_stun']`.
  `EF_STIN3`'s 2019 row is WAV-only; the visible body is the custom
  `ef_sl_stun` STR (`stun.str`, `EffectTable.js:23440-23448`), which the
  committed descriptor row already carries. The mapped `EF_HITLINE4` 429 body
  suppressed it (2026 `JobInheritance.cpp:2460-2466` launches it on the
  *target*, not the caster), so that mapping is dropped. This supersedes the
  "render 429" single-id compromise in the table above.

### Lane correction

* **496/497/498 `AM_TWILIGHT1/2/3`**: the 2019 `SkillEffect.js` values
  497/498/499 are `EF_SLIM`/`EF_SLIM2`/`EF_SLIM3` in that same client's
  `EffectConst.js` and their `EffectTable` rows are the commented-out
  `EF_TWILIGHT1..3` placeholders (`EffectTable.js:11662-11664`), so they are a
  roBrowser transcription bug, not the effect ids. The 2019 client plays the
  trio from `CSession::GetSkillActionInfo`'s **cast-begin** `effectId`
  (`EF_TWILIGHT1/2/3` 573/574/575, `SkillActionInfo.cpp:430-440`, body
  `ScatterItemIcons` `RagEffect.cpp:21297-21310`). The ids stay; the lane moves
  `Success` -> `Cast`, which also removes the double visual (cast descriptor
  item-icons *and* the ported body on success).

### Confirmed unchanged

| skill | 2019 id | kept | why |
| --- | --- | --- | --- |
| 138 `AS_ENCHANTPOISON` | `EF_PATTACK` 20 | `EF_ENCHANTPOISON` 125 | 20 is not a registered `EffectId`, and the 2026 client groups 20/125 on the same `PoisonAttack` body (`RagEffect.cpp:23830-23832`); the ported 125 body is that visual |
| 464 `SL_KAUPE` | `EF_SMA_READY` 546 | `EF_BLUEBODY` 542 | 546 has no 2019 `EffectTable` row at all (nothing to port); the 2019 client draws the blue body tint and the `flag_only` path owns it (section 4.4) |
| 1005 `RG_CLOSECONFINE` | `EF_NPC_STOP2` 604 | `EF_QUAKEBODY4` 602 | 604 is not ported; 602 is the official switch's body (`GameModePackets.cpp:19554-19558`) |
| 271 `MO_EXTREMITYFIST` | `beginCastEffectId` `EF_BEGINSPELL` 12 | `EF_BEGINASURA` 328 | 12 is not ported and is the generic `beginspell`; `GetSkillActionInfo` gives the level-scaled `EF_BEGINASURA` (`SkillActionInfo.cpp:123-125`) |
| 366 `HW_MAGICPOWER` | `beginCastEffectId` `EF_BASH` 16 | `EF_LIGHTBLADE` 382 | 16 is not ported; the official switch launches `EF_LIGHTBLADE` (`GameModePackets.cpp:19058`) |
| 371 `CH_TIGERFIST` | `effectId` `EF_BASH3D2` 377 | `EF_GUMGANG3` 263 | 377 is not ported; 263 is the other body of the same switch (`RenderObject.cpp:5849-5856`) |
| 411 `TK_RUN` | `effectId` `EF_STOPRUN` 443 | `EF_RUN` 442 | 443 is the *stop* body; the 2019 client launches `EF_RUN` at cast start (`GameModePackets.cpp:19156-19162`), already curated |
| 476/504/505/513 | `EF_RG_COIN2`/`EF_MADNESS_BLUE`/`EF_MADNESS_RED`/`EF_RG_COIN3` | same | already the mapped ids at HEAD; the audit diff was against the raw coverage list, not the generated map. Pinned in `CURATED_SKILL_EFFECTS` so a coverage regeneration cannot regress them |
| 488/538/1016 | `EF_BOTTOM_HERMODE` 517 / `EF_BOTTOM_SUITON` 620 / `EF_GI_EXPLOSION` 514 | same | already correct in the generated map |
| 251 `CR_SHIELDBOOMERANG` | `effectId` 249 | `EF_SHIELDBOOMERANG` 249 | already mapped (`Success`, target) at HEAD with the release projectile descriptor row |

### Coverage gaps (CP plays an effect, RO-Next spawns nothing)

* **117 `HT_ANKLESNARE`**: the 2019 table references the named effect
  `ef_anklesnare`, which that client's own `EffectTable` does not define; the
  visual is the trap **unit** model (`외부소품\트랩01.rsm`,
  `Skill.cpp:136/599`). Left to the skill-unit work.
* **118 `HT_SHOCKWAVE`**: `EF_SHOCKWAVE` 145 is not ported; the 2019 client
  launches it on the trap unit (`Skill.cpp:626-631`) and CP's `shockwave.spr`
  is not in the archives (only `shockwave.str` is). Left to the skill-unit
  work.
* **404 `PF_FOGWALL`**: the official visual is the unit body
  `EF_BOTTOM_FOGWALL` 405 (`MsgEffect.cpp:647-654`), not ported. Added a
  `Ground` descriptor approximation from the 2019 named `405_ground` FUNC
  (grey fog tile + `data\texture\effect\lens_w.bmp`,
  `EffectTable.js:9315-9327`) in `tools/data/skill_effects_overrides.ron`.
* **500 `GS_GLITTERING`**, **1001 `KN_CHARGEATK`**, **1013 `BS_GREED`**: the
  2019 rows are sound-only / empty (`gunslinger_coin`, `white_pulse` +
  `enemy_hit_normal1`, `ef_greed_sound`), handled by the sounds stream and the
  hit-feedback system. No stale mapping exists.
