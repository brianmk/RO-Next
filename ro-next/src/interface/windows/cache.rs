use std::collections::HashMap;

#[cfg(feature = "debug")]
use ro_next_debug::logging::{Colorize, print_debug};
use ro_next_interface::window::{Anchor, AnchorPoint};
use ron::ser::PrettyConfig;
use serde::{Deserialize, Serialize};

use super::WindowClass;
use crate::graphics::{ScreenPosition, ScreenSize};
use crate::state::ClientState;

#[derive(Serialize, Deserialize)]
pub struct WindowState {
    pub anchor: Anchor<ClientState>,
    pub size: ScreenSize,
}

impl WindowState {
    pub fn new(anchor: Anchor<ClientState>, size: ScreenSize) -> Self {
        Self { anchor, size }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct WindowCache {
    entries: HashMap<WindowClass, WindowState>,
}

impl WindowCache {
    // Since `WindowClass` has some variants with debug features enabled, we use a
    // differen file to store the window cache. This avoids failing to load and
    // thereby wiping the previous window cache when switching between debug and
    // non-debug builds.
    #[cfg(not(feature = "debug"))]
    const FILE_NAME: &'static str = "client/window_cache.ron";
    #[cfg(feature = "debug")]
    const FILE_NAME: &'static str = "client/window_cache_debug.ron";

    /// Layout shipped with the client for the very first boot.
    ///
    /// The patcher copies this file into `client/window_cache.ron` on a fresh
    /// install, but the game can also be started directly (or the seed can be
    /// missed by an older patcher). Reading it as a fallback guarantees that a
    /// fresh profile starts with the designed layout instead of the built-in
    /// centred positions. Once the client saves its own cache, that personal
    /// file wins on every later boot.
    const DEFAULT_FILE_NAME: &'static str = "defaults/window_cache.ron";

    /// Give windows that need a specific initial position a sensible default.
    ///
    /// This is only used the first time a window is opened (afterwards the
    /// position the user dragged it to is loaded from the cache file).
    fn register_default_window_positions(&mut self) {
        // The buff bar sits at the bottom center, above the hotbar.
        self.entries.entry(WindowClass::BuffBar).or_insert_with(|| {
            WindowState::new(
                Anchor::new(AnchorPoint::BottomCenter, ScreenPosition { left: -180.0, top: -150.0 }),
                ScreenSize { width: 360.0, height: 0.0 },
            )
        });

        // Whisper conversations open in the middle of the screen (the official
        // client also places them freely; the user can drag them afterwards).
        self.entries.entry(WindowClass::Whisper).or_insert_with(|| {
            WindowState::new(
                Anchor::new(AnchorPoint::Center, ScreenPosition { left: 0.0, top: 0.0 }),
                ScreenSize {
                    width: 360.0,
                    height: 320.0,
                },
            )
        });

        // The notification overlay is positioned by the client on every screen
        // resize, but a default entry keeps the cache complete.
        self.entries.entry(WindowClass::NotificationHud).or_insert_with(|| {
            WindowState::new(
                Anchor::new(AnchorPoint::TopCenter, ScreenPosition { left: 0.0, top: 12.0 }),
                ScreenSize { width: 520.0, height: 0.0 },
            )
        });

        // The vending editor opens as the official two-window pair: the cart
        // ("mirror item") window on the left and the shop editor to its right.
        self.entries.entry(WindowClass::VendingCart).or_insert_with(|| {
            WindowState::new(
                Anchor::top_left(ScreenPosition { left: 100.0, top: 100.0 }),
                ScreenSize {
                    width: 0.0,
                    height: f32::MAX,
                },
            )
        });

        self.entries.entry(WindowClass::Vending).or_insert_with(|| {
            WindowState::new(
                Anchor::top_left(ScreenPosition { left: 390.0, top: 100.0 }),
                ScreenSize {
                    width: 0.0,
                    height: f32::MAX,
                },
            )
        });

        // The minimap belongs in the top right corner, like in the original client.
        self.entries.entry(WindowClass::Minimap).or_insert_with(|| {
            WindowState::new(
                // `TopRight` offsets are measured from the right screen edge to the
                // left window edge, so the fixed window width (210) and the margin have
                // to be subtracted to keep the whole window on screen.
                Anchor::new(AnchorPoint::TopRight, ScreenPosition {
                    left: -(210.0 + 12.0),
                    top: 12.0,
                }),
                ScreenSize {
                    width: 0.0,
                    height: f32::MAX,
                },
            )
        });
    }

    /// Reads one window-cache document.
    ///
    /// A missing file is expected (the personal cache does not exist yet on
    /// first boot); an unreadable or malformed one is reported because it
    /// silently drops the player's chosen layout.
    fn read_entries(path: &str) -> Option<HashMap<WindowClass, WindowState>> {
        let data = match std::fs::read_to_string(path) {
            Ok(data) => data,
            Err(error) => {
                crate::logging::log_debug!("settings: window cache {} is not readable ({error})", path);
                return None;
            }
        };

        match ron::from_str(&data) {
            Ok(entries) => Some(entries),
            Err(error) => {
                crate::logging::log_warn!("settings: invalid window cache {path} ({error})");
                None
            }
        }
    }

    /// Fills window classes that the personal cache does not know from the
    /// shipped default layout.
    ///
    /// Older clients (or a first run that raced the patcher seed) could save a
    /// minimal cache containing only the hardcoded positions, which left every
    /// other window at the centred fallback. Missing entries are taken from
    /// the default layout; entries the player already has are never touched.
    fn merge_missing_defaults(&mut self) {
        let Some(defaults) = Self::read_entries(Self::DEFAULT_FILE_NAME) else {
            return;
        };

        let mut added = 0usize;
        for (class, state) in defaults {
            if let std::collections::hash_map::Entry::Vacant(entry) = self.entries.entry(class) {
                entry.insert(state);
                added += 1;
            }
        }

        if added > 0 {
            crate::logging::log_debug!(
                "settings: filled {added} missing window positions from {}",
                Self::DEFAULT_FILE_NAME
            );
        }
    }

    fn load() -> Option<Self> {
        #[cfg(feature = "debug")]
        print_debug!("loading window cache from {}", Self::FILE_NAME.magenta());

        crate::logging::log_debug!("settings: loading window cache from {}", Self::FILE_NAME);

        // The personal cache always wins once it exists.
        if let Some(entries) = Self::read_entries(Self::FILE_NAME) {
            let mut cache = Self { entries };
            cache.merge_missing_defaults();
            cache.apply_layout_revision_v2();
            cache.apply_layout_revision_v3();
            crate::logging::log_debug!("settings: loaded window cache with {} entries", cache.entries.len());
            return Some(cache);
        }

        // First boot (or a missing personal cache): start from the shipped
        // default layout. The next save writes it to `client/window_cache.ron`,
        // so later boots use the player's own layout even if they move windows.
        if let Some(entries) = Self::read_entries(Self::DEFAULT_FILE_NAME) {
            let mut cache = Self { entries };
            cache.apply_layout_revision_v2();
            cache.apply_layout_revision_v3();
            crate::logging::log_info!(
                "settings: no personal window cache; using the default layout from {} ({} entries)",
                Self::DEFAULT_FILE_NAME,
                cache.entries.len()
            );
            return Some(cache);
        }

        crate::logging::log_warn!(
            "settings: no window cache at {} or {}; using the built-in centred defaults",
            Self::FILE_NAME,
            Self::DEFAULT_FILE_NAME
        );
        None
    }

    /// One-time layout revision: the chat window was anchored mid-left and the
    /// character overview at the very edge. Both move once to their designed
    /// positions (chat bottom-left, overview top-left) for existing profiles.
    fn apply_layout_revision_v2(&mut self) {
        let marker = format!("{}.layout_v2", Self::FILE_NAME);

        if std::path::Path::new(&marker).exists() {
            return;
        }

        self.entries.insert(
            WindowClass::Chat,
            WindowState::new(
                Anchor::new(AnchorPoint::BottomLeft, ScreenPosition {
                    left: 8.0,
                    top: -388.78317,
                }),
                ScreenSize {
                    width: 300.0,
                    height: 380.78317,
                },
            ),
        );
        self.entries.insert(
            WindowClass::CharacterOverview,
            WindowState::new(
                Anchor::top_left(ScreenPosition { left: 8.0, top: 8.0 }),
                ScreenSize {
                    width: 0.0,
                    height: f32::MAX,
                },
            ),
        );
        self.save();
        let _ = std::fs::write(&marker, b"1");
        crate::logging::log_info!("settings: applied window layout revision 2 (chat/overview anchors)");
    }

    /// One-time layout revision: the skill tree was saved with a capture-time
    /// `CenterRight` offset far off-screen, so it opens over the hotbar and the
    /// new footer falls off the bottom. Put it at the top-left like the other
    /// HUD windows.
    fn apply_layout_revision_v3(&mut self) {
        let marker = format!("{}.layout_v3", Self::FILE_NAME);

        if std::path::Path::new(&marker).exists() {
            return;
        }

        self.entries.insert(
            WindowClass::SkillTree,
            WindowState::new(
                Anchor::top_left(ScreenPosition { left: 40.0, top: 60.0 }),
                ScreenSize {
                    width: 0.0,
                    height: f32::MAX,
                },
            ),
        );
        self.save();
        let _ = std::fs::write(&marker, b"1");
        crate::logging::log_info!("settings: applied window layout revision 3 (skill tree position)");
    }

    /// Replaces the cached layout with the shipped default and persists it.
    ///
    /// This backs the Interface Settings "Reset window layout" button: after
    /// the reset the default layout is the player's saved layout, so moving a
    /// window afterwards is kept again.
    pub fn reset_to_default_layout(&mut self) {
        self.entries = Self::read_entries(Self::DEFAULT_FILE_NAME).unwrap_or_default();
        self.register_default_window_positions();
        self.save();

        crate::logging::log_info!(
            "settings: window layout reset to {} ({} entries)",
            Self::DEFAULT_FILE_NAME,
            self.entries.len()
        );
    }

    fn save(&self) {
        #[cfg(feature = "debug")]
        print_debug!("saving window cache to {}", Self::FILE_NAME.magenta());

        let data = ron::ser::to_string_pretty(&self.entries, PrettyConfig::new()).unwrap();
        std::fs::write(Self::FILE_NAME, data).expect("unable to write file");
    }
}

impl ro_next_interface::application::WindowCache<ClientState> for WindowCache {
    fn create() -> Self {
        let mut cache = Self::load().unwrap_or_else(|| {
            #[cfg(feature = "debug")]
            print_debug!(
                "failed to load window cache from {}. creating empty cache",
                Self::FILE_NAME.magenta()
            );

            Default::default()
        });

        cache.register_default_window_positions();

        cache
    }

    fn reset_layout(&mut self) {
        self.reset_to_default_layout();
    }

    fn get_window_state(&self, class: WindowClass) -> Option<(Anchor<ClientState>, ScreenSize)> {
        self.entries.get(&class).map(|entry| (entry.anchor, entry.size))
    }

    fn register_window(&mut self, class: WindowClass, anchor: Anchor<ClientState>, size: ScreenSize) {
        if let Some(entry) = self.entries.get_mut(&class) {
            entry.anchor = anchor;
            entry.size = size;
        } else {
            let entry = WindowState::new(anchor, size);
            self.entries.insert(class, entry);
        }
    }

    fn update_anchor(&mut self, class: WindowClass, anchor: Anchor<ClientState>) {
        if let Some(entry) = self.entries.get_mut(&class) {
            entry.anchor = anchor;
        }
    }

    fn update_size(&mut self, class: WindowClass, size: ScreenSize) {
        if let Some(entry) = self.entries.get_mut(&class) {
            entry.size = size;
        }
    }
}

impl Drop for WindowCache {
    fn drop(&mut self) {
        self.save();
    }
}
