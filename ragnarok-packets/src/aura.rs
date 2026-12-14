//! RO-Next custom per-character aura packets.
//!
//! These are deliberately above the 2019 packet range and are only sent to
//! clients that opt in with [`AuraStyleRequestPacket`]. Older clients never
//! send the request, so they never receive [`AuraStylePacket`] and keep their
//! stock aura.

use super::*;

/// Opt-in handshake (`CZ_RO_NEXT_GETAURA`, 0x0B60).
///
/// The version field lets the server change the payload layout later without
/// guessing what an old RO-Next client understands.
#[derive(Debug, Clone, PartialEq, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, ro_next_interface::element::StateElement))]
#[header(0x0B60)]
pub struct AuraStyleRequestPacket {
    pub version: u16,
}

impl AuraStyleRequestPacket {
    pub const CURRENT_VERSION: u16 = 1;

    pub const fn with_version(version: u16) -> Self {
        Self { version }
    }
}

impl Default for AuraStyleRequestPacket {
    fn default() -> Self {
        Self {
            version: Self::CURRENT_VERSION,
        }
    }
}

/// Per-entity aura style (`ZC_RO_NEXT_AURA`, 0x0B61).
///
/// `style_id` uses the same ids as the client-side [`AuraStyle`] enum for now
/// (`0` auto, `1` off, `2` cyan, ...). Keeping it 16-bit leaves room for the
/// data-driven style registry planned for the custom-aura follow-up.
#[derive(Debug, Clone, PartialEq, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, ro_next_interface::element::StateElement))]
#[header(0x0B61)]
pub struct AuraStylePacket {
    pub entity_id: u32,
    pub style_id: u16,
    pub flags: u8,
    pub reserved: u8,
}
