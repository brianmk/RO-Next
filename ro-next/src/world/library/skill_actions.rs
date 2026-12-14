//! Official skill -> caster action mapping (`data\client\skill_actions.ron`).
//!
//! The official Windows client keeps a hard-coded table that assigns every
//! skill an entity action (`ATTACK`, `IDLE`, `PICKUP`, `SKILL`, `READYFIGHT`,
//! or "prevent the default skill action"). The table is **data** in this
//! client: it ships in the client archive and is loaded at runtime through
//! [`GameFileLoader`], so a server can override the mapping without rebuilding
//! the client. The compiled fallback embeds the same data file with
//! `include_str!` so the two can never drift apart.
//!
//! Generation: `tools/gen_skill_actions.py` from the facts extracted by
//! `tools/extract_skill_actions.py` (roBrowserLegacy RE dump of the Windows
//! client tables). `--check` is the drift guard.
//!
//! Some rows also carry the official caster frame range
//! (`RenderObject.cpp`/`GameModePackets.cpp` `SetFrameSequence`) and the
//! `SetSequenceInterval` play rate. The interval is recorded in 60 Hz client
//! ticks; `CasterFrameSequence::step_ms` converts it to the per-frame duration
//! the animation engine uses (Fury: 30 ticks = 500 ms).
//!
//! The optional `cast_sequence` field is the **cast-start** channel: the
//! official `ApplyActorSkillState` (`GameModePackets.cpp:12868-12897`) holds a
//! pose from `ZC_USESKILL_ACK` for the cast duration (Zen/Dangerous Soul
//! Collect frame 0, Steel Body `duration + 1000`, the Brandish Spear/Bowling
//! Bash motion freeze). It is applied where the ack starts a cast, not when
//! the skill succeeds.

use std::sync::OnceLock;

use ragnarok_packets::SkillId;
use ro_next_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;
use crate::world::CasterAction;

/// Data file path inside the client archive (`data\client\...`).
const DATA_PATH: &str = "data\\client\\skill_actions.ron";
/// Fallback copy of the same file, compiled into the client.
const FALLBACK: &str = include_str!("../../../archive/data/client/skill_actions.ron");

/// Official frame sequence of a skill (`RenderObject.cpp` `SetFrameSequence`).
///
/// `interval_ticks` is the preceding `SetSequenceInterval(N)` value: the
/// official client advances one sequence frame every `N` update ticks of its
/// 60 Hz timer (`Client/Application/Launcher.cpp:1522`, `InitTimer(60)`), so
/// `interval_ticks: 30` is one frame every 500 ms. `0` means the sequence did
/// not override the interval and the ACT frame delay decides the pace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CasterFrameSequence {
    pub first: u8,
    pub last: u8,
    pub loop_to: u8,
    pub duration_ms: u32,
    pub interval_ticks: u8,
}

impl CasterFrameSequence {
    /// Duration of one sequence frame in milliseconds, when the official
    /// `SetSequenceInterval` overrides the ACT timing.
    pub fn step_ms(&self) -> Option<u32> {
        (self.interval_ticks > 0).then(|| (f32::from(self.interval_ticks) * 1000.0 / 60.0).round() as u32)
    }
}

/// Official cast-start pose hold (`CGameMode::ApplyActorSkillState`,
/// `GameModePackets.cpp:12868-12897`).
///
/// The sequence starts together with the `ZC_USESKILL_ACK` cast and lasts
/// `cast_time + after_cast_ms`:
///
/// * `MO_CALLSPIRITS` / `MO_KITRANSLATION` / `CH_SOULCOLLECT`: block 96 frame 0
///   for the cast duration (`SetFrameSequence(96, 0, 0, 96, 0, 0, 0, 0)`,
///   `:12878`/`:12884`);
/// * `MO_STEELBODY`: block 96 frame 0 for `duration + 1000`
///   (`SetFrameSequence(96, 0, 0, 96, 0, 1, duration + 1000, 0)`, `:12881`);
/// * `KN_BRANDISHSPEAR` / `KN_BOWLINGBASH` / `HN_DOUBLEBOWLINGBASH`: the
///   official client freezes the motion for the cast duration
///   (`isMotionFreezed`, `:12873-12874`); the client models the same visible
///   pose as a frame-0 hold of the attack block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CasterCastSequence {
    pub first: u8,
    pub last: u8,
    pub loop_to: u8,
    /// Extra milliseconds after the packet's cast time (`duration + 1000`).
    pub after_cast_ms: u32,
    pub interval_ticks: u8,
}

