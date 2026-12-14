//! Texture support for the classic Ragnarok Online interface skin.
//!
//! The classic client draws its interface with a fixed set of pixel art
//! textures that are stored in the game archives. Most of these textures are
//! composed out of multiple files (a window frame is made of nine 14x14 tiles,
//! a title bar of three pieces, a button of three pieces, ...), so this module
//! stitches the individual pieces into small atlases that can be drawn with the
//! generic nine slice support of [`ro_next_interface`].
//!
//! All textures live in the `data/texture/유저인터페이스` folder of the client
//! archives. The [`TextureLoader`] already takes care of loading them from the
//! GRF files and of converting the classic magenta color key into
//! transparency, so nothing has to be extracted from the game files.

use std::sync::{Arc, Mutex};

use image::{Rgba, RgbaImage};
use ro_next_interface::skin::Slice;
use serde::{Deserialize, Serialize};

use crate::graphics::Texture;
use crate::loaders::{ImageType, TextureLoader};

/// Directory of the classic interface textures inside `data/texture`.
const CLASSIC_INTERFACE: &str = "유저인터페이스";

/// Identifier of a skin texture.
///
/// This is the image handle the interface theme stores for a skin element. The
/// theme decides *which* images are used for which interface part, the renderer
/// decides *where* the image comes from and how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkinImage {
    /// Nine slice window frame and background.
    WindowFrame,
    /// Three slice title bar.
    WindowTitleBar,
    /// Close button (normal).
    WindowCloseButton,
    /// Close button (hovered).
    WindowCloseButtonHovered,
    /// Three slice button (normal).
    ButtonNormal,
    /// Three slice button (hovered).
    ButtonHovered,
    /// Three slice button (pressed).
    ButtonPressed,
    /// Unchecked toggle/checkbox.
    CheckboxUnchecked,
    /// Checked toggle/checkbox.
    CheckboxChecked,
    /// Nine slice text input box.
    TextBox,
    /// Plain 2019-style window panel: white fill with a one pixel border
    /// (generated at runtime, the official client draws it with CSS).
    Panel,
    /// Inventory content background (`basic_interface/itemwin_mid.bmp`).
    InventoryPanel,
    /// Equipment window background (`basic_interface/equipwin_bg.bmp`).
    EquipmentPanel,
    /// Status / character info background (`basic_interface/statwin_bg.bmp`).
    StatusPanel,
    /// Chat window background (`basic_interface/chatwin0_bg.bmp`).
    ChatPanel,
    /// Horizontal interface bar (`basic_interface/btnbar_mid2.bmp`) used by the
    /// inventory tab strip and footer.
    TabBar,
    /// Inventory footer drop-lock icon, unlocked.
    InventoryDropLockOff,
    /// Inventory footer drop-lock icon, locked.
    InventoryDropLockOn,
    /// Inventory footer item-compare icon, disabled.
    InventoryCompareOff,
    /// Inventory footer item-compare icon, enabled.
    InventoryCompareOn,
    /// Inventory footer item-sort icon.
    InventorySort,
    /// Vending shop editor "OK" button (normal).
    VendingOk,
    /// Vending shop editor "OK" button (hovered).
    VendingOkHovered,
    /// Vending shop editor "Cancel" button (normal).
    VendingCancel,
    /// Vending shop editor "Cancel" button (hovered).
    VendingCancelHovered,
    /// Bottom-right resize grip of the vending cart window (`btn_resize.bmp`).
    VendingResize,
    /// Close button of the vending shop window (normal).
    VendingClose,
    /// Close button of the vending shop window (hovered).
    VendingCloseHovered,
    /// Homunculus info window background (`basic_interface/homuninfo_bg.bmp`),
    /// cropped below the 17 pixel title bar that the bitmap draws itself (the
    /// RO-Next window frame draws its own title bar above the content).
    HomunculusPanel,
    /// Homunculus delete/vaporize button (`btn_del.bmp`).
    HomunculusDelete,
    /// Homunculus delete/vaporize button, hovered (`btn_del_a.bmp`).
    HomunculusDeleteHovered,
    /// Homunculus skill list button (`btn_skill.bmp`).
    HomunculusSkill,
    /// Homunculus skill list button, hovered (`btn_skill_a.bmp`).
    HomunculusSkillHovered,
    /// Homunculus feed button (`btn_feed.bmp`).
    HomunculusFeed,
    /// Homunculus feed button, hovered (`btn_feed_a.bmp`).
    HomunculusFeedHovered,
    /// Homunculus rename button (`btn_rewrite.bmp`).
    HomunculusRename,
    /// Homunculus rename button, hovered (`btn_rewrite_a.bmp`).
    HomunculusRenameHovered,
    /// Homunculus HP/SP gauge fill, red (low HP).
    HomunculusGaugeRedLeft,
    HomunculusGaugeRedMid,
    HomunculusGaugeRedRight,
    /// Homunculus HP/SP gauge fill, blue (normal).
    HomunculusGaugeBlueLeft,
    HomunculusGaugeBlueMid,
    HomunculusGaugeBlueRight,
}

