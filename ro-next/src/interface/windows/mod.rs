mod achievement;
mod audio_settings;
mod aura;
mod bank;
mod big_map;
pub(crate) mod book;
mod buff_bar;
mod buy;
mod buy_cart;
mod buy_or_sell;
mod cache;
mod cart;
mod character_creation;
mod character_deletion;
mod character_info;
mod character_overview;
mod character_selection;
mod chat;
mod chat_room;
mod clan;
#[cfg(feature = "debug")]
mod commands;
mod companion;
mod homunculus;
mod context_menu;
mod dialog;
mod emote_picker;
mod equipment;
mod error;
#[cfg(feature = "debug")]
mod frame_inspector;
mod friend_list;
mod friend_request;
mod game_settings;
mod graphics_settings;
mod guild_window;
mod hunt_guide;
mod monster_guide;
mod hotbar;
mod interface_settings;
mod inventory;
mod item_info;
mod item_service;
mod login;
#[cfg(feature = "debug")]
mod maps;
mod menu;
mod minimap;
mod navigation;
mod notification_hud;
#[cfg(feature = "debug")]
mod packet_inspector;
mod party;
mod personal_info;
mod party_settings;
mod pincode;
#[cfg(feature = "debug")]
mod profiler;
mod quest_log;
mod refining;
#[cfg(feature = "debug")]
mod render_options;
mod respawn;
mod rodex;
mod sell;
mod sell_cart;
mod server_selection;
mod skill_description;
mod skill_tree;
mod stats;
mod storage;
#[cfg(feature = "debug")]
mod theme_inspector;
mod trade;
mod vending;
mod vending_browse;
mod vending_cart;
mod wardrobe;
mod whisper;

use serde::{Deserialize, Serialize};