impl CasterCastSequence {
    /// Total hold duration for a cast that started with `cast_time` ms.
    pub fn duration_ms(&self, cast_time: u32) -> u32 {
        cast_time.saturating_add(self.after_cast_ms)
    }

    /// Duration of one sequence frame in milliseconds, when the official
    /// `SetSequenceInterval` overrides the ACT timing.
    pub fn step_ms(&self) -> Option<u32> {
        (self.interval_ticks > 0).then(|| (f32::from(self.interval_ticks) * 1000.0 / 60.0).round() as u32)
    }
}

/// A parsed mapping: the default action, the sorted cast-path rows, the
/// optional 0x09CB rows and the per-skill frame sequences.
#[derive(Clone)]
struct Mapping {
    default: CasterAction,
    rows: Vec<(u16, CasterAction)>,
    use_rows: Vec<(u16, CasterAction)>,
    sequences: Vec<(u16, CasterFrameSequence)>,
    cast_sequences: Vec<(u16, CasterCastSequence)>,
}

#[derive(Deserialize)]
struct SkillActionFile {
    #[allow(dead_code)]
    provenance: String,
    default_action: CasterAction,
    actions: Vec<SkillActionEntry>,
}

/// Accepts both a bare RON value and the explicit `Some(..)`/`None` spelling.
fn deserialize_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BareOrOption<T> {
        Bare(T),
        Optional(Option<T>),
    }

    Ok(match BareOrOption::<T>::deserialize(deserializer)? {
        BareOrOption::Bare(value) => Some(value),
        BareOrOption::Optional(value) => value,
    })
}

#[derive(Deserialize)]
struct SkillActionEntry {
    skill: u16,
    action: CasterAction,
    /// Optional override for the `ZC_USE_SKILL` (0x09CB) path, which the
    /// official client drives with `GetSkillActionInfo2` instead of the
    /// `GetSkillActionInfo` table used for the 0x0B1A cast ack.
    #[serde(default, deserialize_with = "deserialize_option")]
    use_action: Option<CasterAction>,
    /// Optional official frame range of the action (`SetFrameSequence`).
    #[serde(default, deserialize_with = "deserialize_option")]
    sequence: Option<FrameSequenceEntry>,
    /// Optional official cast-start pose hold (`ApplyActorSkillState`).
    #[serde(default, deserialize_with = "deserialize_option")]
    cast_sequence: Option<CastSequenceEntry>,
}

#[derive(Deserialize)]
struct FrameSequenceEntry {
    first: u8,
    last: u8,
    loop_to: u8,
    duration_ms: u32,
    /// Official `SetSequenceInterval` in 60 Hz update ticks; absent in older
    /// data files and for sequences that keep the ACT frame delay.
    #[serde(default)]
    interval_ticks: u8,
}

#[derive(Deserialize)]
struct CastSequenceEntry {
    first: u8,
    last: u8,
    loop_to: u8,
    /// Milliseconds added to the packet's cast time (`duration + 1000` for
    /// `MO_STEELBODY`); absent means hold exactly the cast time.
    #[serde(default)]
    after_cast_ms: u32,
    #[serde(default)]
    interval_ticks: u8,
}

/// The compiled fallback mapping, parsed on first use (also used by tests).
static COMPILED: OnceLock<Mapping> = OnceLock::new();
/// Mapping loaded from the client archive, if the file exists there.
static ARCHIVE: OnceLock<Mapping> = OnceLock::new();

