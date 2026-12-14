# Exact Classic Plus windows — implementation

Status (2026-12-13):

| Window | Source | Size | State |
|---|---|---|---|
| Stats | `WinStatsCustom` | 700 px | rebuilt, screenshot-verified |
| Party | `PartyFriendsCustom` | 320 px | rebuilt, screenshot-verified |
| Guild | `Guild` | 860 × 500 | rebuilt, all five tabs screenshot-verified |
| Skill tree | `SkillListV2` | 620 px | rebuilt, grid/list/tabs screenshot-verified |
| Quest menu | `QuestV1` | 520 px | ported, filters screenshot-verified |

Verified with `cargo check -p ro-next`, a debug build and screenshots captured
under Xvfb at 1280 × 720, interface scale 1.0. The golden harness logs in and
captures every rebuilt window in-game: its test character stands on the legacy
training ground `new_3-1`, which `resolve_map_alias` maps to `new_zone01` (the
archives only ship the four `new_zoneNN` maps while `mapnametable.txt` lists
all 20 `new_<corridor>-<room>` names).

Keybinds added for the capture: `Alt+A` stats, `Alt+S` skill tree, `Alt+P`
party, `Alt+G` guild, `Alt+J` quests (`Alt+Q` stays equipment). The test
character is not in a party or guild and has no quests, so those in-game shots
show the empty states; the guild emblem is exercised with a real archive
texture through `RO_GUILD_DEMO` (no guilded test character is available).

Four RO-Next windows are to be rebuilt as exact copies of the RO Classic Plus
screens recovered in `roclassic-decomp/src/components/`. They replace the live
windows, so each one keeps its input handling (stat-up, skill-up, party
actions, guild tabs).

Source of truth: `roclassic-decomp/src/components/<Name>/template.html` and
`style.css`. Values below are from those files; open the CSS for the full
detail (paddings, row heights, colours).

## 1. Stats — `WinStatsCustom` (700 px wide, auto height)

Structure:

* titlebar: `Status`, `Points <n>`, `Details` toggle, close.
* body, two columns:
  * attributes: head (`Attribute / Total / Cost`), six rows
    (Str/Agi/Vit/Int/Dex/Luk) with base, bonus and cost plus a `+` button,
    a hexagon "spread" chart of the six attributes, pending bar with
    `Reset` / `Save`.
  * combat panel: groups of summary rows (Atk, Matk, Hit, Crit, Range / Def,
    Mdef, Flee, Aspd, Speed), a "preview of unsaved points" note and a
    `Open in rocalc` button.

Live data (`ClientState` → `Player`): `strength/agility/...`,
`bonus_*`, `*_stat_points_cost`, `stat_points`, `attack`, `magic_attack_min/max`,
`hit`, `critical`, `attack_range`, `defense`, `magic_defense`, `flee`,
`perfect_dodge`, `attack_speed`, `movement_speed`.

Interactions: `InputEvent::StatUp` per row (`StatUpType::<Stat> { amount: 1 }`),
the `+` disabled when `stat_points < cost` or cost is 0. Pending-points
save/reset needs a client-side pending buffer (new state) or a status packet
per point; until that exists the `+` keeps its current direct-stat-up path.

Approximations: the SVG radar chart becomes six axis lines plus a filled
hexagon drawn with `add_rectangle`/custom instructions; the chevron/close icons
become painted glyphs.

## 2. Skill tree — `SkillListV2` (620 px wide, fit content)

Structure:

* titlebar: `Skill Tree`, `Hover tips` switch, list-view toggle, close.
* panel with a `+` level-up button and per-tier mini tabs
  (Novice / 2nd / 3rd …), each tab a table of skill rows: icon, name,
  level `x/y`, next-level cost; list view is the flat alternative.

Live data: `state::skill_tree` (learned levels, available points, job tier,
skill table rows). Existing `interface/windows/skill_tree/` already builds the
tab structure from the job; keep its data layer, replace the rendering.