impl SkinImage {
    /// Size of the atlas in pixels, used to lay out the stitched pieces.
    fn atlas_size(self) -> Option<(u32, u32)> {
        match self {
            Self::WindowFrame => Some((42, 42)),
            Self::WindowTitleBar => Some((36, 17)),
            Self::WindowCloseButton | Self::WindowCloseButtonHovered => None,
            Self::ButtonNormal | Self::ButtonHovered | Self::ButtonPressed => Some((18, 20)),
            Self::CheckboxUnchecked | Self::CheckboxChecked => None,
            Self::TextBox => Some((8, 8)),
            // Generated in [`build_panel`], no archive texture.
            Self::Panel => None,
            // Per-window panels are single archive textures, not atlases.
            Self::InventoryPanel
            | Self::EquipmentPanel
            | Self::StatusPanel
            | Self::ChatPanel
            | Self::TabBar
            | Self::InventoryDropLockOff
            | Self::InventoryDropLockOn
            | Self::InventoryCompareOff
            | Self::InventoryCompareOn
            | Self::InventorySort
            | Self::VendingOk
            | Self::VendingOkHovered
            | Self::VendingCancel
            | Self::VendingCancelHovered
            | Self::VendingResize
            | Self::VendingClose
            | Self::VendingCloseHovered
            | Self::HomunculusPanel
            | Self::HomunculusDelete
            | Self::HomunculusDeleteHovered
            | Self::HomunculusSkill
            | Self::HomunculusSkillHovered
            | Self::HomunculusFeed
            | Self::HomunculusFeedHovered
            | Self::HomunculusRename
            | Self::HomunculusRenameHovered
            | Self::HomunculusGaugeRedLeft
            | Self::HomunculusGaugeRedMid
            | Self::HomunculusGaugeRedRight
            | Self::HomunculusGaugeBlueLeft
            | Self::HomunculusGaugeBlueMid
            | Self::HomunculusGaugeBlueRight => None,
        }
    }
}

/// The textures of the classic interface skin.
///
/// The textures are created lazily on first use, so a client that plays with
/// the default theme never pays for loading the classic interface textures.
pub struct SkinTextures {
    texture_loader: Arc<TextureLoader>,
    inner: Mutex<Option<SkinTexturesInner>>,
}

