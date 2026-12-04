//! Central classification of server packets that stay registered as *noops*
//! (parsed and intentionally not turned into a `NetworkEvent`).
//!
//! Every remaining noop registration **must** go through
//! [`register_ignored_noop`], which only accepts packets listed in
//! [`IGNORED_NOOPS`]. The contract test
//! `packet_handlers::every_ignored_noop_is_registered_with_a_reason` and the
//! source check `version_module_registers_no_bare_noops` enforce that:
//!
//! * no bare `register_noop` call exists in the version module,
//! * every table entry is registered for its server kind,
//! * every entry has a non-empty reason and classification,
//! * packets owned by another live workstream name their owner.
//!
//! Dead 2022-era packets are removed instead of ignored (see the noop report).

use ragnarok_packets::PacketHeader;
use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};

use crate::event::NetworkEventList;

/// Which server connection the packet belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoopServer {
    Character,
    Map,
}

/// Why a packet is deliberately not consumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreClass {
    /// Duplicate of authoritative data the client already consumes.
    Duplicate,
    /// Server system that CondaRO does not use / no UI exists for.
    SystemUnused,
    /// Feature work out of this task's scope (tracked separately).
    FeatureOutOfScope,
    /// Nothing the client can act on (empty payload, disabled server feature,
    /// no equivalent client setting).
    NoClientAction,
    /// Owned by another live workstream; that lane replaces this noop.
    OwnedElsewhere(&'static str),
}

/// One classified, still-noop packet.
#[derive(Debug, Clone, Copy)]
pub struct IgnoredNoop {
    pub header: u16,
    #[allow(dead_code)]
    pub server: NoopServer,
    pub class: IgnoreClass,
    pub reason: &'static str,
}