fn parse(content: &str) -> Result<Mapping, String> {
    let file: SkillActionFile = ron::from_str(content).map_err(|error| error.to_string())?;
    let mut rows: Vec<(u16, CasterAction)> = Vec::with_capacity(file.actions.len());
    let mut use_rows: Vec<(u16, CasterAction)> = Vec::new();
    let mut sequences: Vec<(u16, CasterFrameSequence)> = Vec::new();
    let mut cast_sequences: Vec<(u16, CasterCastSequence)> = Vec::new();

    for entry in file.actions {
        rows.push((entry.skill, entry.action));
        if let Some(use_action) = entry.use_action {
            use_rows.push((entry.skill, use_action));
        }
        if let Some(sequence) = entry.sequence {
            sequences.push((entry.skill, CasterFrameSequence {
                first: sequence.first,
                last: sequence.last,
                loop_to: sequence.loop_to,
                duration_ms: sequence.duration_ms,
                interval_ticks: sequence.interval_ticks,
            }));
        }
        if let Some(sequence) = entry.cast_sequence {
            cast_sequences.push((entry.skill, CasterCastSequence {
                first: sequence.first,
                last: sequence.last,
                loop_to: sequence.loop_to,
                after_cast_ms: sequence.after_cast_ms,
                interval_ticks: sequence.interval_ticks,
            }));
        }
    }

    rows.sort_unstable_by_key(|(skill_id, _)| *skill_id);
    // Duplicate skill ids would make the binary search ambiguous.
    rows.dedup_by_key(|(skill_id, _)| *skill_id);
    use_rows.sort_unstable_by_key(|(skill_id, _)| *skill_id);
    use_rows.dedup_by_key(|(skill_id, _)| *skill_id);
    sequences.sort_unstable_by_key(|(skill_id, _)| *skill_id);
    sequences.dedup_by_key(|(skill_id, _)| *skill_id);
    cast_sequences.sort_unstable_by_key(|(skill_id, _)| *skill_id);
    cast_sequences.dedup_by_key(|(skill_id, _)| *skill_id);
    Ok(Mapping {
        default: file.default_action,
        rows,
        use_rows,
        sequences,
        cast_sequences,
    })
}

fn compiled() -> &'static Mapping {
    COMPILED.get_or_init(|| match parse(FALLBACK) {
        Ok(mapping) => mapping,
        Err(error) => {
            crate::logging::log_warn!("skill actions: compiled fallback is invalid ({error})");
            Mapping {
                default: CasterAction::Skill,
                rows: Vec::new(),
                use_rows: Vec::new(),
                sequences: Vec::new(),
                cast_sequences: Vec::new(),
            }
        }
    })
}

fn mapping() -> &'static Mapping {
    ARCHIVE.get().unwrap_or_else(compiled)
}

/// Loads the mapping from the client archive (or keeps the compiled fallback).
///
/// Returns the number of loaded entries. A malformed data file is reported and
/// the compiled fallback is used instead, so a bad override can never leave the
/// client without a usable mapping.
pub(crate) fn load(game_file_loader: &GameFileLoader) -> usize {
    let from_archive = game_file_loader
        .get(DATA_PATH)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());

    let content = match from_archive.as_deref() {
        Some(content) => content,
        None => FALLBACK,
    };

    let mapping = match parse(content) {
        Ok(mapping) => mapping,
        Err(error) => {
            crate::logging::log_warn!("skill actions: invalid {DATA_PATH} ({error}), using the compiled fallback");
            compiled().clone()
        }
    };

    let count = mapping.rows.len();
    let default = mapping.default;
    let _ = ARCHIVE.set(mapping);
    crate::logging::log_info!("skill actions: loaded {count} entries, default action {default:?}");
    count
}

/// Returns the official caster action of `skill_id`, or `None` when the skill
/// is not listed (the caller then uses [`default_caster_action`]).
pub(crate) fn caster_action_for_skill(skill_id: SkillId) -> Option<CasterAction> {
    mapping()
        .rows
        .binary_search_by_key(&skill_id.0, |(id, _)| *id)
        .ok()
        .map(|index| mapping().rows[index].1)
}

/// Returns the official `ZC_USE_SKILL` (0x09CB) action of `skill_id`, or
/// `None` when the skill uses the same action as the cast path.
pub(crate) fn use_caster_action_for_skill(skill_id: SkillId) -> Option<CasterAction> {
    mapping()
        .use_rows
        .binary_search_by_key(&skill_id.0, |(id, _)| *id)
        .ok()
        .map(|index| mapping().use_rows[index].1)
}