/// The loaded skin textures.
struct SkinTexturesInner {
    window_frame: Option<Arc<Texture>>,
    window_title_bar: Option<Arc<Texture>>,
    window_close_button: Option<Arc<Texture>>,
    window_close_button_hovered: Option<Arc<Texture>>,
    button_normal: Option<Arc<Texture>>,
    button_hovered: Option<Arc<Texture>>,
    button_pressed: Option<Arc<Texture>>,
    checkbox_unchecked: Option<Arc<Texture>>,
    checkbox_checked: Option<Arc<Texture>>,
    text_box: Option<Arc<Texture>>,
    panel: Option<Arc<Texture>>,
    inventory_panel: Option<Arc<Texture>>,
    inventory_drop_lock_off: Option<Arc<Texture>>,
    inventory_drop_lock_on: Option<Arc<Texture>>,
    inventory_compare_off: Option<Arc<Texture>>,
    inventory_compare_on: Option<Arc<Texture>>,
    inventory_sort: Option<Arc<Texture>>,
    vending_ok: Option<Arc<Texture>>,
    vending_ok_hovered: Option<Arc<Texture>>,
    vending_cancel: Option<Arc<Texture>>,
    vending_cancel_hovered: Option<Arc<Texture>>,
    vending_resize: Option<Arc<Texture>>,
    vending_close: Option<Arc<Texture>>,
    vending_close_hovered: Option<Arc<Texture>>,
    equipment_panel: Option<Arc<Texture>>,
    status_panel: Option<Arc<Texture>>,
    chat_panel: Option<Arc<Texture>>,
    tab_bar: Option<Arc<Texture>>,
    homunculus_panel: Option<Arc<Texture>>,
    homunculus_delete: Option<Arc<Texture>>,
    homunculus_delete_hovered: Option<Arc<Texture>>,
    homunculus_skill: Option<Arc<Texture>>,
    homunculus_skill_hovered: Option<Arc<Texture>>,
    homunculus_feed: Option<Arc<Texture>>,
    homunculus_feed_hovered: Option<Arc<Texture>>,
    homunculus_rename: Option<Arc<Texture>>,
    homunculus_rename_hovered: Option<Arc<Texture>>,
    homunculus_gauge_red_left: Option<Arc<Texture>>,
    homunculus_gauge_red_mid: Option<Arc<Texture>>,
    homunculus_gauge_red_right: Option<Arc<Texture>>,
    homunculus_gauge_blue_left: Option<Arc<Texture>>,
    homunculus_gauge_blue_mid: Option<Arc<Texture>>,
    homunculus_gauge_blue_right: Option<Arc<Texture>>,
}

impl SkinTextures {
    /// Create the (lazily loaded) classic skin textures.
    pub fn new(texture_loader: Arc<TextureLoader>) -> Self {
        Self {
            texture_loader,
            inner: Mutex::new(None),
        }
    }

    /// Get the texture for a skin image, loading the textures on first use.
    pub fn get(&self, image: SkinImage) -> Option<Arc<Texture>> {
        let mut inner = self.inner.lock().unwrap();

        if inner.is_none() {
            *inner = Some(SkinTexturesInner::new(&self.texture_loader));
        }

        inner.as_ref().unwrap().get(image)
    }
}