/// Server-to-client packets that the client deliberately ignores and that do
/// not have a typed struct in the crate.
///
/// They are registered with [`PacketHandler::register_framing_noop`], which
/// consumes exactly the length committed in the 2019 opcode registry. This is
/// enough to keep the stream in frame; a future UI can replace any entry with a
/// real typed handler.
///
/// The list covers unused 2019 systems (rankings, cash shop, buying/search
/// stores, rodex, roulette, macro detector, clan/BG, pet/homunculus/mercenary
/// status, capture/talkbox) where the client has no UI to act on the packet.
pub const FRAMING_NOOPS: &[(u16, &str)] = &[
    (0x0219, "ZC_BLACKSMITH_RANK: blacksmith ranking; no ranking UI"),
    (0x021A, "ZC_ALCHEMIST_RANK: alchemist ranking; no ranking UI"),
    (0x021B, "ZC_BLACKSMITH_POINT: blacksmith rank points; no ranking UI"),
    (0x021C, "ZC_ALCHEMIST_POINT: alchemist rank points; no ranking UI"),
    (0x0224, "ZC_TAEKWON_POINT: taekwon rank points; no ranking UI"),
    (0x0226, "ZC_TAEKWON_RANK: taekwon ranking; no ranking UI"),
    (0x0236, "ZC_KILLER_POINT: killer rank points; no ranking UI"),
    (0x0238, "ZC_KILLER_RANK: killer ranking; no ranking UI"),
    (0x097D, "ZC_ACK_RANKING: generic ranking list; no ranking UI"),
    (0x097E, "ZC_UPDATE_RANKING_POINT: generic ranking points; no ranking UI"),
    (0x0287, "ZC_PC_CASH_POINT_ITEMLIST: cash shop item list; no cash shop UI"),
    (0x0298, "ZC_CASH_TIME_COUNTER: cash rental timer; no cash shop UI"),
    (0x0299, "ZC_CASH_ITEM_DELETE: cash rental expiry; no cash shop UI"),
    (0x0849, "ZC_SE_PC_BUY_CASHITEM_RESULT: cash purchase result; no cash shop UI"),
    (0x08C0, "ZC_ACK_SE_CASH_ITEM_LIST2: cash shop list; no cash shop UI"),
    (0x08CA, "ZC_ACK_SCHEDULER_CASHITEM: scheduled cash items; no cash shop UI"),
    (0x09AD, "ZC_ACK_CASH_BARGAIN_SALE_ITEM_INFO: cash bargain info; no cash shop UI"),
    (0x0A2B, "ZC_SE_CASHSHOP_OPEN: cash shop open; no cash shop UI"),
    (0x0813, "ZC_MYITEMLIST_BUYING_STORE: own buying store list; no buying store UI"),
    (0x0814, "ZC_BUYING_STORE_ENTRY: buying store entry; no buying store UI"),
    (0x0816, "ZC_DISAPPEAR_BUYING_STORE_ENTRY: buying store entry gone; no buying store UI"),
    (0x0818, "ZC_ACK_ITEMLIST_BUYING_STORE: buying store item list; no buying store UI"),
    (0x0824, "ZC_FAILED_TRADE_BUYING_STORE_TO_SELLER: buying store trade failure; no UI"),
    (0x0836, "ZC_SEARCH_STORE_INFO_ACK: search store results; no search store UI"),
    (0x0837, "ZC_SEARCH_STORE_INFO_FAILED: search store failure; no search store UI"),
    (0x083A, "ZC_OPEN_SEARCH_STORE_INFO: search store open; no search store UI"),
    (0x083D, "ZC_SSILIST_ITEM_CLICK_ACK: search store item click; no UI"),
    (0x0A05, "ZC_ACK_ADD_ITEM_RODEX: rodex add-item acknowledgement; no rodex UI"),
    (0x0A1E, "ZC_ACK_CLOSE_ROULETTE: roulette close; no roulette UI"),
    (0x0A4E, "ZC_RANDOM_COMBINE_ITEM_UI_OPEN: random combine open; no combine UI"),
    (0x0A50, "ZC_ACK_RANDOM_COMBINE_ITEM: random combine result; no combine UI"),
    (0x0A53, "ZC_ACK_UPLOAD_MACRO_DETECTOR: macro detector upload; no macro UI"),
    (0x0A55, "ZC_COMPLETE_UPLOAD_MACRO_DETECTOR_CAPTCHA: macro captcha complete; no UI"),
    (0x0A57, "ZC_ACK_APPLY_MACRO_DETECTOR: macro detector apply; no macro UI"),
    (0x0A58, "ZC_APPLY_MACRO_DETECTOR: macro detector trigger; no macro UI"),
    (0x0989, "ZC_ACK_CLAN_LEAVE: clan leave acknowledgement; no clan UI"),
    (0x098E, "ZC_NOTIFY_CLAN_CHAT: clan chat; no clan UI"),
    (0x0A0E, "ZC_BATTLEFIELD_NOTIFY_HP: battleground HP; no battleground UI"),
    (0x01A3, "ZC_FEED_PET: pet hunger update; no pet UI"),
    (0x01AA, "ZC_PET_ACT: pet action; no pet UI"),
    (0x022F, "ZC_FEED_MER: mercenary hunger update; no mercenary UI"),
    (0x0230, "ZC_CHANGESTATE_MER: mercenary state; no mercenary UI"),
    (0x0235, "ZC_HOSKILLINFO_LIST: homunculus skill list; no homunculus UI"),
    (0x0239, "ZC_HOSKILLINFO_UPDATE: homunculus skill update; no homunculus UI"),
    (0x0191, "ZC_TALKBOX_CHATCONTENTS: talkbox contents; no talkbox UI"),
    (0x019E, "ZC_START_CAPTURE: monster capture start; no capture UI"),
    (0x01A0, "ZC_TRYCAPTURE_MONSTER: monster capture attempt; no capture UI"),
    (0x028A, "ZC_NPC_SHOWEFST_UPDATE: NPC status effect display; no NPC UI"),
    (0x0A17, "ZC_DYNAMICNPC_CREATE_RESULT: dynamic NPC creation; no dynamic NPC UI"),
    // Remaining common packets that need a dedicated UI/feature; consumed so
    // they cannot desynchronize the stream until that work lands.
    (0x0162, "ZC_GUILD_SKILLINFO: guild skill list; no guild-skill UI yet"),
    (0x01AC, "ZC_SKILL_UPDATE: legacy skill level update; superseded by 0x07E1 and not sent by this server"),
    (0x01F2, "ZC_UPDATE_CHARSTAT: legacy character stat update; no matching client panel"),
    (0x0115, "ZC_NOTIFY_SKILL_POSITION: legacy ground-skill position packet; superseded by the 2019 skill-effect packets"),
    (0x097B, "ZC_PERSONAL_INFOMATION: personal information/profile; no profile UI yet"),
    (0x0A51, "ZC_CHECKNAME: player-name lookup result; no player-inspect UI yet"),
    (0x0A3B, "ZC_EQUIPMENT_EFFECT: equipment visual effect list; consumed until the equipment-effect renderer exists"),
];