pub use self::achievement::AchievementWindow;
pub use self::audio_settings::AudioSettingsWindow;
pub use self::aura::AuraWindow;
pub use self::bank::BankWindow;
pub use self::big_map::BigMapWindow;
pub use self::book::{BookWindow, book_pages};
pub use self::buff_bar::{BAR_STRIP_WIDTH, BuffBarWindow};
pub use self::buy::BuyWindow;
pub use self::buy_cart::BuyCartWindow;
pub use self::buy_or_sell::BuyOrSellWindow;
pub use self::cache::WindowCache;
pub use self::cart::CartWindow;
pub use self::character_creation::CharacterCreationWindow;
pub use self::character_deletion::CharacterDeletionWindow;
pub use self::character_info::CharacterInfoWindow;
pub use self::character_overview::CharacterOverviewWindow;
pub use self::character_selection::{CharacterSelectionWindow, character_selection_window_position};
pub use self::chat::{ChatTextBox, ChatWindow, ChatWindowState};
pub use self::chat_room::ChatRoomWindow;
pub use self::clan::ClanWindow;
#[cfg(feature = "debug")]
pub use self::commands::CommandsWindow;
pub use self::companion::{CompanionInfoWindow, CompanionKind};
pub use self::homunculus::{HomunculusConfirmKind, HomunculusConfirmWindow, HomunculusSkillWindow, HomunculusWindow};
pub use self::context_menu::{CharacterContextMenuWindow, ItemContextMenuWindow, ItemStorageAction};
pub use self::dialog::{DialogWindow, DialogWindowState};
pub use self::emote_picker::EmotePickerWindow;
pub use self::equipment::EquipmentWindow;
pub use self::error::ErrorWindow;
#[cfg(feature = "debug")]
pub use self::frame_inspector::FrameInspectorWindow;
pub use self::friend_list::{FriendListWindow, FriendListWindowState};
pub use self::friend_request::FriendRequestWindow;
pub use self::game_settings::GameSettingsWindow;
pub use self::graphics_settings::GraphicsSettingsWindow;
pub use self::guild_window::GuildWindow;
pub use self::hunt_guide::HuntGuideWindow;
pub use self::hotbar::{HOTBAR_WINDOW_HEIGHT, HOTBAR_WINDOW_WIDTH, HotbarWindow};
pub use self::interface_settings::InterfaceSettingsWindow;
pub use self::inventory::InventoryWindow;
pub use self::item_info::ItemInfoWindow;
pub(crate) use self::item_info::equipped_item_in_slot;
pub use self::item_service::ItemServiceWindow;
pub use self::login::{LoginWindow, LoginWindowState, LoginWindowStatePathExt};
#[cfg(feature = "debug")]
pub use self::maps::MapsWindow;
pub use self::menu::MenuWindow;
pub use self::minimap::MinimapWindow;
pub use self::monster_guide::MonsterGuideWindow;
pub use self::navigation::NavigationWindow;
pub use self::notification_hud::{NOTIFICATION_HUD_WIDTH, NotificationHudWindow};
#[cfg(feature = "debug")]
pub use self::packet_inspector::PacketInspectorWindow;
pub use self::party::{PartyInviteWindow, PartyWindow};
pub use self::party_settings::PartySettingsWindow;
pub use self::personal_info::PersonalInfoWindow;
pub use self::pincode::PincodeWindow;
#[cfg(feature = "debug")]
pub use self::profiler::{ProfilerWindow, ProfilerWindowState};
pub use self::quest_log::QuestWindow;
pub use self::refining::{RefiningMode, RefiningWindow};
#[cfg(feature = "debug")]
pub use self::render_options::RenderOptionsWindow;
pub use self::respawn::RespawnWindow;
pub use self::rodex::MailboxWindow;
pub use self::sell::SellWindow;
pub use self::sell_cart::SellCartWindow;
pub use self::server_selection::ServerSelectionWindow;
pub use self::skill_description::SkillDescriptionWindow;
mod skill_window;
pub use self::skill_tree::{SkillTreeWindowState, SkillTreeWindowStatePathExt};
pub use self::skill_window::SkillTreeWindow;
pub(crate) use self::skill_window::class_tab_names;
pub use self::stats::StatsWindow;
pub use self::storage::StorageWindow;
#[cfg(feature = "debug")]
pub use self::theme_inspector::{ThemeInspectorWindow, ThemeInspectorWindowState};
pub use self::trade::{TradeRequestWindow, TradeWindow};
pub use self::vending::VendingWindow;
pub use self::vending_cart::VendingCartWindow;
pub use self::wardrobe::WardrobeWindow;
pub use self::vending_browse::VendingBrowseWindow;
pub use self::whisper::WhisperWindow;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowClass {
    AudioSettings,
    BigMap,
    BuffBar,
    Book,
    Buy,
    BuyCart,
    BuyOrSell,
    Chat,
    ChatRoom,
    CharacterCreation,
    CharacterDeletion,
    ContextMenu,
    CharacterInfo,
    CharacterOverview,
    CharacterSelection,
    Dialog,
    GameSettings,
    InterfaceSettings,
    GraphicsSettings,
    Hotbar,
    Inventory,
    ItemInfo,
    EmotePicker,
    Equipment,
    SkillTree,
    SkillDescription,
    Stats,
    Trade,
    TradeRequest,
    Vending,
    VendingBrowse,
    VendingCart,
    Cart,
    Storage,
    Achievement,
    Navigation,
    MonsterDatabase,
    /// Hunting Guide: grounds ranked by how well they suit the player.
    HuntGuide,
    /// Wardrobe: headgear sprite catalogue.
    Wardrobe,
    /// Classic Plus exact-UI prototype board (login, wardrobe, hunt guide,
    /// party, death recap) painted at the source client's native sizes.
    /// Aura picker: local styles and the server style catalogue.
    Aura,
    Whisper,
    FriendList,
    FriendRequest,
    Login,
    Mail,
    Menu,
    Minimap,
    Party,
    PartySettings,
    PersonalInfo,
    Guild,
    Clan,
    CompanionInfo,
    /// Official 2019 homunculus info window.
    Homunculus,
    /// Homunculus skill list window opened from the info window.
    HomunculusSkill,
    /// Confirmation prompt for destructive homunculus actions.
    HomunculusConfirm,
    Quest,
    PartyInvite,
    Pincode,
    NotificationHud,
    Respawn,
    SelectServer,
    Sell,
    SellCart,
    ItemService,
    Refining,
    #[cfg(feature = "debug")]
    Maps,
    #[cfg(feature = "debug")]
    ClientStateInspector,
    #[cfg(feature = "debug")]
    PacketInspector,
    #[cfg(feature = "debug")]
    RenderOptions,
    #[cfg(feature = "debug")]
    Commands,
    #[cfg(feature = "debug")]
    ThemeInspector,
    #[cfg(feature = "debug")]
    Profiler,
    #[cfg(feature = "debug")]
    CacheStatistics,
    Bank,
}

impl WindowClass {
    /// Whether the class is a permanently visible HUD overlay.
    ///
    /// Escape does not close these overlays before it opens the menu: they are
    /// part of the normal in-game HUD (chat, hotbar, minimap, ...) and would
    /// otherwise make Escape feel like it does nothing.
    pub fn is_background_overlay(self) -> bool {
        matches!(
            self,
            Self::Chat | Self::Hotbar | Self::Minimap | Self::CharacterOverview | Self::BuffBar | Self::NotificationHud
        )
    }
}