impl SkinTexturesInner {
    fn new(texture_loader: &TextureLoader) -> Self {
        crate::logging::log_trace!("skin: building classic skin textures (lazy first use)");

        let textures = Self {
            window_frame: build_atlas(texture_loader, SkinImage::WindowFrame, &[
                "sysbox_lu.bmp",
                "sysbox_mu.bmp",
                "sysbox_ru.bmp",
                "sysbox_lm.bmp",
                "sysbox_bg.bmp",
                "sysbox_rm.bmp",
                "sysbox_ld.bmp",
                "sysbox_md.bmp",
                "sysbox_rd.bmp",
            ]),
            window_title_bar: build_atlas(texture_loader, SkinImage::WindowTitleBar, &[
                "basic_interface\\titlebar_left.bmp",
                "basic_interface\\titlebar_mid.bmp",
                "basic_interface\\titlebar_right.bmp",
            ]),
            window_close_button: load(texture_loader, "basic_interface\\sys_close_off.bmp"),
            window_close_button_hovered: load(texture_loader, "basic_interface\\sys_close_on.bmp"),
            button_normal: build_atlas(texture_loader, SkinImage::ButtonNormal, &[
                "basic_interface\\btn_out_left.bmp",
                "basic_interface\\btn_out_mid.bmp",
                "basic_interface\\btn_out_right.bmp",
            ]),
            button_hovered: build_atlas(texture_loader, SkinImage::ButtonHovered, &[
                "basic_interface\\btn_over_left.bmp",
                "basic_interface\\btn_over_mid.bmp",
                "basic_interface\\btn_over_right.bmp",
            ]),
            button_pressed: build_atlas(texture_loader, SkinImage::ButtonPressed, &[
                "basic_interface\\btn_press_left.bmp",
                "basic_interface\\btn_press_mid.bmp",
                "basic_interface\\btn_press_right.bmp",
            ]),
            checkbox_unchecked: load(texture_loader, "checkbox_0.bmp"),
            checkbox_checked: load(texture_loader, "checkbox_1.bmp"),
            text_box: build_text_box(texture_loader),
            panel: build_panel(texture_loader),
            inventory_panel: load(texture_loader, "basic_interface\\itemwin_mid.bmp"),
            inventory_drop_lock_off: load(texture_loader, "inventory\\item_drop_lock_off.bmp"),
            inventory_drop_lock_on: load(texture_loader, "inventory\\item_drop_lock_on.bmp"),
            inventory_compare_off: load(texture_loader, "inventory\\item_compare_off.bmp"),
            inventory_compare_on: load(texture_loader, "inventory\\item_compare_on.bmp"),
            inventory_sort: load(texture_loader, "inventory\\bt_sort.bmp"),
            vending_ok: load(texture_loader, "btn_ok.bmp"),
            vending_ok_hovered: load(texture_loader, "btn_ok_a.bmp"),
            vending_cancel: load(texture_loader, "btn_cancel.bmp"),
            vending_cancel_hovered: load(texture_loader, "btn_cancel_a.bmp"),
            vending_resize: load(texture_loader, "btn_resize.bmp"),
            vending_close: load(texture_loader, "btn_close.bmp"),
            vending_close_hovered: load(texture_loader, "btn_close_a.bmp"),
            equipment_panel: load(texture_loader, "basic_interface\\equipwin_bg.bmp"),
            status_panel: load(texture_loader, "basic_interface\\statwin_bg.bmp"),
            chat_panel: load(texture_loader, "basic_interface\\chatwin0_bg.bmp"),
            tab_bar: load(texture_loader, "basic_interface\\btnbar_mid2.bmp"),
            homunculus_panel: build_homunculus_panel(texture_loader),
            homunculus_delete: load(texture_loader, "btn_del.bmp"),
            homunculus_delete_hovered: load(texture_loader, "btn_del_a.bmp"),
            homunculus_skill: load(texture_loader, "btn_skill.bmp"),
            homunculus_skill_hovered: load(texture_loader, "btn_skill_a.bmp"),
            homunculus_feed: load(texture_loader, "btn_feed.bmp"),
            homunculus_feed_hovered: load(texture_loader, "btn_feed_a.bmp"),
            homunculus_rename: load(texture_loader, "btn_rewrite.bmp"),
            homunculus_rename_hovered: load(texture_loader, "btn_rewrite_a.bmp"),
            homunculus_gauge_red_left: load(texture_loader, "basic_interface\\gzered_left.bmp"),
            homunculus_gauge_red_mid: load(texture_loader, "basic_interface\\gzered_mid.bmp"),
            homunculus_gauge_red_right: load(texture_loader, "basic_interface\\gzered_right.bmp"),
            homunculus_gauge_blue_left: load(texture_loader, "basic_interface\\gzeblue_left.bmp"),
            homunculus_gauge_blue_mid: load(texture_loader, "basic_interface\\gzeblue_mid.bmp"),
            homunculus_gauge_blue_right: load(texture_loader, "basic_interface\\gzeblue_right.bmp"),
        };

        crate::logging::log_trace!("skin: classic skin textures built");

        textures
    }