Interactions: skill-up (existing `InputEvent` path), tab switch (existing
state), hover tips (tooltip on the row).

Approximations: skill icons are existing textures, not source sprite-sheet
crops; the `≡`/close icons are painted glyphs.

## 3. Party — `PartyFriendsCustom` (320 px wide, auto height)

Structure:

* titlebar: `Party <name>`, `<n>/12 members`, `Lock`, close.
* tabs `Friends | Party`, option chips `EXP: …  Loot: …  Split: …`.
* member cards: name, level, job, red HP bar with `hp / max`, one dashed
  `open slot` placeholder, right-click menu on a member.
* actions: `Create party` / `Invite`, `Leave`, `Party setup`, `Frame settings`.

Live data: `state::party` (name, members, leader/offline/dead, HP, EXP option,
item option), `state::party_booking` for the LFG board.

Interactions: existing party actions; the friends tab needs the friend list
(`state::friend_list`), which the current window does not render — the source
window is shared between friends and party, so the rebuild includes both.

Approximations: class icons come from the existing class-icon loader rather
than the source's inline SVG; the dashed open slot is a flat rounded outline.

## 4. Guild — `Guild` (860 × 500)

Structure:

* titlebar: `Guild`, guild name subtitle, close.
* sidebar: Overview / Members / Ranks / Skills / Notice with icons.
* content per tab; footer with `Leave guild` / `Guild settings` and the
  member count.

Live data: `state::guild` (`GuildTab`, name, level, members, positions,
alliances, experience, notice, skills).

Interactions: existing tab switching (`GuildTab`), member right-click menu,
alliance actions.

Approximations: sidebar icons are painted glyphs; the emblem image uses the
existing emblem texture path.

## Progress

### Stats — rebuilt (prototype verified)

