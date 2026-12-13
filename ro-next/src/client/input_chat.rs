//! `InputEvent` handlers for the chat family.
//!
//! Each handler receives the whole event and destructures it; the
//! dispatcher in `user_events.rs` only routes.

use crate::input::parse_where_command;
use crate::state::minimap::MinimapPathExt;
use crate::*;

impl Client {
    /// `InputEvent::ToggleChatWindow`.
    pub(crate) fn handle_input_toggle_chat_window(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::ToggleChatWindow = event else {
            unreachable!("handle_input_toggle_chat_window called with a different event variant");
        };

        if self.client_state.try_follow(this_entity()).is_some() {
            match self.interface.is_window_with_class_open(WindowClass::Chat) {
                true => self.interface.close_window_with_class(WindowClass::Chat),
                false => self.interface.open_window(ChatWindow::new(
                    client_state().chat_window(),
                    client_state().chat_messages(),
                    client_state().interface_settings(),
                )),
            }
        }
    }

    /// `InputEvent::ToggleChatRoomWindow`.
    pub(crate) fn handle_input_toggle_chat_room_window(
        &mut self,
        event: InputEvent,
        _input_report: &InputReport,
        _client_tick: ClientTick,
    ) {
        let InputEvent::ToggleChatRoomWindow = event else {
            unreachable!("handle_input_toggle_chat_room_window called with a different event variant");
        };

        if self.client_state.try_follow(this_entity()).is_some() {
            match self.interface.is_window_with_class_open(WindowClass::ChatRoom) {
                true => self.interface.close_window_with_class(WindowClass::ChatRoom),
                false => self
                    .interface
                    .open_window(ChatRoomWindow::new(client_state().content_windows().chat_room())),
            }
        }
    }

    /// `InputEvent::CreateChatRoom`.
    pub(crate) fn handle_input_create_chat_room(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::CreateChatRoom { title, limit } = event else {
            unreachable!("handle_input_create_chat_room called with a different event variant");
        };

        self.client_state
            .follow_mut(client_state().content_windows().chat_room())
            .create_title = title.clone();

        match self.networking_system.create_chat_room(title, String::new(), limit, 1) {
            Ok(()) => {}
            Err(_) => {
                self.client_state
                    .follow_mut(client_state().content_windows().chat_room())
                    .set_error("Not connected to the map server.".to_owned());
                self.interface.invalidate_layouts();
            }
        }
    }

    /// `InputEvent::JoinChatRoom`.
    pub(crate) fn handle_input_join_chat_room(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::JoinChatRoom { chat_id, title, password } = event else {
            unreachable!("handle_input_join_chat_room called with a different event variant");
        };

        self.client_state
            .follow_mut(client_state().content_windows().chat_room())
            .set_joining_title(title);

        if self.networking_system.enter_chat_room(chat_id, password).is_err() {
            self.client_state
                .follow_mut(client_state().content_windows().chat_room())
                .set_error("Not connected to the map server.".to_owned());
            self.interface.invalidate_layouts();
        }
    }

    /// `InputEvent::LeaveChatRoom`.
    pub(crate) fn handle_input_leave_chat_room(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::LeaveChatRoom = event else {
            unreachable!("handle_input_leave_chat_room called with a different event variant");
        };

        let _ = self.networking_system.leave_chat_room();
        self.client_state
            .follow_mut(client_state().content_windows().chat_room())
            .leave_locally();
        self.interface.invalidate_layouts();
    }

    /// `InputEvent::SendChatRoomMessage`.
    pub(crate) fn handle_input_send_chat_room_message(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::SendChatRoomMessage { text } = event else {
            unreachable!("handle_input_send_chat_room_message called with a different event variant");
        };

        let player_name = self.client_state.follow(client_state().player_name()).clone();

        if self.networking_system.send_chat_message(&player_name, &text).is_err() {
            self.client_state
                .follow_mut(client_state().content_windows().chat_room())
                .set_error("Not connected to the map server.".to_owned());
        }
    }