    fn get(&self, image: SkinImage) -> Option<Arc<Texture>> {
        match image {
            SkinImage::WindowFrame => self.window_frame.clone(),
            SkinImage::WindowTitleBar => self.window_title_bar.clone(),
            SkinImage::WindowCloseButton => self.window_close_button.clone(),
            SkinImage::WindowCloseButtonHovered => self.window_close_button_hovered.clone(),
            SkinImage::ButtonNormal => self.button_normal.clone(),
            SkinImage::ButtonHovered => self.button_hovered.clone(),
            SkinImage::ButtonPressed => self.button_pressed.clone(),
            SkinImage::CheckboxUnchecked => self.checkbox_unchecked.clone(),
            SkinImage::CheckboxChecked => self.checkbox_checked.clone(),
            SkinImage::TextBox => self.text_box.clone(),
            SkinImage::Panel => self.panel.clone(),
            SkinImage::InventoryPanel => self.inventory_panel.clone(),
            SkinImage::InventoryDropLockOff => self.inventory_drop_lock_off.clone(),
            SkinImage::InventoryDropLockOn => self.inventory_drop_lock_on.clone(),
            SkinImage::InventoryCompareOff => self.inventory_compare_off.clone(),
            SkinImage::InventoryCompareOn => self.inventory_compare_on.clone(),
            SkinImage::InventorySort => self.inventory_sort.clone(),
            SkinImage::VendingOk => self.vending_ok.clone(),
            SkinImage::VendingOkHovered => self.vending_ok_hovered.clone(),
            SkinImage::VendingCancel => self.vending_cancel.clone(),
            SkinImage::VendingCancelHovered => self.vending_cancel_hovered.clone(),
            SkinImage::VendingResize => self.vending_resize.clone(),
            SkinImage::VendingClose => self.vending_close.clone(),
            SkinImage::VendingCloseHovered => self.vending_close_hovered.clone(),
            SkinImage::EquipmentPanel => self.equipment_panel.clone(),
            SkinImage::StatusPanel => self.status_panel.clone(),
            SkinImage::ChatPanel => self.chat_panel.clone(),
            SkinImage::TabBar => self.tab_bar.clone(),
            SkinImage::HomunculusPanel => self.homunculus_panel.clone(),
            SkinImage::HomunculusDelete => self.homunculus_delete.clone(),
            SkinImage::HomunculusDeleteHovered => self.homunculus_delete_hovered.clone(),
            SkinImage::HomunculusSkill => self.homunculus_skill.clone(),
            SkinImage::HomunculusSkillHovered => self.homunculus_skill_hovered.clone(),
            SkinImage::HomunculusFeed => self.homunculus_feed.clone(),
            SkinImage::HomunculusFeedHovered => self.homunculus_feed_hovered.clone(),
            SkinImage::HomunculusRename => self.homunculus_rename.clone(),
            SkinImage::HomunculusRenameHovered => self.homunculus_rename_hovered.clone(),
            SkinImage::HomunculusGaugeRedLeft => self.homunculus_gauge_red_left.clone(),
            SkinImage::HomunculusGaugeRedMid => self.homunculus_gauge_red_mid.clone(),
            SkinImage::HomunculusGaugeRedRight => self.homunculus_gauge_red_right.clone(),
            SkinImage::HomunculusGaugeBlueLeft => self.homunculus_gauge_blue_left.clone(),
            SkinImage::HomunculusGaugeBlueMid => self.homunculus_gauge_blue_mid.clone(),
            SkinImage::HomunculusGaugeBlueRight => self.homunculus_gauge_blue_right.clone(),
        }
    }
}

/// Load a single interface texture from the game archives.
fn load(texture_loader: &TextureLoader, name: &str) -> Option<Arc<Texture>> {
    let path = format!("{CLASSIC_INTERFACE}\\{name}");

    crate::logging::log_trace!("skin: loading skin texture {}", path);

    match texture_loader.get_or_load(&path, ImageType::Color) {
        Ok(texture) => {
            let size = texture.get_size();
            crate::logging::log_debug!("skin: loaded {} ({}x{})", path, size.width, size.height);
            Some(texture)
        }
        Err(error) => {
            crate::logging::log_warn!("skin: failed to load skin texture {}: {:?}", path, error);
            None
        }
    }
}

