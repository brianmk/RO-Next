//! Guild emblem support.
//!
//! Classic Ragnarok Online clients request a guild's 24x24 emblem image from
//! the map server (`CZ_REQ_GUILD_EMBLEM_IMG`, `0x0151`) and receive a BMP file
//! (`ZC_GUILD_EMBLEM_IMG`, `0x0152`). This module decodes that BMP (including
//! the classic magenta `#FF00FF` transparency marker) and caches the resulting
//! texture per guild id.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use hashbrown::{HashMap, HashSet};
use image::{ImageFormat, Rgba, RgbaImage};

use crate::graphics::Texture;

/// Color that the classic client treats as transparent in guild emblems.
const TRANSPARENT_COLOR: [u8; 3] = [0xFF, 0x00, 0xFF];

/// A loaded guild emblem texture.
pub struct GuildEmblem {
    /// Decoded 24x24 emblem image.
    pub texture: Arc<Texture>,
}

/// Cache of guild emblems, keyed by guild id.
///
/// Requests are rate-limited: each guild is requested at most once per map
/// session. Emblems survive guild name updates (the guild id does not change),
/// the cache is cleared when the map connection is dropped.
#[derive(Default)]
pub struct GuildEmblemCache {
    emblems: HashMap<u32, GuildEmblem>,
    /// Emblem version currently cached per guild.
    versions: HashMap<u32, u32>,
    /// `(guild id, emblem version)` pairs already requested this session.
    requested: HashSet<(u32, u32)>,
}

impl GuildEmblemCache {
    pub fn emblem(&self, guild_id: u32) -> Option<&GuildEmblem> {
        self.emblems.get(&guild_id)
    }

    /// Returns `true` if an emblem request should be sent for the guild id.
    ///
    /// Each guild is only requested once, even if the request fails or the
    /// guild has no emblem. A new `MapServerConnected`/reconnect clears the
    /// cache and therefore also the rate limit.
    pub fn request_if_needed(&mut self, guild_id: u32, emblem_version: Option<u32>) -> bool {
        if emblem_version.is_none() && self.emblems.contains_key(&guild_id) {
            return false;
        }

        if let Some(version) = emblem_version
            && self.versions.get(&guild_id) == Some(&version)
        {
            return false;
        }

        let key = (guild_id, emblem_version.unwrap_or(u32::MAX));
        self.requested.insert(key)
    }

    /// Drops a cached emblem so the next request fetches the new version.
    pub fn invalidate(&mut self, guild_id: u32) {
        self.emblems.remove(&guild_id);
        self.versions.remove(&guild_id);
    }

    pub fn insert(&mut self, guild_id: u32, emblem_version: u32, emblem: GuildEmblem) {
        self.emblems.insert(guild_id, emblem);
        self.versions.insert(guild_id, emblem_version);
    }

    pub fn clear(&mut self) {
        self.emblems.clear();
        self.versions.clear();
        self.requested.clear();
    }
}

/// Encodes an emblem image for upload (`CZ_REGISTER_GUILD_EMBLEM_IMG`).
///
/// The official protocol sends a **24x24 24-bit BMP**, zlib compressed. The
/// image is resized to 24x24 if necessary and pixels with alpha below 128 are
/// written as the classic magenta `#FF00FF` transparency marker.
pub fn encode_emblem(image: RgbaImage) -> Result<Vec<u8>, String> {
    let image = if image.dimensions() == (24, 24) {
        image
    } else {
        image::imageops::resize(&image, 24, 24, image::imageops::FilterType::Lanczos3)
    };

    let mut rgb = image::RgbImage::new(24, 24);

    for (x, y, pixel) in image.enumerate_pixels() {
        let [red, green, blue, alpha] = pixel.0;
        let color = match alpha < 128 {
            true => TRANSPARENT_COLOR,
            false => [red, green, blue],
        };

        rgb.put_pixel(x, y, image::Rgb(color));
    }

    let mut bmp = Vec::new();
    image::DynamicImage::ImageRgb8(rgb)
        .write_to(&mut Cursor::new(&mut bmp), ImageFormat::Bmp)
        .map_err(|error| format!("could not encode the emblem BMP: {error}"))?;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&bmp)
        .map_err(|error| format!("could not compress the emblem BMP: {error}"))?;

    encoder
        .finish()
        .map_err(|error| format!("could not compress the emblem BMP: {error}"))
}

/// Loads an emblem image from disk and encodes it for upload.
pub fn encode_emblem_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let image = image::open(path).map_err(|error| format!("could not decode {}: {error}", path.display()))?;

    encode_emblem(image.to_rgba8())
}

/// Decodes a guild emblem image (classic 24x24 BMP, 8-bit palette or 24-bit).
///
/// Some servers/proxies send the BMP zlib-compressed, so that is tried as a
/// fallback. The classic magenta transparency marker is converted to alpha 0.
pub fn decode_emblem(data: &[u8]) -> Result<RgbaImage, String> {
    if data.is_empty() {
        return Err("empty guild emblem data".to_string());
    }

    let image = match decode_bmp(data) {
        Ok(image) => image,
        Err(error) => {
            let mut decompressed = Vec::new();
            ZlibDecoder::new(data).read_to_end(&mut decompressed).map_err(|_| error)?;
            decode_bmp(&decompressed)?
        }
    };

    Ok(make_transparency_transparent(image))
}