/// Registers the framing-only noops in [`FRAMING_NOOPS`].
pub fn register_framing_noops<Callback>(
    packet_handler: &mut PacketHandler<NetworkEventList, Callback>,
) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    for (header, _reason) in FRAMING_NOOPS {
        packet_handler.register_framing_noop(PacketHeader(*header))?;
    }

    Ok(())
}

/// Packets that stay registered as noops, with the reason and the owning lane
/// (if any).
pub const IGNORED_NOOPS: &[IgnoredNoop] = &[
    // ------------------------------------------------------- character server
    IgnoredNoop {
        header: 0x020D,
        server: NoopServer::Character,
        class: IgnoreClass::NoClientAction,
        reason: "HC_BLOCK_CHARACTER: ban list; bans are reported through LoginFailedPacket/LoginFailedPacket2",
    },
    IgnoredNoop {
        header: 0x099D,
        server: NoopServer::Character,
        class: IgnoreClass::Duplicate,
        reason: "HC_ACK_CHARINFO_PER_PAGE: duplicate of the authoritative 0x006B character list",
    },
    IgnoredNoop {
        header: 0x09A0,
        server: NoopServer::Character,
        class: IgnoreClass::NoClientAction,
        reason: "HC_ACK_CHARINFO_PER_PAGE slot page count: character selection has no paging UI",
    },
    IgnoredNoop {
        header: 0x0B18,
        server: NoopServer::Character,
        class: IgnoreClass::OwnedElsewhere("item-descriptions"),
        reason: "ZC_EXTEND_BODYITEM_SIZE: inventory expand flag, owned by the item-descriptions lane",
    },
    // ------------------------------------------------------------ map server
    IgnoredNoop {
        header: 0x0283,
        server: NoopServer::Map,
        class: IgnoreClass::NoClientAction,
        reason: "ZC_AUTH_OK_GID: re-confirms the player block id that the client already knows from login; parsed for framing",
    },
    IgnoredNoop {
        header: 0x016C,
        server: NoopServer::Map,
        class: IgnoreClass::NoClientAction,
        reason: "ZC_UPDATE_GDID: 43-byte guild association update; guild data arrives in the dedicated guild packets. It must be consumed to keep the following skill-list/hotkey login burst in frame",
    },
    IgnoredNoop {
        header: 0x0B1B,
        server: NoopServer::Map,
        class: IgnoreClass::NoClientAction,
        reason: "ZC_NOTIFY_ACTORINIT: empty map-load confirmation, nothing to store",
    },
    IgnoredNoop {
        header: 0x02D9,
        server: NoopServer::Map,
        class: IgnoreClass::NoClientAction,
        reason: "ZC_CONFIG_NOTIFY: server config notification without a client equivalent setting",
    },
    IgnoredNoop {
        header: 0x0A9B,
        server: NoopServer::Map,
        class: IgnoreClass::OwnedElsewhere("item-descriptions"),
        reason: "ZC_EQUIPSWITCH_LIST: equip-switch window, owned by the item-descriptions lane",
    },
    // Trade is handled by real handlers (`version_20220406.rs`: request/offer/
    // add/ack/conclude/exec). The undo ack only rolls the local lock state back,
    // which the cancel path already does, so it stays a classified noop.
    IgnoredNoop {
        header: 0x00F1,
        server: NoopServer::Map,
        class: IgnoreClass::Duplicate,
        reason: "ZC_EXCHANGEITEM_UNDO: the trade window clears the lock locally on cancel, so the echo is redundant",
    },
    // Systems CondaRO does not run / has no UI for.
    IgnoredNoop {
        header: 0x098A,
        server: NoopServer::Map,
        class: IgnoreClass::SystemUnused,
        reason: "ZC_CLANINFO: clan system/UI not used on CondaRO",
    },
    IgnoredNoop {
        header: 0x0988,
        server: NoopServer::Map,
        class: IgnoreClass::SystemUnused,
        reason: "ZC_NOTIFY_CLAN_CONNECTINFO: clan system/UI not used on CondaRO",
    },
    IgnoredNoop {
        header: 0x0B8D,
        server: NoopServer::Map,
        class: IgnoreClass::SystemUnused,
        reason: "ZC_REPUTE_INFO: reputation/ranking system not used on CondaRO",
    },
    IgnoredNoop {
        header: 0x0B7A,
        server: NoopServer::Map,
        class: IgnoreClass::SystemUnused,
        reason: "ZC_NPC_MARKET_OPEN: NPC market UI not used on CondaRO (classic shop path is implemented)",
    },
    // Quest log is a separate feature; CondaRO quests are dialog-driven.
    IgnoredNoop {
        header: 0x09F8,
        server: NoopServer::Map,
        class: IgnoreClass::FeatureOutOfScope,
        reason: "ZC_ALL_QUEST_LIST: quest log window not implemented (dialog-only quests)",
    },
    IgnoredNoop {
        header: 0x09F9,
        server: NoopServer::Map,
        class: IgnoreClass::FeatureOutOfScope,
        reason: "ZC_QUEST_NOTIFY: quest log window not implemented (dialog-only quests)",
    },
    IgnoredNoop {
        header: 0x09FA,
        server: NoopServer::Map,
        class: IgnoreClass::FeatureOutOfScope,
        reason: "ZC_HUNTING_QUEST_UPDATE_OBJECTIVE: quest log window not implemented",
    },
    IgnoredNoop {
        header: 0x08FE,
        server: NoopServer::Map,
        class: IgnoreClass::FeatureOutOfScope,
        reason: "ZC_HUNTING_QUEST_NOTIFY: quest log window not implemented",
    },
    IgnoredNoop {
        header: 0x02B4,
        server: NoopServer::Map,
        class: IgnoreClass::FeatureOutOfScope,
        reason: "ZC_QUEST_REMOVED: quest log window not implemented",
    },
];

