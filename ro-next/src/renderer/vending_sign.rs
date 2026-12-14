//! Vending shop sign above a vendor.
//!
//! This follows `UIMerchantShopTitle::Paint` of the official client: a white
//! rounded bubble with a one pixel gray inner outline, the money bag icon
//! (`유저인터페이스\shop.bmp`), and the shop name in black text fitted into the
//! remaining label width. The size is enlarged from the official 140x34 so the
//! sign stays readable at the client's fixed interface scale; the bottom
//! pixels form the small pointer/tail below the bubble.
//!
//! The bubble is generated as a texture once at startup so it stays crisp at
//! every interface scale, instead of being assembled from rectangles every
//! frame.

use std::sync::Arc;

use image::{Rgba, RgbaImage};

use crate::graphics::Texture;
use crate::loaders::TextureLoader;

/// Width of the sign in interface pixels (`UIMerchantShopTitle::SetSize`).
pub const SIGN_WIDTH: f32 = 220.0;
/// Height of the sign in interface pixels.
pub const SIGN_HEIGHT: f32 = 42.0;
/// The sign is drawn this many pixels above the vendor's head.
/// Money bag icon inset inside the bubble.
pub const ICON_X: f32 = 4.0;
pub const ICON_Y: f32 = 4.0;
pub const ICON_SIZE: f32 = 28.0;
/// Shop name position inside the bubble.
pub const TEXT_X: f32 = 38.0;
pub const TEXT_Y: f32 = 8.0;
/// Width available for the shop name.
pub const TEXT_WIDTH: f32 = 176.0;
/// Shop name font height in 1080p interface pixels.
pub const TEXT_FONT_SIZE: f32 = 16.0;
/// The sign is a world-space element: scale it with the viewport height, not
/// with the separate interface scaling setting. 1080p is the reference size.
pub const SIGN_SCALE_BASELINE_HEIGHT: f32 = 1080.0;

/// Scale factor of the shop sign for a window of the given size.
pub fn sign_scale(screen_size: crate::graphics::ScreenSize) -> f32 {
    (screen_size.height / SIGN_SCALE_BASELINE_HEIGHT).max(1.0)
}

/// The generated bubble texture is twice the logical size so interface
/// scaling and high quality interfaces do not blur the outline.
const SCALE: u32 = 2;
const BODY_HEIGHT: u32 = 36 * SCALE;
const WIDTH: u32 = SIGN_WIDTH as u32 * SCALE;
const HEIGHT: u32 = SIGN_HEIGHT as u32 * SCALE;
const RADIUS: f32 = 6.0 * SCALE as f32;

const WHITE: Rgba<u8> = Rgba([0xFF, 0xFF, 0xFF, 0xFF]);
const BORDER: Rgba<u8> = Rgba([0xC3, 0xC3, 0xC3, 0xFF]);
const CLEAR: Rgba<u8> = Rgba([0, 0, 0, 0]);

/// Build the white shop-sign bubble.
pub fn build_vending_sign_texture(texture_loader: &TextureLoader) -> Arc<Texture> {
    texture_loader.create_color("vending/shop-sign", build_vending_sign_image(), true)
}