fn decode_bmp(data: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory_with_format(data, image::ImageFormat::Bmp)
        .map(|image| image.to_rgba8())
        .map_err(|error| format!("invalid guild emblem BMP: {error}"))
}

fn make_transparency_transparent(mut image: RgbaImage) -> RgbaImage {
    for pixel in image.pixels_mut() {
        let [red, green, blue, _alpha] = pixel.0;

        if [red, green, blue] == TRANSPARENT_COLOR {
            *pixel = Rgba([TRANSPARENT_COLOR[0], TRANSPARENT_COLOR[1], TRANSPARENT_COLOR[2], 0]);
        }
    }

    image
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::{GuildEmblemCache, decode_emblem, encode_emblem, make_transparency_transparent};

    /// The red "Domination" guild emblem committed server-side
    /// (`sql-files/population_engine/llm_guild_emblem_red.sql`).
    const RED_EMBLEM_BMP: &[u8] = include_bytes!("test_data/guild_emblem_red.bmp");

    #[test]
    fn encoded_emblem_round_trips_through_the_decoder() {
        use std::io::Read;

        use flate2::read::ZlibDecoder;

        // A 48x48 source image with a transparent quadrant has to come out as a
        // 24x24, zlib compressed BMP that the server-side validator accepts.
        let image = RgbaImage::from_fn(48, 48, |x, y| match x < 24 && y < 24 {
            true => Rgba([255, 0, 255, 0]),
            false => Rgba([200, 30, 40, 255]),
        });

        let data = encode_emblem(image).expect("encode_emblem failed");

        let mut bmp = Vec::new();
        ZlibDecoder::new(data.as_slice())
            .read_to_end(&mut bmp)
            .expect("upload payload must be zlib compressed");
        assert!(
            bmp.len() <= 1800,
            "the server validator buffer is 1800 bytes, got {}",
            bmp.len()
        );

        // Reproduce rAthena's `clif_validate_emblem` compressed-BMP checks.
        assert_eq!(&bmp[0..2], b"BM", "the payload must be a BMP file");
        let bf_size = u32::from_le_bytes([bmp[2], bmp[3], bmp[4], bmp[5]]) as usize;
        let pixel_offset = u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]) as usize;
        assert_eq!(bf_size, bmp.len(), "BMP `bfSize` must equal the decompressed size");
        assert!(pixel_offset < bmp.len(), "BMP pixel data offset must be inside the file");

        let decoded = decode_emblem(&data).expect("the encoded emblem must decode again");
        assert_eq!(decoded.dimensions(), (24, 24));
        assert!(decoded.pixels().any(|pixel| pixel[3] == 0), "transparent areas must be magenta");
    }

    #[test]
    fn decodes_red_guild_emblem_bmp() {
        let image = decode_emblem(RED_EMBLEM_BMP).expect("failed to decode the red emblem BMP");

        assert_eq!(image.dimensions(), (24, 24), "guild emblems are 24x24");

        // The committed Domination emblem is a red field with a dark red border.
        let center = image.get_pixel(12, 12);
        assert!(
            center[0] > 150 && center[1] < 80 && center[2] < 80,
            "expected a red pixel, got {center:?}"
        );

        let border = image.get_pixel(0, 0);
        assert!(
            border[0] > 80 && border[0] < center[0] && border[1] == 0,
            "expected a dark red border, got {border:?}"
        );
    }

    #[test]
    fn decodes_zlib_compressed_guild_emblem_bmp() {
        use std::io::Write;

        use flate2::Compression;
        use flate2::write::ZlibEncoder;

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(RED_EMBLEM_BMP).unwrap();
        let compressed = encoder.finish().unwrap();

        let image = decode_emblem(&compressed).expect("failed to decode the zlib compressed emblem");
        assert_eq!(image.dimensions(), (24, 24));
    }

    #[test]
    fn rejects_empty_and_garbage_emblem_data() {
        assert!(decode_emblem(&[]).is_err());
        assert!(decode_emblem(b"not an emblem").is_err());
    }

    #[test]
    fn converts_the_classic_magenta_marker_to_transparency() {
        let mut image = RgbaImage::new(2, 1);
        image.put_pixel(0, 0, Rgba([0xFF, 0x00, 0xFF, 0xFF]));
        image.put_pixel(1, 0, Rgba([0xDC, 0x14, 0x14, 0xFF]));

        let image = make_transparency_transparent(image);

        assert_eq!(image.get_pixel(0, 0)[3], 0, "magenta must become transparent");
        assert_eq!(image.get_pixel(1, 0), &Rgba([0xDC, 0x14, 0x14, 0xFF]), "red must stay opaque");
    }

    #[test]
    fn requests_each_guild_emblem_only_once() {
        let mut cache = GuildEmblemCache::default();

        assert!(cache.request_if_needed(1, None));
        assert!(!cache.request_if_needed(1, None), "the same guild must not be requested twice");
        assert!(cache.request_if_needed(2, None));

        cache.clear();
        assert!(
            cache.request_if_needed(1, None),
            "a new map session may request the emblem again"
        );
    }
}