`interface/windows/stats.rs` is now a painted 700 × 500 copy of
`WinStatsCustom`: source palette (#1a1f28 / #1f2530 / #8ec5ff / #e8b64c),
titlebar with Points / Details / close, six attribute rows with total, cost and
`+`, the pending bar with Reset / Save, and the combat column with the ten
summary rows and the rocalc button. The `+` keeps `InputEvent::StatUp` and is
disabled when the points are short or the stat is at its cap; Details hides the
combat column **and shrinks the window** from 700 px to 420 px (re-opened at the
same screen position through `InputEvent::SetStatsDetails`, because the window
size is fixed when it is created); close queues `CloseTopWindow`.

The panel tolerates a missing player so it can be previewed on the login screen:

```sh
RO_STATS_DEMO=1 RO_NEXT_UI_SCALE=1.0 cargo run -p ro-next --release
```

Screenshot: `docs/client/images/classic-plus-exact/stats.png`.

Verified in-game: Details collapses 700 → 420 px and expands back to 700 px
without moving the window (tested at the same position, x=290, before and
after), and the character values are the live ones. The login-screen demo can
render the window but cannot toggle Details, because the toggle re-opens the
window through the in-game window handler. Painted
sub-controls use `painter::hovered` (a `dont_mark` check) for every button and
one final `painter::consume_hover` for the click-handler registration — the
layout lets only the first marked hover check win, so testing several
sub-areas first would otherwise disable the handler.

Approximations in this slice: the SVG radar chart is six labelled dots (no
line/polygon primitive), Save / Reset are painted disabled until a
pending-points buffer exists, and "Open in rocalc" is painted only. In-game
capture with real values is blocked by the golden-harness test character
standing on `new_ 3-1`, a map missing from the archives used by the harness;
the login-screen demo verifies the same paint path with zeroed values.

### Party — rebuilt (prototype verified)

`interface/windows/party.rs` now paints `PartyFriendsCustom` at its 320 px
width: titlebar (`Party <name>`, n/12 members, Lock, close), Friends / Party
tabs, the EXP / Loot / Split chips, member cards with the red HP bar and
`hp / max`, an open slot, and the Leave / Party setup actions. The height is
computed from the member count (42 px per card) instead of a fixed box. The
Friends tab lists `state.friend_list` with the online dots from
`friend_online`.

The source's create/invite prompt is replaced by an inline field with real
text input (element focus + `InputHandler`), so `CreateParty` / `InviteToParty`
still send the typed name. Verified under Xvfb: rendering, tab switching and
the Lock toggle; typing into the field and closing are in-game paths (the
login-screen demo has no player, so the toggle-event close is a no-op there).

Deviation: the party-booking (LFG) board that the old window rendered is not
part of the source screen and is no longer drawn. The booking events and
packets remain in the client; the board needs a new home (party settings or a
separate window).

Screenshots: `docs/client/images/classic-plus-exact/party.png` and
`party-friends.png`.

### Guild — rebuilt (prototype verified)

`interface/windows/guild_window.rs` paints the source `Guild` screen at
860 × 500: titlebar (`Guild`, guild name, close), a 148 px sidebar with the
five sections (Overview, Members, Ranks, Skills, Notice), per-tab content and a
footer hint line.

* Overview: emblem letter fallback, name / level / master, member + online +
  average-level chips, Territory / Guild EXP / Tax points cards, Allies and
  Enemies lists.
* Members: rank names resolved through the positions, job names through
  `state::guild::job_name`, contribution with thousands separators.
* Ranks: permission columns from the `GUILD_PERMISSION_*` bits and the tax
  percentage.
* Skills: skill points, skill rows with level and SP cost.
* Notice: subject and wrapped message.

Tab clicks write `guild.tab` back to the client state, so the last section
survives closing and reopening. Close queues `ToggleGuildWindow` (in-game only,
like the Party window). The old macro guild window remains in `guild.rs` for its
helpers and tests, but the exported `GuildWindow` is the painted one.

Screenshots: `docs/client/images/classic-plus-exact/guild-*.png`.

The guild emblem is drawn from the real texture (demo: a clan emblem loaded
from the archives — `guild-emblem.png`); before the download arrives the 72 px
frame stays empty (no placeholder letter). The emblem is also drawn next to the
guild name in the title bar and next to the guild name and master name in the
overview (`guild-emblem-icons.png`). Unused alliance slots are filtered out:
rAthena's `ZC_MYGUILD_BASIC_INFO` starts its length at `sizeof(struct)`, so the
tail of the fixed array arrives as uninitialized bytes, which used to render as
garbage rows in Allies/Enemies. Rows with a zero guild id, an impossible
relation or a control/UTF-8-replacement name are dropped, so the lists read
`None` for a guild without alliances (`guild-enemies-fixed.png`). Sidebar icons
are squares and the notice is read-only.

### Skill tree — rebuilt (prototype verified)

`interface/windows/skill_window.rs` paints `SkillListV2` at 620 px wide:
titlebar (`Skill Tree`, Hover tips switch, list-view toggle, close), the tier
tabs from `skill_tree().layout()`, a `+` button and the skill point count, and
the source's 80 × 112 cell grid (7 columns) with a 48 px slot, the learned
level as `x/max`, and the skill name underneath. The list-view toggle switches
to compact rows (name, `x/max`). Cells write the selection locally; `+` queues
`DistributePointsForSkill` for the selected skill.

The window height is derived from the tallest tab's row count
(`height_for_rows`), so a two-row tab and a five-row tab both fit.

Screenshots: `docs/client/images/classic-plus-exact/skill-tree.png` (grid),
`skill-tree-list.png` (list), `skill-tree-swordsman.png` (second tab).

Hovering a cell (or a list row) with **Hover tips** on — the default — draws a
tooltip over everything else: skill name, `Level x/max`, type, and SP cost and
range for learned skills. The tooltip paints on a dedicated layout layer, so
the text of the cells underneath cannot bleed through it; the switch turns the
tooltips off.

Approximations: while an icon is still loading the slot is a tinted block
derived from the skill id; the level badge sits in the slot corner.

### Quest menu — ported (prototype verified)

`interface/windows/quest_log.rs` is now a painted copy of the source `QuestV1`
menu at 520 × 380: titlebar, a left menu with **Active / Inactive / All** and
their counts, and quest cards on the right with one line per objective
(`monster current/total` and a thin progress bar). The filter is local UI
state; close queues `ToggleQuestWindow`.

The server's `ZC_QUEST_LIST` sends objective names but not quest titles, so the
card title stays `Quest #<id>` and the footer says so.

Screenshots: `docs/client/images/classic-plus-exact/quest-menu.png`,
`quest-menu-inactive.png`.

### UI deviation scan (2026-12-13)

Checked the rebuilt windows against the decompiled templates/CSS and the
in-game captures:

* Stats: the combat values were a single 10-row list; the source draws two
  bordered group cards (offense / defence) with 12 px between them — fixed.
* Guild: the emblem was a letter fallback — replaced with the real texture
  (empty frame until it loads).
* Skill tree: learned levels, tier tabs and the list view match; real skill
  sprites now render from the loaded `LearnableSkill` icons (level badge on a
  dark backing), falling back to a tinted block only while the sprite is
  loading.
* Party: inline create/invite fields replace the source's prompt dialog; the
  roster cards, chips and tabs match.
* Stats: the radar chart is now a real polygon (outer hexagon, inner ring,
  axes and the base+bonus shape, drawn with scanline spans since the renderer
  has no polygon primitive); Save / Reset stay painted disabled.

### Monster guide — rebuilt (prototype verified)

The **Hunting Guide** search is now monster-centric instead of one row per spawn
map. Rows are grouped by display name, so searching `poring` returns **one
Poring** with all 11 spawn maps, next to the genuinely different variants
(Elusive/Furious/Little/Swift Poring).

The detail pane shows the idle sprite as the render, `HP`, `EXP / JEXP`,
`ATK`, `DEF`, `MDEF`, size, race and element with level, the full map list and
the drop table with rates.

Stats and drops are exported from the server's rAthena `mob_db.yml` + SQL item
table into `archive/data/monster_stats.ron` (2555 monsters), keyed by mob id and
matched to the client navigation rows by Aegis name, because the navigation job
id is the sprite id (Poring is `19233`, the mob is `1002`). The archive file is
1.6 MB and ships with the client data.

Screenshot: `docs/client/images/classic-plus-exact/monster-guide-poring.png`.

NPCs and other non-monster navigation rows are filtered out: a monster is only
listed when the server mob database has an entry for it (`kafra` finds nothing).
Deviation: the render is the sprite's first frame (not an animated 3D pose); the
drop list shows the server rate, not per-map rate modifiers.

### Painted windows drag from their own title bar

Every rebuilt window paints its own title bar (`title_height: 0`), so the
framework's title-area drag never applied. Each window now registers the painted
title strip and queues `InputEvent::BeginWindowDrag { class }`; the interface
puts the window into `MouseMode::MovingWindow` for it. Verified in-game on the
guild window: dragged from (210,180) to (330,260) and the rectangle dump followed.

## Order of work

1. Stats (smallest data surface, most visible).
2. Party (live data already modelled; friends tab new).
3. Guild (sidebar + tabs already modelled).
4. Skill tree (largest: tables, tiers, icons).

Every window: `cargo check -p ro-next`, then launch under Xvfb at
1280 × 720 with `RO_NEXT_UI_SCALE=1.0` and theme `classic_plus`, open the
window and capture a screenshot for the doc.

## Known shared limits

* No CSS gradients or box shadows; gradient fills become flat tones and the
  soft window shadow stays the renderer's own.
* Inline SVG icons are painted with rectangles/text or replaced by existing
  textures.
* The renderer's text layouter supports one weight; "bold" is size/colour
  contrast plus a duplicated draw where needed.
