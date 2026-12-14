//! Regression test for the 2019 `CHARACTER_INFO` row layout (`0x006B`).
//!
//! rAthena's `CHARACTER_INFO` (`src/char/packets.hpp`, PACKETVER 20190605) is a
//! packed 155-byte row: 32-bit HP, 64-bit exp/jobexp, `joblevel` before
//! `level`. The client's `CharacterInformation2019` must consume exactly those
//! bytes, otherwise the character selection screen and the local player state
//! show the wrong levels (a job level of 99 instead of 70 was the symptom).

use ragnarok_bytes::ByteReader;
use ragnarok_packets::{CharacterListPacket, PacketExt};

fn le16(value: u16) -> [u8; 2] {
    value.to_le_bytes()
}

fn le32(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

fn le64(value: u64) -> [u8; 8] {
    value.to_le_bytes()
}

fn fixed_string(value: &str, width: usize) -> Vec<u8> {
    let mut field = vec![0u8; width];
    let raw = value.as_bytes();
    let length = raw.len().min(width.saturating_sub(1));
    field[..length].copy_from_slice(&raw[..length]);
    field
}

/// One `CHARACTER_INFO` exactly as rAthena serializes it for PACKETVER 20190605.
fn character_info_row(job_level: i32, base_level: i16) -> Vec<u8> {
    let mut row = Vec::new();
    row.extend_from_slice(&le32(150_102)); // GID
    row.extend_from_slice(&le64(0)); // exp
    row.extend_from_slice(&le32(0)); // money
    row.extend_from_slice(&le64(0)); // jobexp
    row.extend_from_slice(&job_level.to_le_bytes()); // joblevel
    row.extend_from_slice(&le32(0)); // bodystate
    row.extend_from_slice(&le32(0)); // healthstate
    row.extend_from_slice(&le32(0)); // effectstate
    row.extend_from_slice(&le32(0)); // virtue
    row.extend_from_slice(&le32(0)); // honor
    row.extend_from_slice(&le16(0)); // jobpoint
    row.extend_from_slice(&le32(100)); // hp
    row.extend_from_slice(&le32(100)); // maxhp
    row.extend_from_slice(&le16(10)); // sp
    row.extend_from_slice(&le16(10)); // maxsp
    row.extend_from_slice(&le16(150)); // speed
    row.extend_from_slice(&le16(4015)); // job
    row.extend_from_slice(&le16(1)); // head
    row.extend_from_slice(&le16(0)); // body
    row.extend_from_slice(&le16(0)); // weapon
    row.extend_from_slice(&base_level.to_le_bytes()); // level
    row.extend_from_slice(&le16(0)); // sppoint
    row.extend_from_slice(&le16(0)); // accessory
    row.extend_from_slice(&le16(0)); // shield
    row.extend_from_slice(&le16(0)); // accessory2
    row.extend_from_slice(&le16(0)); // accessory3
    row.extend_from_slice(&le16(0)); // headpalette
    row.extend_from_slice(&le16(0)); // bodypalette
    row.extend_from_slice(&fixed_string("TestPaladin", 24)); // name
    row.extend_from_slice(&[0u8; 6]); // str..luk
    row.push(0); // charnum
    row.push(0); // haircolor
    row.extend_from_slice(&le16(0)); // bIsChangedCharName
    row.extend_from_slice(&fixed_string("prontera", 16)); // mapName
    row.extend_from_slice(&le32(0)); // DelRevDate
    row.extend_from_slice(&le32(0)); // robePalette
    row.extend_from_slice(&le32(0)); // chr_slot_changeCnt
    row.extend_from_slice(&le32(0)); // chr_name_changeCnt
    row.push(1); // sex
    row
}

fn char_list_packet(rows: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&le16(0x006B));
    bytes.extend_from_slice(&le16(0)); // length, patched below
    bytes.push(6); // maximum_slot_count
    bytes.push(3); // available_slot_count
    bytes.push(3); // vip_slot_count
    bytes.extend_from_slice(&[0u8; 20]); // unknown
    for row in rows {
        bytes.extend_from_slice(row);
    }
    let length = bytes.len() as u16;
    bytes[2..4].copy_from_slice(&length.to_le_bytes());
    bytes
}

#[test]
fn character_list_row_keeps_job_level_and_base_level_apart() {
    let row = character_info_row(70, 99);
    assert_eq!(row.len(), 155, "rAthena CHARACTER_INFO is 155 bytes for PACKETVER 20190605");

    let bytes = char_list_packet(&[row]);
    let mut reader = ByteReader::without_metadata(&bytes);
    let packet = CharacterListPacket::packet_from_bytes(&mut reader).expect("the char list must parse");

    assert_eq!(reader.get_offset(), bytes.len(), "the packet must consume all bytes");
    assert_eq!(packet.character_information.len(), 1);

    let character = &packet.character_information[0];
    assert_eq!(character.name, "TestPaladin");
    assert_eq!(character.job_level, 70, "job level must not read the base level field");
    assert_eq!(character.base_level, 99);
    assert_eq!(character.job_id.0, 4015);
}

#[test]
fn character_list_rows_do_not_drift() {
    // Two rows: a wrong per-row size would make the second row read the first
    // row's bytes.
    let bytes = char_list_packet(&[character_info_row(70, 99), character_info_row(50, 99)]);
    let mut reader = ByteReader::without_metadata(&bytes);
    let packet = CharacterListPacket::packet_from_bytes(&mut reader).expect("the char list must parse");

    assert_eq!(packet.character_information.len(), 2);
    assert_eq!(packet.character_information[0].job_level, 70);
    assert_eq!(packet.character_information[1].job_level, 50);
}