/// Register a packet that is deliberately only parsed.
///
/// Panics when the packet is not in [`IGNORED_NOOPS`], so a noop can never be
/// added without a documented classification. This is a start-up invariant:
/// the version module is a compile-time constant and the contract tests
/// (`unclassified_noop_is_rejected`) run it before any release. The panic is
/// therefore an explicit exception to the "no panics in the networking crate"
/// rule instead of being silently tolerated.
#[expect(
    clippy::panic,
    reason = "start-up invariant: a noop registration without a documented classification is a build bug caught by the contract tests"
)]
pub fn register_ignored_noop<Callback, Packet>(
    packet_handler: &mut PacketHandler<NetworkEventList, Callback>,
) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
    Packet: ragnarok_packets::Packet,
{
    let entry = IGNORED_NOOPS
        .iter()
        .find(|entry| entry.header == Packet::HEADER.0)
        .unwrap_or_else(|| panic!("noop packet 0x{:04X} is not classified in IGNORED_NOOPS", Packet::HEADER.0));
    debug_assert!(
        !entry.reason.is_empty(),
        "noop packet 0x{:04X} has an empty reason",
        entry.header
    );
    debug_assert!(
        !matches!(entry.class, IgnoreClass::OwnedElsewhere(owner) if owner.is_empty()),
        "owned noop packet 0x{:04X} has an empty owner",
        entry.header
    );

    packet_handler.register_noop::<Packet>()
}