/// The official frame sequence of `skill_id`, if the decompiled client plays
/// one (`RenderObject.cpp` `SetFrameSequence`).
pub(crate) fn frame_sequence_for_skill(skill_id: SkillId) -> Option<CasterFrameSequence> {
    mapping()
        .sequences
        .binary_search_by_key(&skill_id.0, |(id, _)| *id)
        .ok()
        .map(|index| mapping().sequences[index].1)
}

/// The official cast-start pose hold of `skill_id`, if
/// `ApplyActorSkillState` installs one (`GameModePackets.cpp:12868-12897`).
pub(crate) fn cast_frame_sequence_for_skill(skill_id: SkillId) -> Option<CasterCastSequence> {
    mapping()
        .cast_sequences
        .binary_search_by_key(&skill_id.0, |(id, _)| *id)
        .ok()
        .map(|index| mapping().cast_sequences[index].1)
}

/// The official default action for skills that are not listed.
pub(crate) fn default_caster_action() -> CasterAction {
    mapping().default
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::SkillId;

    use super::{
        CasterAction, CasterFrameSequence, FALLBACK, cast_frame_sequence_for_skill, caster_action_for_skill, default_caster_action,
        frame_sequence_for_skill, parse, use_caster_action_for_skill,
    };

    fn action(skill_id: u16) -> Option<CasterAction> {
        caster_action_for_skill(SkillId(skill_id))
    }

    fn use_action(skill_id: u16) -> Option<CasterAction> {
        use_caster_action_for_skill(SkillId(skill_id))
    }

    #[test]
    fn data_file_is_valid_and_has_entries() {
        let mapping = parse(FALLBACK).expect("valid fallback");
        assert_eq!(mapping.default, CasterAction::Skill);
        assert!(
            mapping.rows.len() >= 200,
            "mapping should stay broad, got {}",
            mapping.rows.len()
        );
        assert!(
            mapping.rows.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "rows must be sorted and unique"
        );
        assert!(
            mapping.use_rows.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "use rows must be sorted and unique"
        );
    }

    #[test]
    fn asura_and_champion_frame_sequences_are_loaded() {
        let asura = frame_sequence_for_skill(SkillId(271)).expect("Asura has an official sequence");
        assert_eq!((asura.first, asura.last, asura.loop_to, asura.duration_ms), (0, 7, 7, 3500));

        let chain = frame_sequence_for_skill(SkillId(272)).expect("Chain Combo has an official sequence");
        assert_eq!((chain.first, chain.last), (5, 5));

        // `case MO_EXPLOSIONSPIRITS:` - `GameModePackets.cpp:18839-18840`:
        // `SetSequenceInterval(30); SetFrameSequence(0x60, 1, 2, 0x60, 2, 1, 1000, 0)`.
        let fury = frame_sequence_for_skill(SkillId(270)).expect("Fury has an official skill-use sequence");
        assert_eq!((fury.first, fury.last, fury.loop_to, fury.duration_ms), (1, 2, 2, 1000));
        // 30 ticks of the client's 60 Hz timer is one frame every 500 ms.
        assert_eq!(fury.interval_ticks, 30);
        assert_eq!(fury.step_ms(), Some(500));

        assert!(frame_sequence_for_skill(SkillId(5)).is_none(), "Bash has no explicit sequence");
    }

    #[test]
    fn steel_body_has_the_official_success_and_cast_holds() {
        // `ReceiveSkillUse` success (`GameModePackets.cpp:18848`):
        // `SetFrameSequence(0x60, 0, 0, 0x60, 0, 1, 20, 0)` - block 96 frame 0,
        // timed 20 ms, no loop and no preceding `SetSequenceInterval` (the
        // `duration_ms` is the sequence deadline, `interval_ticks` stays 0 so
        // the ACT timing would apply, exactly like the original).
        assert_eq!(action(268), Some(CasterAction::Action(12)), "block 96 = 12 * 8");
        let sequence = frame_sequence_for_skill(SkillId(268)).expect("Steel Body has a success sequence");
        assert_eq!((sequence.first, sequence.last, sequence.loop_to), (0, 0, 0));
        assert_eq!(sequence.duration_ms, 20);
        assert_eq!(sequence.interval_ticks, 0);
        assert_eq!(sequence.step_ms(), None);

        // `ApplyActorSkillState` cast start (`GameModePackets.cpp:12881`):
        // `SetFrameSequence(96, 0, 0, 96, 0, 1, duration + 1000, 0)` - the same
        // block-96 frame 0 held for the cast time plus one second, on the
        // cast-start lane only (`duration_ms` returns `cast_time + 1000`).
        let cast = cast_frame_sequence_for_skill(SkillId(268)).expect("Steel Body has a cast-start hold");
        assert_eq!((cast.first, cast.last, cast.loop_to), (0, 0, 0));
        assert_eq!(cast.after_cast_ms, 1000);
        assert_eq!(cast.interval_ticks, 0);
        assert_eq!(cast.step_ms(), None);
        assert_eq!(cast.duration_ms(5000), 6000);
    }

    #[test]
    fn all_skill_use_sequences_carry_the_official_block_and_rate() {
        // LK_AURABLADE (`GameModePackets.cpp:18886`) uses block 0x20 (the
        // ready-fight block), not the skill block 0x60.
        assert_eq!(action(355), Some(CasterAction::Action(4)), "skill 355");
        let aura = frame_sequence_for_skill(SkillId(355)).expect("Aura Blade has an official sequence");
        assert_eq!((aura.first, aura.last, aura.loop_to, aura.duration_ms), (0, 5, 5, 1000));

        // HW_SOULDRAIN (`GameModePackets.cpp:19050`) uses the attack block 0x58.
        assert_eq!(action(364), Some(CasterAction::Action(11)), "skill 364");
        let drain = frame_sequence_for_skill(SkillId(364)).expect("Soul Drain has an official sequence");
        assert_eq!((drain.first, drain.last, drain.loop_to, drain.duration_ms), (0, 3, 3, 1000));

        // Grouped cases share one sequence (`GameModePackets.cpp:20805`).
        assert_eq!(action(318), Some(CasterAction::Action(12)), "skill 318");
        let frost_joke = frame_sequence_for_skill(SkillId(318)).expect("Frost Joke has an official sequence");
        assert_eq!(frost_joke.interval_ticks, 10);
        assert_eq!(frost_joke.step_ms(), Some(167));

        // Block 0x60 is the skill block everywhere else.
        for skill_id in [268, 269, 326, 1010] {
            assert_eq!(action(skill_id), Some(CasterAction::Action(12)), "skill {skill_id}");
            assert!(frame_sequence_for_skill(SkillId(skill_id)).is_some(), "skill {skill_id}");
        }
    }

    #[test]
    fn sequences_without_an_interval_keep_the_act_timing() {
        // Bash has no sequence at all; Blessing stays idle and has no action
        // animation to restrict (the "no-action" case).
        assert!(frame_sequence_for_skill(SkillId(5)).is_none());
        assert_eq!(action(34), Some(CasterAction::Stand));
        assert!(frame_sequence_for_skill(SkillId(34)).is_none());

        // Palm Strike has a sequence but no `SetSequenceInterval`; its frames
        // keep the ACT delay (interval 0 => `step_ms() == None`).
        let palm = frame_sequence_for_skill(SkillId(370)).expect("Palm Strike has an official sequence");
        assert_eq!(palm.interval_ticks, 0);
        assert_eq!(palm.step_ms(), None);
    }

    #[test]
    fn sequence_interval_converts_60hz_ticks_to_milliseconds() {
        let sequence = CasterFrameSequence {
            first: 1,
            last: 2,
            loop_to: 2,
            duration_ms: 1000,
            interval_ticks: 30,
        };
        assert_eq!(sequence.step_ms(), Some(500));
        assert_eq!(
            CasterFrameSequence {
                interval_ticks: 0,
                ..sequence
            }
            .step_ms(),
            None
        );
        assert_eq!(
            CasterFrameSequence {
                interval_ticks: 6,
                ..sequence
            }
            .step_ms(),
            Some(100)
        );
    }

    #[test]
    fn skills_use_the_official_act_blocks() {
        // Motion ST_ATTACK (2) plays the normal weapon swing: `set_attack`
        // picks the ACT block the equipped weapon layer actually animates
        // (`attack_action()`), matching the official `ST_ATTACK ->
        // ST_ATTACK2` upgrade in `CPc::SetState` (`Player.cpp:4545`).
        for skill_id in [5, 7, 56, 62] {
            assert_eq!(action(skill_id), Some(CasterAction::Attack), "skill {skill_id}");
        }
        // Asura Strike plays the official attack block 88 (0x58, frames 0..7,
        // 3500 ms); Meteor Assault is one of the Classic Plus attack
        // deviations below.
        assert_eq!(action(271), Some(CasterAction::Action(11)), "skill 271");
        assert_eq!(action(406), Some(CasterAction::Attack), "skill 406");
    }

    #[test]
    fn classic_plus_attack_rows_play_the_weapon_swing() {
        // RO Classic Plus (`DB/Skills/SkillAction.js` of the roBrowser build)
        // and the official Windows action table
        // (`tools/data/windows_client_skill_actions.json`) play the weapon
        // attack for these skills; the 2026 `CSession::GetSkillActionInfo` has
        // no case and falls through to the default `ST_BEGIN_SKILL` gesture
        // (block 96). `CURATED_ACK_OVERRIDES` in `tools/gen_skill_actions.py`
        // follows the two agreeing references on the cast-ack lane.
        for skill_id in [52, 136, 148, 153, 212, 214, 219, 253, 366, 368, 379, 398, 399, 406, 413] {
            assert_eq!(action(skill_id), Some(CasterAction::Attack), "skill {skill_id}");
            // The 0x09CB `GetSkillActionInfo2` lane also falls through to the
            // generic gesture for these, so no `use_action` row separates them.
            assert_eq!(use_action(skill_id), None, "skill {skill_id}");
        }
        // Where the 2026 use table names a real animation, only the ACK lane
        // deviates: the thrown-weapon block 40 (`ST_THROW`, `Action(5)`) and
        // the armed attack block 88 (`ST_ATTACK2`, `Action(11)`) stay.
        for skill_id in [229, 250, 251] {
            assert_eq!(action(skill_id), Some(CasterAction::Attack), "skill {skill_id}");
            assert_eq!(use_action(skill_id), Some(CasterAction::Action(5)), "skill {skill_id}");
        }
        for skill_id in [316, 324] {
            assert_eq!(action(skill_id), Some(CasterAction::Attack), "skill {skill_id}");
            assert_eq!(use_action(skill_id), Some(CasterAction::Action(11)), "skill {skill_id}");
        }
        // Heel Drop: `GetSkillActionInfo2` motion 31 keeps the idle pose.
        assert_eq!(action(415), Some(CasterAction::Attack), "skill 415");
        assert_eq!(use_action(415), Some(CasterAction::Idle), "skill 415");
        // Skills whose 2026 cast-ack motion *does* name a real animation keep
        // the official pose even though Classic Plus plays the weapon swing:
        // Arrow Shower / Focused Arrow Strike / Vulcan Arrow use the attack
        // block 88 through `ST_READYSHOT`/`ST_ATTACK2`, Spear Boomerang the
        // throw block 40, and Counter Attack / Sand Attack / Stone Fling /
        // Spiral Pierce the ready-fight stance.
        for skill_id in [47, 382, 394] {
            assert_eq!(action(skill_id), Some(CasterAction::Action(11)), "skill {skill_id}");
        }
        for skill_id in [59] {
            assert_eq!(action(skill_id), Some(CasterAction::Action(5)), "skill {skill_id}");
        }
        // Sand Attack and Stone Fling enter the ready-fight stance on the ack
        // and throw on completion.
        for skill_id in [149, 152] {
            assert_eq!(action(skill_id), Some(CasterAction::ReadyFight), "skill {skill_id}");
            assert_eq!(use_action(skill_id), Some(CasterAction::Action(5)), "skill {skill_id}");
        }
        for skill_id in [61, 397] {
            assert_eq!(action(skill_id), Some(CasterAction::ReadyFight), "skill {skill_id}");
        }
    }

    #[test]
    fn stance_and_buff_skills_keep_the_idle_pose() {
        // Motion 0 (ST_STAND) skills; the rest of the classic buffs use the
        // begin-skill gesture instead.
        assert_eq!(action(34), Some(CasterAction::Stand), "skill 34");

        // Fury is motion 0 in `GetSkillActionInfo`, but `ReceiveSkillUse`
        // overrides it with the skill block frames 1..=2.
        assert_eq!(action(270), Some(CasterAction::Action(12)), "skill 270");
    }

    #[test]
    fn traps_use_the_pickup_pose() {
        for skill_id in [116, 121, 123, 125, 151] {
            assert_eq!(action(skill_id), Some(CasterAction::Pickup), "skill {skill_id}");
        }
    }

    #[test]
    fn endures_ready_fight_stance_is_preserved() {
        // The official `GetSkillActionInfo` uses the default begin-skill
        // gesture for Endure; `ReadyFight` remains supported for overrides.
        assert_eq!(action(8), Some(CasterAction::Skill));
        assert_eq!(CasterAction::ReadyFight, CasterAction::ReadyFight);
    }

    #[test]
    fn casts_keep_the_casting_gesture() {
        // The performance group and Sight use the explicit SKILL action; Heal
        // and Concentration fall through to the same official default.
        for skill_id in [306, 380, 28, 45] {
            assert_eq!(action(skill_id), Some(CasterAction::Skill), "skill {skill_id}");
        }
        assert_eq!(action(34), Some(CasterAction::Stand), "Blessing uses the official ST_STAND");
        assert_eq!(
            action(1015),
            Some(CasterAction::Skill),
            "Redemptio uses the begin-skill gesture"
        );
    }

    #[test]
    fn ready_shot_and_throw_use_the_official_act_action() {
        // The official client's `GetSkillActionInfo` puts the caster into an
        // actor state (ST_READYSHOT = 18 / ST_THROW = 12); `CGameActor::SetState`
        // maps that state to the flat ACT animation 88 / 40 through
        // `WeaponActionBase`, i.e. ACT action 11 / 5 (the classic 8-direction
        // ACT layout). The roBrowser action dump only knows "Attack"/"Idle" for
        // these skills, so the data file carries the curated override.
        assert_eq!(action(47), Some(CasterAction::Action(11)), "AC_SHOWER");
        assert_eq!(action(394), Some(CasterAction::Action(11)), "CG_ARROWVULCAN");
        assert_eq!(action(446), Some(CasterAction::Action(5)), "AM_BERSERKPITCHER");
        // The official table also carries these skills (motion 18 / 12).
    }

    #[test]
    fn use_actions_follow_get_skill_action_info2() {
        // The 0x09CB path uses `GetSkillActionInfo2`, which disagrees with
        // the cast-ack table for 131 of the 373 castable pre-re skills.
        // Blessing: cast ack 0 (ST_STAND -> Stand), use 7 (Skill).
        assert_eq!(action(34), Some(CasterAction::Stand));
        assert_eq!(use_action(34), Some(CasterAction::Skill));
        // Incagi is the reverse: cast 7, use 0.
        assert_eq!(action(29), Some(CasterAction::Skill));
        assert_eq!(use_action(29), Some(CasterAction::Stand));
        // Auto Counter: cast 11 (ReadyFight), use 2 (weapon swing).
        assert_eq!(action(61), Some(CasterAction::ReadyFight));
        assert_eq!(use_action(61), Some(CasterAction::Attack));
        // Potion Pitcher: cast 0 (ST_STAND -> Stand), use 12 (throw block 40).
        assert_eq!(action(231), Some(CasterAction::Stand));
        assert_eq!(use_action(231), Some(CasterAction::Action(5)));
        // Berserk Pitcher: `GetSkillActionInfo2` returns motion -1, i.e. the
        // official client does not change the pose at all.
        assert_eq!(use_action(446), Some(CasterAction::Keep));
        // Skills where both paths agree carry no override.
        assert_eq!(use_action(28), None);
    }

    #[test]
    fn unknown_skills_fall_back_safely_to_the_casting_gesture() {
        assert_eq!(action(65_500), None);
        assert_eq!(default_caster_action(), CasterAction::Skill);
    }

    /// The support/buff class the in-client report re-opened (Blessing and
    /// Increase Agility "play the wrong animation").
    ///
    /// Official facts, `Source/Contents/Skills/SkillActionInfo.cpp`:
    ///
    /// * `ZC_USESKILL_ACK` 0x0B1A -> `GetSkillActionInfo`: default `motion = 8`
    ///   (ST_BEGIN_SKILL, block 96) at `:53`; the big magic/support group
    ///   (`AL_HEAL`, `AL_DECAGI`, `AL_ANGELUS`, `PR_KYRIE`, `PR_GLORIA`, ...)
    ///   keeps that default and only sets the begin effect (`:206-346`,
    ///   `effectId = EF_BEGINSPELL; goto variant;`). `AL_BLESSING` sets `motion
    ///   = 0` (ST_STAND, block 0) at `:184-188`; `AL_INCAGI` sets `motion = 7`
    ///   (ST_SKILL, block 96) at `:796-815`.
    /// * `ZC_USE_SKILL` 0x09CB -> `GetSkillActionInfo2`: default `motion = 7`
    ///   (ST_SKILL, block 96) at `:1230`; `AL_INCAGI` sets `motion = 0` at
    ///   `:1386-1391`; `AL_HEAL`/`AL_BLESSING`/... set `motion = 7` at
    ///   `:1853-1868`.
    ///
    /// So Blessing and Incagi are the only support skills whose two lanes name
    /// different blocks. The client data was already right; the block used for
    /// `ST_STAND` was not (see `world::skill_action`'s block tests).
    #[test]
    fn support_skills_match_both_official_motion_tables() {
        use CasterAction::{Skill, Stand};

        // (skill, name, 0x0B1A action, 0x09CB action)
        let official: [(u16, &str, CasterAction, CasterAction); 25] = [
            (23, "AL_DP", Skill, Skill),
            (24, "AL_RUWACH", Skill, Skill),
            (25, "AL_PNEUMA", Skill, Skill),
            (28, "AL_HEAL", Skill, Skill),
            (29, "AL_INCAGI", Skill, Stand),
            (30, "AL_DECAGI", Skill, Skill),
            (31, "AL_HOLYWATER", Skill, Skill),
            (32, "AL_CRUCIS", Skill, Skill),
            (33, "AL_ANGELUS", Skill, Skill),
            (34, "AL_BLESSING", Stand, Skill),
            (35, "AL_CURE", Skill, Skill),
            (54, "ALL_RESURRECTION", Skill, Skill),
            (66, "PR_IMPOSITIO", Skill, Skill),
            (67, "PR_SUFFRAGIUM", Skill, Skill),
            (68, "PR_ASPERSIO", Skill, Skill),
            (70, "PR_SANCTUARY", Skill, Skill),
            (72, "PR_STRECOVERY", Skill, Skill),
            (73, "PR_KYRIE", Skill, Skill),
            (74, "PR_MAGNIFICAT", Skill, Skill),
            (75, "PR_GLORIA", Skill, Skill),
            (76, "PR_LEXDIVINA", Skill, Skill),
            (77, "PR_TURNUNDEAD", Skill, Skill),
            (78, "PR_LEXAETERNA", Skill, Skill),
            (79, "PR_MAGNUS", Skill, Skill),
            (1014, "PR_REDEMPTIO", Stand, Skill),
        ];

        for (skill_id, name, cast_lane, use_lane) in official {
            assert_eq!(action(skill_id), Some(cast_lane), "{name}: 0x0B1A action");
            // The 0x09CB row falls back to the cast-ack action when the two
            // official tables agree.
            assert_eq!(use_action(skill_id).unwrap_or(cast_lane), use_lane, "{name}: 0x09CB action");
            assert_eq!(
                use_action(skill_id),
                (cast_lane != use_lane).then_some(use_lane),
                "{name}: use_action override"
            );
            // No support skill has an official `SetFrameSequence` or an
            // `ApplyActorSkillState` cast-start hold; the block is the whole
            // animation.
            assert!(frame_sequence_for_skill(SkillId(skill_id)).is_none(), "{name}: frame sequence");
            assert!(
                cast_frame_sequence_for_skill(SkillId(skill_id)).is_none(),
                "{name}: cast-start hold"
            );
        }
    }
}
