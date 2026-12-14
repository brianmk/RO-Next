# Classic Plus UI port

Port of the **RO Classic Plus** (roBrowser 2.0 / Electron) custom interface into
RO-Next's retained-mode UI. The official classic RO skin already exists in
RO-Next (`classic` theme); this port adds the *custom* layer on top: the dark
slate/gold design language and the screens the source client built for its
server.

Source data for the visual language: the Classic Plus client's own CSS
(`--ro-bg: #1a1f28`, `--ro-accent: #8ec5ff`, gold `#e8b64c`, hairline blue
borders, squared/compact geometry).

## Status

| Slice | What | Status |
| --- | --- | --- |
| 1 | `classic_plus` built-in theme (design tokens + window/button/text/chat/party/overview/item-card styling) | done |
| 2 | **Hunting Guide** window, data derived from RO-Next's own monster/spawn data | done |
| 3 | **Wardrobe** catalogue + inspector (search, sprite paths, no thumbnails yet) | done (thumbnails/tabs are follow-up) |
| 4 | **Party menu** compact header (name, n/12, EXP rule) + red HP bar | done |
| 5 | **Guild menu** sidebar tabs (Overview/Members/Ranks/Skills/Notice) | done |
| 6 | **Character Overview** action row regrouped into two compact rows | done |
| 7 | **Aura picker** (local styles one-click + 26 server styles catalogue) | done |
| 8 | ~~Exact-UI prototype board~~ (removed; the live windows below replace it) | removed |
| 9 | **Exact live windows**: Stats, Party, Guild, Skill tree repainted from the source | done |
| 10 | **Quest menu** ported from `QuestV1`, guild emblem texture, in-game capture | done |

## Verification

Every slice is checked with `cargo check -p ro-next`; the port's unit tests run
with:

```sh
cargo test -p ro-next --lib roster_header
cargo test -p ro-next --lib guild_tabs
cargo test -p ro-next --lib hunt_guide
cargo test -p ro-next --lib wardrobe
cargo test -p ro-next --lib accessory_symbol
cargo test -p ro-next --lib classic_plus
cargo test -p ro-next --lib theme::tokens
```

Current state: 25 tests passing (2 roster header, 1 guild tabs, 7 hunt guide,
6 wardrobe, 1 accessory symbol, 1 classic_plus theme, 6 design tokens,
2 aura catalogue).
Rendering is still verified by hand: the golden-screenshot harness needs a test
account on the live server.

## How to use slice 1

1. Start the client and open **Interface Settings**.
2. Set **In-game theme** (and, if wanted, **Menu theme**) to `classic_plus`.
3. In game, open the **Hunt Guide** from the character overview's action row
   (next to “Monster DB”). Search by map or monster; click a ground to plot the
   route on the minimap; the “View” button switches between *Best now* and
   *All grounds*.

The theme is a built-in preset (like `classic`), so it needs no file on disk and
survives profile changes. Existing `default`/`classic` themes are untouched.

## Slice 1 — design tokens

`DesignTokens::classic_plus()` (`state/theme/tokens.rs`) maps the source
palette onto RO-Next's semantic tokens:

| Classic Plus | RO-Next token |
| --- | --- |
| `--ro-bg: #1a1f28` | `surface_base #171d27` |
| surface `#29303e` / `#2d3544` | `surface_raised #1f2530`, `state_hover #2d3544` |
| border `rgba(120,165,220,.22)` | `border rgba(120,165,220,70)` |
| text `#f4f6fa`, muted `#b4bdd0` | `text_primary`, `text_secondary` |
| accent `#8ec5ff` | `text_accent`, `focus_ring`, `state_info` |
| gold `#e8b64c` | `text_value`, `state_warning`, `state_favorite`, slot fill border |
| red `#f08088` / green `#7fd6a4` | `state_danger` / `state_success` |
| radius 10/6px in the source | 2/4/6px tokens (squared feel) |