/// Load the official homunculus info window background and crop the title bar
/// that the bitmap draws itself.
///
/// `homuninfo_bg.bmp` is 280x180 and starts with a 16 pixel blue title strip
/// followed by a one pixel separator. The RO-Next window frame draws its own
/// title bar above the content, so only rows 17..180 are kept.
fn build_homunculus_panel(texture_loader: &TextureLoader) -> Option<Arc<Texture>> {
    const TITLE_ROWS: u32 = 17;
    let path = format!("{CLASSIC_INTERFACE}\\basic_interface\\homuninfo_bg.bmp");

    let Ok((image, _)) = texture_loader.load_texture_data(&path) else {
        crate::logging::log_warn!("skin: failed to load skill texture {}", path);
        return None;
    };

    if image.height() <= TITLE_ROWS {
        return None;
    }

    let cropped = image::imageops::crop_imm(&image, 0, TITLE_ROWS, image.width(), image.height() - TITLE_ROWS).to_image();

    crate::logging::log_debug!("skin: loaded {} ({}x{})", path, image.width(), cropped.height());

    Some(texture_loader.create_color("classic skin homunculus panel", cropped, true))
}

/// Load a texture and stitch several equally sized pieces into one atlas.
///
/// The pieces are assumed to be laid out in a single row (three slice images)
/// or in a three by three grid (nine slice images). The size of the atlas is
/// derived from the first piece, which means that all pieces have to share the
/// same dimensions (which is the case for the classic interface textures).
fn build_atlas(texture_loader: &TextureLoader, image: SkinImage, pieces: &[&str]) -> Option<Arc<Texture>> {
    let (atlas_width, atlas_height) = image.atlas_size()?;
    let mut atlas = RgbaImage::new(atlas_width, atlas_height);

    let piece_count = pieces.len();
    let columns = match piece_count {
        3 => 3,
        9 => 3,
        _ => return None,
    };
    let rows = piece_count / columns;
    let piece_width = atlas_width / columns as u32;
    let piece_height = atlas_height / rows as u32;

    for (index, piece) in pieces.iter().enumerate() {
        let path = format!("{CLASSIC_INTERFACE}\\{piece}");

        crate::logging::log_trace!(
            "skin: loading atlas piece {} ({}/{}) for {:?}",
            path,
            index + 1,
            piece_count,
            image
        );

        let Ok((piece_image, _)) = texture_loader.load_texture_data(&path) else {
            crate::logging::log_warn!("skin: failed to load atlas piece {}, dropping atlas {:?}", path, image);
            return None;
        };

        let piece_image = resize_to(piece_image, piece_width, piece_height)?;

        let column = (index % columns) as u32;
        let row = (index / columns) as u32;

        copy_into(&mut atlas, &piece_image, column * piece_width, row * piece_height);
    }

    // The classic windows have a thin dark outline around the otherwise very light
    // frame. The classic texture set doesn't contain that line as a separate image,
    // so draw it into the outer ring of the frame atlas (the outer ring of the
    // nine slice ends up exactly on the window border).
    if image == SkinImage::WindowFrame {
        outline_atlas(&mut atlas);
    }

    Some(texture_loader.create_color("classic skin atlas", atlas, true))
}

/// Generate the classic text input box texture.
///
/// The classic client doesn't ship a texture for text boxes (it draws them with
/// a one pixel border), so we generate a small nine slice that mimics its
/// sunken look.
fn build_text_box(texture_loader: &TextureLoader) -> Option<Arc<Texture>> {
    const SIZE: u32 = 8;

    let mut image = RgbaImage::from_pixel(SIZE, SIZE, Rgba([255, 255, 255, 255]));
    let border = Rgba([123, 123, 123, 255]);
    let highlight = Rgba([255, 255, 255, 255]);
    let shadow = Rgba([188, 188, 188, 255]);

    for i in 0..SIZE {
        image.put_pixel(0, i, border);
        image.put_pixel(i, 0, border);
        image.put_pixel(SIZE - 1, i, border);
        image.put_pixel(i, SIZE - 1, border);
    }

    // Inner bevel: light on the top/left, dark on the bottom/right.
    for i in 1..SIZE - 1 {
        image.put_pixel(1, i, highlight);
        image.put_pixel(i, 1, highlight);
        image.put_pixel(SIZE - 2, i, shadow);
        image.put_pixel(i, SIZE - 2, shadow);
    }

    Some(texture_loader.create_color("classic skin text box", image, true))
}