    /// `InputEvent::ChatMarkupClicked`.
    pub(crate) fn handle_input_chat_markup_clicked(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::ChatMarkupClicked { link } = event else {
            unreachable!("handle_input_chat_markup_clicked called with a different event variant");
        };

        match link {
            ChatMarkupLink::Item { item_id, identified } => {
                // Chat item links are not inventory items: synthesize a
                // minimal identified stack so the normal item info
                // window (artwork, stats, description, cards) can show
                // it instead of doing nothing.
                let item = ro_next_networking::InventoryItem {
                    metadata: ro_next_networking::NoMetadata,
                    index: InventoryIndex(0),
                    item_id,
                    item_type: 0,
                    slot: [0; 4],
                    hire_expiration_date: 0,
                    details: ro_next_networking::InventoryItemDetails::Regular {
                        amount: 1,
                        equipped_position: EquipPosition::empty(),
                        flags: match identified {
                            true => ragnarok_packets::RegularItemFlags::IDENTIFIED,
                            false => ragnarok_packets::RegularItemFlags::empty(),
                        },
                    },
                };
                let item = self.async_loader.request_inventory_item_metadata_load(item);

                open_item_info_window_for_item(
                    &self.client_state,
                    &mut self.interface,
                    &item,
                    None,
                    &self.library,
                    &self.texture_loader,
                );
            }
            ChatMarkupLink::Navi { map_name, x, y } => {
                self.navigate_to_map_position(&map_name, x, y);
            }
            ChatMarkupLink::Url { url } => {
                open_system_url(&url);
            }
            ChatMarkupLink::Whisper { partner } => {
                self.open_whisper_window(&partner);
            }
        }
    }

    /// `InputEvent::WhisperChat`.
    pub(crate) fn handle_input_whisper_chat(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::WhisperChat { name } = event else {
            unreachable!("handle_input_whisper_chat called with a different event variant");
        };

        if !self.interface.is_window_with_class_open(WindowClass::Chat) {
            self.interface.open_window(ChatWindow::new(
                client_state().chat_window(),
                client_state().chat_messages(),
                client_state().interface_settings(),
            ));
        }

        self.client_state
            .follow_mut(client_state().chat_window())
            .set_current_text(format!("/w {name} "));
        self.interface.focus_element(ChatTextBox);
    }

    /// `InputEvent::OpenWhisper`.
    pub(crate) fn handle_input_open_whisper(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::OpenWhisper { partner } = event else {
            unreachable!("handle_input_open_whisper called with a different event variant");
        };

        self.open_whisper_window(&partner);
        self.interface.invalidate_layouts();
    }

    /// `InputEvent::SendWhisper`.
    pub(crate) fn handle_input_send_whisper(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::SendWhisper { partner, text } = event else {
            unreachable!("handle_input_send_whisper called with a different event variant");
        };

        if text.is_empty() || partner.is_empty() {
            return;
        }

        let _ = self.networking_system.send_whisper(&partner, &text);
        self.client_state
            .follow_mut(client_state().whisper())
            .push_outgoing(&partner, text.clone());
        self.push_chat_message(ChatMessage::whisper(
            format!("[Whisper] You : {text}"),
            MessageColor::Information,
            partner,
        ));
        self.interface.invalidate_layouts();
    }