/// The RGBA image of the bubble, kept separate from the texture for testing.
fn build_vending_sign_image() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(WIDTH, HEIGHT, CLEAR);

    // Pointer/tail below the bubble body. The official window keeps the last
    // six pixels free for it; the body fill covers the overlap.
    let center = WIDTH as f32 / 2.0;
    let tail_top = BODY_HEIGHT as f32 - 2.0 * SCALE as f32;
    for y in tail_top as u32..HEIGHT {
        let progress = (y as f32 - tail_top) / (HEIGHT as f32 - tail_top);
        let half_width = 8.0 * SCALE as f32 * (1.0 - progress);
        let from = (center - half_width).round().max(0.0) as u32;
        let to = ((center + half_width).round() as u32).min(WIDTH);
        for x in from..to {
            image.put_pixel(x, y, WHITE);
        }
    }

    // White rounded body. The bottom edge stays straight; the corners are the
    // five pixel radius of the official `DrawFilledRoundedOutline`.
    for y in 0..BODY_HEIGHT {
        for x in 0..WIDTH {
            if inside_rounded_rect(x as f32, y as f32, WIDTH as f32, BODY_HEIGHT as f32, RADIUS) {
                image.put_pixel(x, y, WHITE);
            }
        }
    }

    // One pixel gray inner outline, inset two pixels like
    // `DrawRoundedOutline(2, 2, width - 4, height - 10)`.
    let inner_x = 2.0 * SCALE as f32;
    let inner_y = 2.0 * SCALE as f32;
    let inner_width = WIDTH as f32 - 4.0 * SCALE as f32;
    let inner_height = BODY_HEIGHT as f32 - 4.0 * SCALE as f32;
    let inner_radius = (RADIUS - 2.0 * SCALE as f32).max(0.0);
    for y in 0..BODY_HEIGHT {
        for x in 0..WIDTH {
            if !inside_rounded_rect(x as f32, y as f32, WIDTH as f32, BODY_HEIGHT as f32, RADIUS) {
                continue;
            }

            let inner = inside_rounded_rect(x as f32 - inner_x, y as f32 - inner_y, inner_width, inner_height, inner_radius);
            let inner_shrunk = inside_rounded_rect(
                x as f32 - inner_x - SCALE as f32,
                y as f32 - inner_y - SCALE as f32,
                inner_width - 2.0 * SCALE as f32,
                inner_height - 2.0 * SCALE as f32,
                (inner_radius - SCALE as f32).max(0.0),
            );

            // A one pixel wide outline (two pixels in the 2x texture), not a
            // filled band: the official `DrawRoundedOutline` keeps the ring
            // between the bubble edge and the inner rectangle white.
            if inner && !inner_shrunk {
                image.put_pixel(x, y, BORDER);
            }
        }
    }

    image
}

/// Whether the pixel center `(x, y)` is inside a rounded rectangle at the
/// origin. `radius` is clamped so thin rectangles stay valid.
fn inside_rounded_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> bool {
    let x = x + 0.5;
    let y = y + 0.5;

    if x < 0.0 || y < 0.0 || x >= width || y >= height {
        return false;
    }

    let radius = radius.min(width / 2.0).min(height / 2.0);
    let nearest_x = x.clamp(radius, width - radius);
    let nearest_y = y.clamp(radius, height - radius);
    let dx = x - nearest_x;
    let dy = y - nearest_y;

    dx * dx + dy * dy <= radius * radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_has_transparent_corners_and_a_white_center() {
        let image = build_vending_sign_image();

        assert_eq!(*image.get_pixel(0, 0), CLEAR, "the top left corner must be transparent");
        assert_eq!(
            *image.get_pixel(WIDTH - 1, 0),
            CLEAR,
            "the top right corner must be transparent"
        );
        assert_eq!(*image.get_pixel(WIDTH / 2, BODY_HEIGHT / 2), WHITE);
    }

    #[test]
    fn bubble_keeps_the_gray_inner_outline() {
        let image = build_vending_sign_image();

        // The outline runs two pixels inside the bubble, e.g. just below the
        // top edge in the middle.
        assert_eq!(*image.get_pixel(WIDTH / 2, 5), BORDER);
        assert_eq!(*image.get_pixel(WIDTH / 2, BODY_HEIGHT / 2), WHITE);
    }

    #[test]
    fn bubble_has_a_white_tail_below_the_body() {
        let image = build_vending_sign_image();

        assert_eq!(*image.get_pixel(WIDTH / 2, HEIGHT - 1), WHITE);
        assert_eq!(*image.get_pixel(0, HEIGHT - 1), CLEAR);
    }
}