/// Generate the modern Ragnarok Online window panel.
///
/// The 2019 windows are not drawn with the old `sysbox` frame anymore: the
/// client draws a white panel with a one pixel border (CSS `border: 1px solid
/// #ccc` and `border-radius: 3px`) under a `titlebar_mid` strip. The corners
/// are cut so the nine slice keeps the rounded look.
fn build_panel(texture_loader: &TextureLoader) -> Option<Arc<Texture>> {
    const SIZE: u32 = 8;
    const BORDER: Rgba<u8> = Rgba([204, 204, 204, 255]);
    const FILL: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const CORNER: Rgba<u8> = Rgba([0, 0, 0, 0]);

    let mut image = RgbaImage::from_pixel(SIZE, SIZE, FILL);

    for i in 0..SIZE {
        image.put_pixel(0, i, BORDER);
        image.put_pixel(i, 0, BORDER);
        image.put_pixel(SIZE - 1, i, BORDER);
        image.put_pixel(i, SIZE - 1, BORDER);
    }

    for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
        image.put_pixel(x, y, CORNER);
    }

    Some(texture_loader.create_color("classic skin panel", image, true))
}

/// Resize an image to the given size, returning `None` if the image is empty.
fn resize_to(image: RgbaImage, width: u32, height: u32) -> Option<RgbaImage> {
    if image.width() == 0 || image.height() == 0 {
        return None;
    }

    if image.width() == width && image.height() == height {
        return Some(image);
    }

    Some(image::imageops::resize(
        &image,
        width,
        height,
        image::imageops::FilterType::Nearest,
    ))
}

/// Draw a one pixel dark outline around the outer ring of an atlas.
fn outline_atlas(image: &mut RgbaImage) {
    const OUTLINE: Rgba<u8> = Rgba([24, 24, 24, 255]);

    let width = image.width();
    let height = image.height();

    for x in 0..width {
        image.put_pixel(x, 0, OUTLINE);
        image.put_pixel(x, height - 1, OUTLINE);
    }

    for y in 0..height {
        image.put_pixel(0, y, OUTLINE);
        image.put_pixel(width - 1, y, OUTLINE);
    }
}

/// Copy a piece of an atlas into the destination image.
fn copy_into(atlas: &mut RgbaImage, piece: &RgbaImage, offset_x: u32, offset_y: u32) {
    for y in 0..piece.height() {
        for x in 0..piece.width() {
            let pixel = *piece.get_pixel(x, y);
            atlas.put_pixel(offset_x + x, offset_y + y, pixel);
        }
    }
}

/// A piece of a nine slice image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlicePiece {
    /// Position of the piece relative to the top left corner of the target
    /// area.
    pub position: (f32, f32),
    /// Size of the piece.
    pub size: (f32, f32),
    /// Normalized position of the piece inside the texture.
    pub texture_position: (f32, f32),
    /// Normalized size of the piece inside the texture.
    pub texture_size: (f32, f32),
}

