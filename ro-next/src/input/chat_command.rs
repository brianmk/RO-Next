//! Client-side chat slash commands.
//!
//! Ragnarok slash commands are handled by the client, not by the map server:
//! channel/whisper commands, `/where`, `/bm`, `/weather`, `/navi`, `/sit`,
//! `/stand`, `/bgm`, and so on. RO-Next deliberately does **not** rewrite a
//! leading `/` to an rAthena `@` atcommand; text that is not one of the
//! client-side commands is ordinary chat and is sent exactly as typed.

use ragnarok_packets::TilePosition;

/// Requested battle-mode state of a `/bm` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleModeCommand {
    /// Set battle mode on (`/bm on`, `/bm 1`).
    On,
    /// Set battle mode off (`/bm off`, `/bm 0`).
    Off,
    /// Toggle the current value (`/bm`).
    Toggle,
}

/// Parses the client-side `/bm` (battle mode) command.
///
/// `None` means the text is not a battle-mode command and has to be handled
/// like normal chat. `/bm` alone toggles; `/bm on`/`off` (also `1`/`0`,
/// `true`/`false`) sets an explicit state. An unknown argument is not a valid
/// battle-mode command, so it falls through to the regular slash-command
/// translation instead of silently toggling.
pub fn parse_battle_mode_command(text: &str) -> Option<BattleModeCommand> {
    let mut parts = text.split_whitespace();
    let command = parts.next()?;

    if !command.eq_ignore_ascii_case("/bm") {
        return None;
    }

    match parts.next() {
        None => Some(BattleModeCommand::Toggle),
        Some(argument) if argument.eq_ignore_ascii_case("on") || matches!(argument, "1" | "true" | "enable") => Some(BattleModeCommand::On),
        Some(argument) if argument.eq_ignore_ascii_case("off") || matches!(argument, "0" | "false" | "disable") => {
            Some(BattleModeCommand::Off)
        }
        Some(_) => None,
    }
}

/// Handles the client-side `/where` command.
///
/// The rAthena `@where` atcommand is a GM tool that asks for a *target
/// character name* on this server, so it is useless to players. `/where` is
/// therefore answered locally with the player's own map and tile and never
/// sent to the server. The command name is case-insensitive, surrounding
/// whitespace is ignored and any arguments (`/where <name>`) are ignored.
///
/// Returns `Some(message)` with the line to push into the local chat window
/// when `text` is a `/where` command, `None` for every other text.
pub fn parse_where_command(text: &str, map_name: &str, position: Option<TilePosition>) -> Option<String> {
    let command = text.split_whitespace().next()?;

    if !command.eq_ignore_ascii_case("/where") {
        return None;
    }

    Some(format_where_location(map_name, position))
}

/// Formats the local `/where` answer.
///
/// An unknown map (empty name) or an unknown player tile means the location is
/// not available yet, e.g. while connecting or changing maps.
fn format_where_location(map_name: &str, position: Option<TilePosition>) -> String {
    match position {
        Some(position) if !map_name.is_empty() => format!("Location: {map_name} ({}, {})", position.x, position.y),
        _ => "Location unavailable.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::TilePosition;

    use super::{BattleModeCommand, parse_battle_mode_command, parse_where_command};

    #[test]
    fn battle_mode_command_toggles_and_sets_the_state() {
        assert_eq!(parse_battle_mode_command("/bm"), Some(BattleModeCommand::Toggle));
        assert_eq!(parse_battle_mode_command("  /BM  "), Some(BattleModeCommand::Toggle));
        assert_eq!(parse_battle_mode_command("/bm on"), Some(BattleModeCommand::On));
        assert_eq!(parse_battle_mode_command("/bm 1"), Some(BattleModeCommand::On));
        assert_eq!(parse_battle_mode_command("/bm off"), Some(BattleModeCommand::Off));
        assert_eq!(parse_battle_mode_command("/bm 0"), Some(BattleModeCommand::Off));
        assert_eq!(parse_battle_mode_command("/bm disable"), Some(BattleModeCommand::Off));
    }

    #[test]
    fn non_battle_mode_text_is_ignored() {
        assert_eq!(parse_battle_mode_command("hello"), None);
        assert_eq!(parse_battle_mode_command("/bmm"), None);
        assert_eq!(parse_battle_mode_command("/b m"), None);
        assert_eq!(parse_battle_mode_command(""), None);
        // Unknown arguments stay normal chat commands.
        assert_eq!(parse_battle_mode_command("/bm maybe"), None);
    }

    #[test]
    fn where_command_shows_the_local_location() {
        let position = Some(TilePosition { x: 156, y: 187 });

        assert_eq!(
            parse_where_command("/where", "prontera", position).as_deref(),
            Some("Location: prontera (156, 187)")
        );
        assert_eq!(
            parse_where_command("  /WHERE  ", "prontera", position).as_deref(),
            Some("Location: prontera (156, 187)")
        );
        // Arguments are ignored, so `/where <name>` never reaches the server.
        assert_eq!(
            parse_where_command("/where Bob", "prontera", position).as_deref(),
            Some("Location: prontera (156, 187)")
        );
    }

    #[test]
    fn where_command_reports_an_unavailable_location() {
        let position = Some(TilePosition { x: 156, y: 187 });

        assert_eq!(
            parse_where_command("/where", "prontera", None).as_deref(),
            Some("Location unavailable.")
        );
        assert_eq!(
            parse_where_command("/where", "", position).as_deref(),
            Some("Location unavailable.")
        );
        assert_eq!(
            parse_where_command("/where", "", None).as_deref(),
            Some("Location unavailable.")
        );
    }

    #[test]
    fn non_where_text_is_ignored() {
        let position = Some(TilePosition { x: 156, y: 187 });

        assert_eq!(parse_where_command("hello", "prontera", position), None);
        assert_eq!(parse_where_command("/whereabouts", "prontera", position), None);
        assert_eq!(parse_where_command("/ where", "prontera", position), None);
        assert_eq!(parse_where_command("", "prontera", position), None);
    }
}