    /// `InputEvent::SendMessage`.
    pub(crate) fn handle_input_send_message(&mut self, event: InputEvent, _input_report: &InputReport, client_tick: ClientTick) {
        let InputEvent::SendMessage { text } = event else {
            unreachable!("handle_input_send_message called with a different event variant");
        };

        // Client-side `/where`: print the player's own map and tile into the
        // local chat. The rAthena `@where` atcommand is a GM tool that asks
        // for a target character name on this server, so it must never be
        // translated and forwarded. Any arguments (`/where <name>`) are
        // ignored; the command word alone is intercepted.
        {
            let map_name = self.client_state.follow(client_state().minimap().map_name()).clone();
            let player_position = *self.client_state.follow(client_state().minimap().player_position());

            if let Some(message) = parse_where_command(&text, &map_name, player_position) {
                self.push_chat_message(ChatMessage::new(message, MessageColor::Information));
                return;
            }
        }

        // Battle mode (`/bm`, `/bm on`, `/bm off`) is handled
        // entirely client-side and never sent to the server.
        if let Some(command) = parse_battle_mode_command(&text) {
            let enabled = match command {
                BattleModeCommand::On => Some(true),
                BattleModeCommand::Off => Some(false),
                BattleModeCommand::Toggle => None,
            };
            self.input_event_buffer.push(InputEvent::ToggleBattleMode { enabled });
            return;
        }

        // Handle special client commands.
        if text.as_str() == "/nc" {
            let auto_attack = self.client_state.follow_mut(client_state().game_settings().auto_attack());
            *auto_attack = !*auto_attack;
            return;
        }

        // Personal rate summary (`/rates`), fed by `ZC_PERSONAL_INFOMATION`.
        if text.trim().eq_ignore_ascii_case("/rates") {
            self.input_event_buffer.push(InputEvent::TogglePersonalInfoWindow);
            return;
        }

        // Local environment diagnostics (`/env`). This shows the local clock,
        // the server SKE state and the active weather without touching the
        // server.
        if text.trim().eq_ignore_ascii_case("/env") {
            let hour = self.environment.hour();
            let night = self.environment.night_factor();
            let server = match self.environment.server_night() {
                Some(true) => "night",
                Some(false) => "day",
                None => "local clock",
            };
            let weather = self.environment.current_weather().map(|kind| kind.name()).unwrap_or("clear");
            self.push_chat_information(format!(
                "Environment: local {hour:.1}h, night {night:.2}, server {server}, weather {weather}."
            ));
            return;
        }

        // Local environment preview (`/weather [clear|snow|...]`). This is a
        // visual client-side control; the server remains authoritative for
        // gameplay.
        if let Some(rest) = text.trim().strip_prefix("/weather") {
            let argument = rest.trim();

            if argument.is_empty() {
                let weather = self.environment.current_weather().map(|kind| kind.name()).unwrap_or("clear");
                let hour = self.environment.hour();
                self.push_chat_information(format!("Local environment: {hour:.1}h, weather {weather}."));
            } else if self.environment.force_weather(argument) {
                self.push_chat_information(format!("Local weather set to {}.", argument.to_ascii_lowercase()));
            } else {
                self.push_chat_information("Usage: /weather [clear|snow|sakura|leaves|clouds|clouds2|fog|groundfog]".to_owned());
            }

            return;
        }

        // Local aura style selection (`/aura <style>`). This is handled
        // entirely client-side before the slash command translation and is
        // never sent to the server.
        if let Some(style_name) = text.trim().strip_prefix("/aura").map(str::trim) {
            // Only the first word is the style, extra words are ignored.
            let style_name = style_name.split_whitespace().next().unwrap_or_default();

            match AuraStyle::from_style_name(style_name) {
                Some(style) => self.set_aura_style(style),
                None if style_name.is_empty() => {
                    // `/aura` without an argument opens the picker window; the
                    // chat still lists the style names for people who type it.
                    self.push_localized_chat(client_state().localization().chat_aura_usage(), &[(
                        "styles",
                        AuraStyle::style_names(),
                    )]);
                    self.toggle_aura_window();
                }
                None => self.push_localized_chat(client_state().localization().chat_aura_unknown(), &[
                    ("style", style_name),
                    ("styles", AuraStyle::style_names()),
                ]),
            }

            return;
        }

        // Client-side navigation guide (`/navi <map> [<x> <y>]`).
        // The 2019 server has no navigation packet, so this never
        // reaches the server: it marks the destination and draws the
        // local route on the minimap.
        {
            let mut words = text.split_whitespace();

            if words.next() == Some("/navi") {
                let arguments: Vec<&str> = words.collect();

                match arguments.as_slice() {
                    [map_name] => {
                        self.set_navigation_destination(None, map_name, None);
                    }
                    [map_name, x, y] => match (x.parse::<u16>(), y.parse::<u16>()) {
                        (Ok(x), Ok(y)) => self.set_navigation_destination(None, map_name, Some(TilePosition { x, y })),
                        _ => self.push_chat_information(
                            "Usage: /navi <map> <x> <y> (coordinates are map cells, e.g. /navi prontera 155 183).".to_owned(),
                        ),
                    },
                    _ => self.push_chat_information("Usage: /navi <map> [<x> <y>] (e.g. /navi prontera 155 183).".to_owned()),
                }

                return;
            }
        }

        // Whisper command, filled in by the character context menu:
        // "/w <name> <message>". The original client sends a dedicated
        // whisper packet for this instead of a global chat message.
        if let Some(whisper) = text.strip_prefix("/w ").or_else(|| text.strip_prefix("/whisper ")) {
            let mut parts = whisper.splitn(2, ' ');
            let target_name = parts.next().unwrap_or_default().trim();
            let message = parts.next().unwrap_or_default().trim_start();

            if !target_name.is_empty() {
                // Open the dedicated conversation window and record
                // the outgoing line locally: the server does not echo
                // whispers back to the sender.
                self.open_whisper_window(target_name);

                if !message.is_empty() {
                    let _ = self.networking_system.send_whisper(target_name, message);
                    self.client_state
                        .follow_mut(client_state().whisper())
                        .push_outgoing(target_name, message);
                    self.push_chat_message(ChatMessage::whisper(
                        format!("[Whisper] You : {message}"),
                        MessageColor::Information,
                        target_name,
                    ));
                }
            }

            return;
        }

        // Party chat: "/p <message>" or "/party <message>". The server
        // echoes the message back to the whole party (including the
        // sender), so no local echo is necessary.
        if let Some(message) = text.strip_prefix("/p ").or_else(|| text.strip_prefix("/party ")) {
            let message = message.trim();

            if message.is_empty() {
                self.push_localized_chat(client_state().localization().chat_party_usage(), &[]);
            } else if self.client_state.follow(client_state().party()).is_in_party() {
                let player_name = self.client_state.follow(client_state().player_name()).clone();
                let _ = self.networking_system.send_party_chat_message(&player_name, message);
            } else {
                self.push_localized_chat(client_state().localization().not_in_party_text(), &[]);
            }

            return;
        }

        // Guild chat: "/g <message>" or "/guild <message>". The
        // server sends the message to every guild member on the
        // map, including the sender, so no local echo is added.
        if let Some(message) = text.strip_prefix("/g ").or_else(|| text.strip_prefix("/guild ")) {
            let message = message.trim();

            if message.is_empty() {
                self.push_chat_message(ChatMessage::new_channel(
                    "Usage: /g <message>".to_owned(),
                    MessageColor::Information,
                    ChatChannel::Guild,
                ));
            } else {
                let player_name = self.client_state.follow(client_state().player_name()).clone();
                let _ = self.networking_system.send_guild_chat_message(&player_name, message);
            }

            return;
        }

        // `/sit` and `/stand` are client-side action requests, like the
        // official client. They use RequestActionPacket and the server
        // confirms the new state with the normal sit/stand packet.
        if text.trim().eq_ignore_ascii_case("/sit") || text.trim().eq_ignore_ascii_case("/stand") {
            if let Some(entity_id) = self.client_state.try_follow(this_entity()).map(|entity| entity.get_entity_id()) {
                let _ = match text.trim().eq_ignore_ascii_case("/sit") {
                    true => self.networking_system.player_sit(entity_id),
                    false => self.networking_system.player_stand(entity_id),
                };
            }
            return;
        }

        // `/bgm` toggles the background music without opening the settings
        // window. The normal per-frame audio settings application restarts or
        // stops the track.
        if text.trim().eq_ignore_ascii_case("/bgm") {
            let muted = self.client_state.follow_mut(client_state().audio_settings().background_music_muted());
            *muted = !*muted;
            self.client_state.follow(client_state().audio_settings()).save();
            return;
        }

        // Everything else is ordinary chat, including text that starts with a
        // slash. Slash commands are not translated to rAthena atcommands: the
        // server must receive exactly what was typed so `/...` remains a
        // normal chat line (and the client-side commands above still win).
        let _ = self
            .networking_system
            .send_chat_message(self.client_state.follow(client_state().player_name()), &text);

        // The server sends ZC_NOTIFY_CHAT (0x008D) only to the
        // surrounding players (AREA_CHAT_WOC excludes the speaker),
        // so our own speech bubble has to be created locally.
        if let Some(entity_id) = self.client_state.try_follow(this_entity()).map(|entity| entity.get_entity_id()) {
            self.chat_bubbles.push(entity_id, text, MessageColor::Broadcast, client_tick);
        }
    }

    /// `InputEvent::SendEmotion`.
    pub(crate) fn handle_input_send_emotion(&mut self, event: InputEvent, _input_report: &InputReport, _client_tick: ClientTick) {
        let InputEvent::SendEmotion { emotion } = event else {
            unreachable!("handle_input_send_emotion called with a different event variant");
        };

        let _ = self.networking_system.send_emotion(emotion);
    }
}