/// Split a nine slice into the individual pieces that have to be drawn.
///
/// The insets of the slice are clamped to both the texture and the target size,
/// pieces that would end up empty are omitted. A slice without insets results
/// in a single piece that stretches the whole texture over the whole area.
pub fn nine_slice_pieces(area_size: (f32, f32), slices: Slice, texture_size: (f32, f32)) -> Vec<SlicePiece> {
    let (width, height) = texture_size;
    let (area_width, area_height) = area_size;

    if width <= 0.0 || height <= 0.0 || area_width <= 0.0 || area_height <= 0.0 {
        return Vec::new();
    }

    if slices.is_none() {
        return vec![SlicePiece {
            position: (0.0, 0.0),
            size: area_size,
            texture_position: (0.0, 0.0),
            texture_size: (1.0, 1.0),
        }];
    }

    // Clamp the insets so that opposite sides can never overlap.
    let left = slices.left.clamp(0.0, width);
    let right = slices.right.clamp(0.0, width - left);
    let top = slices.top.clamp(0.0, height);
    let bottom = slices.bottom.clamp(0.0, height - top);

    let source_columns = [(0.0, left), (left, width - right), (width - right, width)];
    let source_rows = [(0.0, top), (top, height - bottom), (height - bottom, height)];
    let destination_columns = [(0.0, left), (left, area_width - right), (area_width - right, area_width)];
    let destination_rows = [(0.0, top), (top, area_height - bottom), (area_height - bottom, area_height)];

    let mut pieces = Vec::with_capacity(9);

    for (row, (source_top, source_bottom)) in source_rows.iter().enumerate() {
        for (column, (source_left, source_right)) in source_columns.iter().enumerate() {
            let (destination_left, destination_right) = destination_columns[column];
            let (destination_top, destination_bottom) = destination_rows[row];

            let piece_width = destination_right - destination_left;
            let piece_height = destination_bottom - destination_top;

            // Skip empty pieces (this happens when the target area is smaller than the
            // slice insets).
            if piece_width <= 0.0 || piece_height <= 0.0 {
                continue;
            }

            pieces.push(SlicePiece {
                position: (destination_left, destination_top),
                size: (piece_width, piece_height),
                texture_position: (source_left / width, source_top / height),
                texture_size: ((source_right - source_left) / width, (source_bottom - source_top) / height),
            });
        }
    }

    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_slices_the_whole_texture_is_stretched() {
        let pieces = nine_slice_pieces((100.0, 50.0), Slice::NONE, (42.0, 42.0));

        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].position, (0.0, 0.0));
        assert_eq!(pieces[0].size, (100.0, 50.0));
        assert_eq!(pieces[0].texture_position, (0.0, 0.0));
        assert_eq!(pieces[0].texture_size, (1.0, 1.0));
    }

    #[test]
    fn uniform_slices_result_in_nine_pieces() {
        let pieces = nine_slice_pieces((100.0, 100.0), Slice::uniform(14.0), (42.0, 42.0));

        assert_eq!(pieces.len(), 9);

        // The top left corner is not stretched.
        assert_eq!(pieces[0].position, (0.0, 0.0));
        assert_eq!(pieces[0].size, (14.0, 14.0));
        assert_eq!(pieces[0].texture_position, (0.0, 0.0));
        assert!((pieces[0].texture_size.0 - 14.0 / 42.0).abs() < f32::EPSILON);

        // The top edge is stretched horizontally.
        assert_eq!(pieces[1].position, (14.0, 0.0));
        assert_eq!(pieces[1].size, (72.0, 14.0));
        assert!((pieces[1].texture_position.0 - 14.0 / 42.0).abs() < f32::EPSILON);

        // The bottom right corner is at the end of both the area and the texture.
        let last = pieces[8];
        assert_eq!(last.position, (86.0, 86.0));
        assert_eq!(last.size, (14.0, 14.0));
        assert!((last.texture_position.0 - 28.0 / 42.0).abs() < f32::EPSILON);
        assert!((last.texture_size.0 - 14.0 / 42.0).abs() < f32::EPSILON);
    }

    #[test]
    fn horizontal_slices_result_in_three_pieces() {
        let pieces = nine_slice_pieces((50.0, 20.0), Slice::horizontal(6.0, 6.0), (18.0, 20.0));

        assert_eq!(pieces.len(), 3);
        assert_eq!(pieces[0].size, (6.0, 20.0));
        assert_eq!(pieces[1].position, (6.0, 0.0));
        assert_eq!(pieces[1].size, (38.0, 20.0));
        assert_eq!(pieces[2].position, (44.0, 0.0));
    }

    #[test]
    fn degenerate_pieces_are_skipped_if_the_area_is_too_small() {
        // The area is smaller than the sum of the slice insets.
        let pieces = nine_slice_pieces((10.0, 10.0), Slice::uniform(14.0), (42.0, 42.0));

        for piece in &pieces {
            assert!(piece.size.0 > 0.0);
            assert!(piece.size.1 > 0.0);
        }
    }
}