`InterfaceTheme::default_classic_plus()` (`state/theme/interface.rs`) applies
them to the window frame (flat panel, no 9-slice), buttons, text, text boxes,
tooltips, chat overlay, item cards, party roster and the character-overview
bars. `skin` stays empty on purpose: the source UI is painted flat, not built
from the official RO interface textures.

The theme is registered as `CLASSIC_PLUS_THEME_NAME` and listed for both the
menu and in-game theme dropdowns (`settings/interface.rs`).

## Slice 3 — Wardrobe

Files:

* `world/library/accessory_symbol.rs` — `ACCESSORY_IDs` from `accessoryid.lub`
  (view id -> `ACCESSORY_*` constant), so the catalogue has readable labels.
* `world/library/wardrobe.rs` — `WardrobeEntry` model, label prettifying,
  search filter, and `Library::wardrobe_entries()` built from `accname.lub`,
  `accessoryid.lub` and the `jobs.ron` headgear path template. Unit-tested.
* `state/wardrobe.rs` — search text + selected view id.
* `interface/windows/wardrobe.rs` — two-pane window: catalogue on the left,
  inspector (view id, symbol, resource name, male/female sprite paths) on the
  right.
* Wiring: `WindowClass::Wardrobe`, `InputEvent::ToggleWardrobeWindow` /
  `SelectWardrobeView`, handlers, a “Wardrobe” button in the character
  overview.

Verified: `cargo check -p ro-next` and 7 wardrobe tests (`cargo test -p ro-next
--lib wardrobe`, `... --lib accessory_symbol`).

Data comes from the client archives, not the source server's
`wardrobe.json`/`wardrobe_items.json`; obtainability, loyalty stock and the
costume batch are server data and are not shown. Sprite thumbnails need an
off-screen ACT/SPR preview and are the next step for this window.

## Slice 2 — Hunting Guide

Files:

* `world/library/hunt_guide.rs` — pure aggregation: group monsters by map,
  compute the level band, fit score (`1.0` inside the band, linear falloff over
  40 levels), search matching and ordering. Covered by unit tests.
* `state/hunt_guide.rs` — query text + sort order (`BestNow` / `ByMap`).
* `interface/windows/hunt_guide.rs` — the window: header, search box, view
  toggle, ranked ground rows; clicking a row queues
  `InputEvent::NavigateToDestination`, so the existing minimap route drawing
  does the work.
* Wiring: `WindowClass::HuntGuide`, `InputEvent::ToggleHuntGuideWindow` /
  `ToggleHuntGuideSort`, the input handlers, and a “Hunt Guide” button in the
  character overview.

Why there is no `huntguide.json`: the source server ships one, but RO-Next's
`navi_mob` navigation table already stores every monster's level and all spawn
maps. The guide is derived at window-open time, so it follows the server's GRF
data instead of a frozen file.

## Known limitations (prototype)

* The source client's three tabs (“Right now”, “All grounds”, “Class notes”)
  are collapsed into one list plus the view toggle; the “class notes” content is
  server-authored text and is not ported.
* Ground rows show the map resource name, not the display name. `MapNames`
  already has the display names and can be wired in.
* Player level is sampled when the window opens; level-ups while it is open do
  not re-rank (re-open to refresh). A live path can be added like the
  character overview's.
* Theme coverage is limited by the token migration: windows that still use
  hardcoded colors keep their old look until they are migrated (tracked by
  `scripts/ui-token-budget.sh`).

## Slice 4 — Party

The source client's party UI is a compact card: party name, occupancy, EXP rule
and one row per member with a red HP bar. The RO-Next party window already had
the roster and the LFG board; this slice adopts the header and the bar colour:

* `interface/windows/party.rs` — the roster title is now
  `Party: <name>   <n>/12   EXP: each take|even share`, built from the party
  state (`experience_option`), and the rows use the party health token.
* `state/theme/tokens.rs` — the Classic Plus theme's `party_health_fill` is the
  source's red (`#d0463f`) instead of the classic green. Other themes keep
  their colours.

## Slice 5 — Guild

The source guild window is a sidebar of sections, not one long column. The
RO-Next guild window is now organized the same way:

* `state/guild.rs` — new `GuildTab` (Overview, Members, Ranks, Skills, Notice)
  stored in `Guild` and reset with it; `select_tab()` and the tab labels are
  unit-tested.
* `interface/windows/guild.rs` — a tab strip at the top; each section is a
  fragment shown by a `tab_is(...)` selector. Emblem, master/header, notice
  preview, alliances and guild creation live in Overview; invites/expels/leave
  in Members; the position list in Ranks; the guild skills and refresh action
  in Skills; the notice editor in Notice. The status line stays visible in
  every tab.
* `InputEvent::SetGuildTab` + handler + routing.

## Slice 6 — Character Overview

The overview's action buttons had grown to five in one row (Guild, Party,
Monster DB, Hunt Guide, Wardrobe), which the source client's compact HUD never
does. They are now a two-row grid: guild/party on the first row, the three
browser windows (Monster DB, Hunt Guide, Wardrobe) on the second. The bars and
labels already come from the Classic Plus tokens after the theme slice.

## Slice 7 — Aura picker

The aura system was already present in RO-Next (26 premade server styles plus
the local level-99 styles), but there was no UI for it beyond a settings
dropdown and the `/aura` chat command. The new window makes it first-class:

* `interface/windows/aura.rs` — local styles (Auto, Off, Cyan, Violet, Blue,
  Gold, Green) as one-click buttons with the active one bracketed, plus a
  read-only catalogue of the 26 premade server styles with their ring asset
  paths. The catalogue explains that server styles are assigned per character
  and cannot be forced locally.
* `WindowClass::Aura`, `InputEvent::ToggleAuraWindow` / `SetAuraStyle`,
  handlers, and an “Auras” button in the character overview's second action
  row.
* Setting a local style goes through the existing `Client::set_aura_style`,
  so it persists in the interface settings exactly like `/aura <style>`.
* `/aura` without an argument now opens the picker window in addition to
  listing the style names in chat; `/aura <style>` still sets directly.

Tests cover the premade catalogue (all 26 ids/names/paths) and the local style
labels.

## Next slices

1. Wardrobe thumbnails + tabs: render ACT/SPR previews into the inspector and
   add the garment/monster/NPC tabs of the source window.
2. Party/Guild menus: move the roster/emblem layouts onto the token set and
   Classic Plus spacing; add the compact party pop-out.
3. Character Overview: replace the remaining hardcoded colors and re-shape the
   action row/HUD to the Classic Plus compact layout.
4. Aura parity: compare the 26 premade `ro_next/auras` styles against the
   source pack, add any missing styles and a dedicated aura picker window
   (currently the style is chosen in Interface Settings).

## Exact live windows (2026-12-13)

The four windows requested after the prototype are now painted copies of their
source screens, wired to live state:

* **Stats** — `WinStatsCustom`, 700 px, six attributes with working `+`,
  combat column, Details toggle and pending bar.
* **Party** — `PartyFriendsCustom`, 320 px, rosters with red HP, Friends/Party
  tabs, chips, inline create/invite fields.
* **Guild** — `Guild`, 860 × 500, sidebar of five sections, members/ranks/
  skills/notice from `state::guild`.
* **Skill tree** — `SkillListV2`, 620 px, tier tabs, 7-column cell grid,
  list view and `+` distribution.
* **Quest menu** — `QuestV1`, 520 px, Active/Inactive/All filters, objective
  rows with progress bars.

Implementation notes, deviations and screenshots:
`docs/client/classic-plus-exact-windows.md`.

## Prototype board removed (2026-12-13)

The earlier mock design board (`classic_plus_prototype.rs`, opened with
`RO_CLASSIC_PROTO=1`) was a fidelity preview painted with sample data. It has
been deleted: the real windows above replace the live game windows and are
what ships. Launch the client normally — no environment variable is needed.
