//! Homunculus windows.
//!
//! `HomunculusWindow` reproduces the official 2019 homunculus info window
//! (`UIHomunInfoWnd`): the `basic_interface/homuninfo_bg.bmp` panel with the
//! Atk/Matk/Hit/Critical/Def/Mdef/Flee/Aspd stat column, the HP/SP gauges, the
//! EXP and hunger bars, the intimacy grade line, the editable name and the
//! official bitmap buttons (`btn_rewrite`, `btn_del`, `btn_skill`,
//! `btn_feed`) plus the auto-feed checkbox.
//!
//! `HomunculusSkillWindow` is the separate skill list window that the official
//! client opens from the `btn_skill` button.
//!
//! The server sends the skill list (`ZC_HOSKILLINFO_LIST` 0x0235), the updates
//! (`ZC_HOSKILLINFO_UPDATE` 0x0239) and the homunculus actor id / hunger /
//! intimacy (`ZC_CHANGESTATE_MER` 0x0230). The dedicated commands use the 2019
//! packets: `CZ_HOMUN_ATTACK` 0x0233, `CZ_REQUEST_MOVETOOWNER` 0x0234,
//! `CZ_CHANGE_HOMUN_NAME` 0x0231, `CZ_COMMAND_MER` 0x022D and `CZ_CONFIG`
//! 0x02D8.

use ragnarok_packets::{SkillId, SkillLevel, SkillType};
use ro_next_interface::components::text_box::DefaultHandler;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::{Element, ElementBox};
use ro_next_interface::event::{ClickHandler, EventQueue};
use ro_next_interface::layout::MouseButton;
use ro_next_interface::layout::area::{Area, PartialArea};
use ro_next_interface::layout::{Resolver, Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::{HorizontalAlignment, VerticalAlignment};
use ro_next_interface::skin::Slice;
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::State;

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::{FontSize, OverflowBehavior};
use crate::renderer::skin::SkinImage;
use crate::state::companion::{CompanionPathExt, HomunculusInfo};
use crate::state::theme::{ColorTokensPathExt, DesignTokensPathExt, InterfaceThemePathExt, InterfaceThemeType};
use crate::state::{ClientState, ClientStatePathExt, client_state, client_theme};

// ---------------------------------------------------------------------------
// Layout constants
//
// The official `UIHomunInfoWnd::Paint` coordinates are relative to a 280x180
// background that starts with its own 17 pixel title strip. The RO-Next window
// frame draws the title bar itself, so the background is cropped at row 17 and
// every y coordinate below is the official one minus 17.
// ---------------------------------------------------------------------------

/// Width of the official panel (and of the window content).
const CONTENT_WIDTH: f32 = 280.0;
/// Height of the content: 163 px cropped background + 28 px white strip below
/// it for the auto-feed explanation (the official window is 208 px tall
/// including its own 17 px title bar).
const CONTENT_HEIGHT: f32 = 191.0;
/// Height of the cropped background image.
const PANEL_HEIGHT: f32 = 163.0;
/// Top of the white rounded area at the bottom (official `height - 40`).
const WHITE_STRIP_TOP: f32 = 151.0;

const NAME_LABEL: (f32, f32) = (100.0, 7.0);
const NAME_EDIT: (f32, f32, f32, f32) = (135.0, 5.0, 80.0, 16.0);
const RENAME_BUTTON: (f32, f32, f32, f32) = (232.0, 4.0, 42.0, 20.0);
const LEVEL_LABEL: (f32, f32) = (100.0, 30.0);
const LEVEL_VALUE: (f32, f32) = (135.0, 30.0);

/// Right edge of the eight stat values and their top coordinates.
const STAT_VALUE_RIGHT: f32 = 79.0;
const STAT_VALUE_TOPS: [f32; 8] = [7.0, 25.0, 43.0, 61.0, 79.0, 97.0, 115.0, 133.0];
const STAT_VALUE_HEIGHT: f32 = 14.0;

/// HP and SP gauges (the background bitmap already draws their empty frame at
/// exactly these positions: 85x9 at x=117).
const HP_GAUGE: (f32, f32) = (117.0, 56.0);
const SP_GAUGE: (f32, f32) = (117.0, 71.0);
const GAUGE_WIDTH: f32 = 85.0;
const GAUGE_HEIGHT: f32 = 9.0;

const EXP_LABEL: (f32, f32) = (100.0, 88.0);
const EXP_MAX_VALUE_RIGHT: f32 = 205.0;
const EXP_BAR: (f32, f32, f32, f32) = (101.0, 102.0, 102.0, 6.0);
const HUNGER_LABEL: (f32, f32) = (100.0, 114.0);
const HUNGER_VALUE_RIGHT: f32 = 200.0;
const HUNGER_BAR: (f32, f32, f32, f32) = (101.0, 128.0, 102.0, 6.0);
const INTIMACY_LABEL: (f32, f32) = (100.0, 142.0);
const INTIMACY_COLON: (f32, f32) = (152.0, 142.0);
const INTIMACY_VALUE: (f32, f32) = (160.0, 142.0);

const DELETE_BUTTON: (f32, f32, f32, f32) = (187.0, 27.0, 42.0, 20.0);
const SKILL_BUTTON: (f32, f32, f32, f32) = (232.0, 27.0, 42.0, 20.0);
const FEED_BUTTON: (f32, f32, f32, f32) = (210.0, 88.0, 64.0, 20.0);
const AUTO_FEED_CHECKBOX: (f32, f32, f32, f32) = (210.0, 125.0, 10.0, 10.0);
const AUTO_FEED_LABEL: (f32, f32) = (225.0, 119.0);

const WHITE: Color = Color::WHITE;
const TEXT_COLOR: Color = Color::rgb_u8(0, 0, 0);
const GAUGE_TEXT_COLOR: Color = Color::rgb_u8(255, 255, 255);
const BAR_BACKGROUND: Color = Color::rgb_u8(70, 70, 70);
const EXP_BAR_FILL: Color = Color::rgb_u8(0, 180, 0);
const HUNGER_BAR_FILL: Color = Color::rgb_u8(220, 180, 0);
const LOW_BAR_FILL: Color = Color::rgb_u8(200, 0, 0);

/// Official intimacy grade labels (msgstringtable 1022, 1021, 672, 673, 669,
/// 674, 675) using the same 0..=1000 thresholds as `UIHomunInfoWnd::Paint`.
fn intimacy_grade(intimacy: u16) -> &'static str {
    match intimacy {
        0..=3 => "Hate with a Passion",
        4..=10 => "Hate",
        11..=100 => "Awkward",
        101..=250 => "Shy",
        251..=750 => "Neutral",
        751..=910 => "Cordial",
        _ => "Loyal",
    }
}

/// Official client skill names for the homunculus skill range.
///
/// The server sends the Aegis name (`HAMI_CASTLE`, ...) in
/// `ZC_HOSKILLINFO_LIST`; the official client shows its own localized name
/// ("Castling"). The names below are the English skill descriptions from the
/// server database, which match the client's skill table.
fn skill_display_name<'a>(skill_id: SkillId, fallback: &'a str) -> &'a str {
    match skill_id.0 {
        8001 => "Healing Touch",
        8002 => "Avoid",
        8003 => "Brain Surgery",
        8004 => "Change",
        8005 => "Castling",
        8006 => "Defense",
        8007 => "Adamantium Skin",
        8008 => "Bloodlust",
        8009 => "Moonlight",
        8010 => "Fleeting Move",
        8011 => "Speed",
        8012 => "S.B.R.44",
        8013 => "Caprice",
        8014 => "Benediction of Chaos",
        8015 => "Instruct",
        8016 => "Bio Explosion",
        8018 => "Summon Legion",
        8019 => "Needle of Paralyze",
        8020 => "Poison Mist",
        8021 => "Pain Killer",
        8022 => "Light of Regene",
        8023 => "Overed Boost",
        8024 => "Eraser Cutter",
        8025 => "Xeno Slasher",
        8026 => "Silent Breeze",
        8027 => "Style Change",
        8028 => "Sonic Claw",
        8029 => "Silver Bain Rush",
        8030 => "Midnight Frenzy",
        8031 => "Steel Horn",
        8032 => "Golden Heel",
        8033 => "Stone Wall",
        8034 => "Holy Pole",
        8035 => "Attack Mode",
        8036 => "Tinder Breaker",
        8037 => "Continual Break Combo",
        8038 => "Eternal Quick Combo",
        8039 => "Magma Flow",
        8040 => "Granitic Armor",
        8041 => "Lava Slide",
        8042 => "Pyroclastic",
        8043 => "Volcanic Ash",
        _ => fallback,
    }
}

fn area_at(area: Area, (x, y): (f32, f32)) -> Area {
    Area {
        left: area.left + x,
        top: area.top + y,
        width: 80.0,
        height: 16.0,
    }
}

fn rect_at(area: Area, (x, y, width, height): (f32, f32, f32, f32)) -> Area {
    Area {
        left: area.left + x,
        top: area.top + y,
        width,
        height,
    }
}

// ---------------------------------------------------------------------------
// Panel element
// ---------------------------------------------------------------------------

/// Text box focus id of the homunculus name edit.
pub struct HomunculusRenameFocus;

/// Custom element that draws the official homunculus panel.
///
/// The background image itself is drawn by the theme panel (see
/// `WindowClass::Homunculus` in `state/mod.rs`); this element draws the white
/// auto-feed strip and every control on top of it.
pub(crate) struct HomunculusPanel {
    /// The editable name field, embedded at the official (135, 5) position.
    rename_box: ElementBox<ClientState>,
}

impl HomunculusPanel {
    pub(crate) fn new(rename_box: ElementBox<ClientState>) -> Self {
        Self { rename_box }
    }
}

pub(crate) struct HomunculusPanelLayout {
    area: Area,
}

impl Element<ClientState> for HomunculusPanel {
    type LayoutInfo = HomunculusPanelLayout;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let area = resolver.with_height(CONTENT_HEIGHT);
            let (x, y, width, height) = NAME_EDIT;
            let mut child_resolver = Resolver::new(
                PartialArea {
                    left: area.left + x,
                    top: area.top + y,
                    width,
                    height: Some(height),
                },
                0.0,
                resolver.get_text_layouter(),
            );
            self.rename_box
                .create_layout_info(state, store.child_store(0), &mut child_resolver);

            HomunculusPanelLayout { area }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let area = layout_info.area;

        // Draw the official background ourselves instead of using a theme
        // panel: the theme draws panels at the window edge while the content
        // resolver is inset by the frame border, which would shift every
        // official coordinate by a few pixels.
        layout.add_image(
            Area {
                left: area.left,
                top: area.top,
                width: CONTENT_WIDTH,
                height: PANEL_HEIGHT,
            },
            SkinImage::HomunculusPanel,
            WHITE,
            Slice::NONE,
            false,
        );

        // The official window draws the auto-feed explanation on a white
        // rounded strip that overlaps the blank bottom of the background.
        layout.add_rectangle(
            Area {
                left: area.left,
                top: area.top + WHITE_STRIP_TOP,
                width: area.width,
                height: area.height - WHITE_STRIP_TOP,
            },
            crate::graphics::CornerDiameter::uniform(6.0),
            WHITE,
            Color::TRANSPARENT,
            crate::graphics::ShadowPadding::uniform(0.0),
        );

        let companion = state.follow(client_state().companion());

        // The name text box is drawn as a child element on its own layer; the
        // level / stat / bar text goes above it.
        let Some(homunculus) = &companion.homunculus else {
            layout.add_text(
                Area {
                    left: area.left + NAME_LABEL.0,
                    top: area.top + NAME_LABEL.1,
                    width: 170.0,
                    height: 120.0,
                },
                "No homunculus information received.",
                FontSize(12.0),
                TEXT_COLOR,
                Color::TRANSPARENT,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                VerticalAlignment::Top { offset: 0.0 },
                OverflowBehavior::LineBreak,
            );
            return;
        };

        draw_labels(layout, area, homunculus);
        draw_stats(layout, area, homunculus);
        draw_gauges(layout, area, homunculus);
        draw_exp_and_hunger(layout, area, homunculus);
        draw_buttons(layout, state, area);

        layout.add_text(
            Area {
                left: area.left + AUTO_FEED_LABEL.0,
                top: area.top + AUTO_FEED_LABEL.1,
                width: 55.0,
                height: 24.0,
            },
            "Feed yourself",
            FontSize(9.0),
            TEXT_COLOR,
            Color::TRANSPARENT,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            VerticalAlignment::Top { offset: 0.0 },
            OverflowBehavior::LineBreak,
        );

        // Official explanation drawn below the panel (msgstringtable 3284).
        layout.add_text(
            Area {
                left: area.left + 8.0,
                top: area.top + 163.0,
                width: 264.0,
                height: 24.0,
            },
            "Homunculus receives 10% of master's experiences.",
            FontSize(9.0),
            TEXT_COLOR,
            Color::TRANSPARENT,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            VerticalAlignment::Top { offset: 0.0 },
            OverflowBehavior::LineBreak,
        );

        self.rename_box.lay_out(state, store.child_store(0), &(), layout);
    }
}

fn draw_labels(layout: &mut WindowLayout<'_, ClientState>, area: Area, homunculus: &HomunculusInfo) {
    let font_size = 11.0f32;
    for (label, position) in [
        ("Name", NAME_LABEL),
        ("Level", LEVEL_LABEL),
        ("EXP", EXP_LABEL),
        ("Hunger", HUNGER_LABEL),
    ] {
        layout.add_text(
            area_at(area, position),
            label,
            FontSize(font_size),
            TEXT_COLOR,
            Color::TRANSPARENT,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            VerticalAlignment::Top { offset: 0.0 },
            OverflowBehavior::Shrink,
        );
    }

    layout.add_text(
        area_at(area, LEVEL_VALUE),
        &homunculus.level.to_string(),
        FontSize(font_size),
        TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::Shrink,
    );

    layout.add_text(
        Area {
            left: area.left + EXP_MAX_VALUE_RIGHT - 80.0,
            top: area.top + EXP_LABEL.1,
            width: 80.0,
            height: 16.0,
        },
        &homunculus.maximum_experience.to_string(),
        FontSize(font_size),
        TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::Shrink,
    );

    layout.add_text(
        Area {
            left: area.left + HUNGER_VALUE_RIGHT - 80.0,
            top: area.top + HUNGER_LABEL.1,
            width: 80.0,
            height: 16.0,
        },
        &format!("{} / 100", homunculus.hunger),
        FontSize(font_size),
        TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::Shrink,
    );

    layout.add_text(
        area_at(area, INTIMACY_LABEL),
        "Intimacy",
        FontSize(9.0),
        TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::Shrink,
    );

    layout.add_text(
        area_at(area, INTIMACY_COLON),
        ":",
        FontSize(font_size),
        TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::Shrink,
    );
    layout.add_text(
        Area {
            left: area.left + INTIMACY_VALUE.0,
            top: area.top + INTIMACY_VALUE.1,
            width: 120.0,
            height: 16.0,
        },
        intimacy_grade(homunculus.intimacy),
        FontSize(font_size),
        TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::Shrink,
    );
}

fn draw_stats(layout: &mut WindowLayout<'_, ClientState>, area: Area, homunculus: &HomunculusInfo) {
    let stats = [
        homunculus.attack,
        homunculus.magic_attack,
        homunculus.hit,
        homunculus.critical,
        homunculus.defense,
        homunculus.magic_defense,
        homunculus.flee,
        (2000u16.saturating_sub(homunculus.attack_motion)) / 10,
    ];

    for (value, top) in stats.into_iter().zip(STAT_VALUE_TOPS) {
        layout.add_text(
            Area {
                left: area.left + STAT_VALUE_RIGHT - 70.0,
                top: area.top + top,
                width: 70.0,
                height: STAT_VALUE_HEIGHT,
            },
            &value.to_string(),
            FontSize(11.0),
            TEXT_COLOR,
            Color::TRANSPARENT,
            HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
            VerticalAlignment::Top { offset: 0.0 },
            OverflowBehavior::Shrink,
        );
    }
}

fn draw_gauges(layout: &mut WindowLayout<'_, ClientState>, area: Area, homunculus: &HomunculusInfo) {
    draw_gauge(
        layout,
        Area {
            left: area.left + HP_GAUGE.0,
            top: area.top + HP_GAUGE.1,
            width: GAUGE_WIDTH,
            height: GAUGE_HEIGHT,
        },
        homunculus.health_points,
        homunculus.maximum_health_points,
    );
    draw_gauge(
        layout,
        Area {
            left: area.left + SP_GAUGE.0,
            top: area.top + SP_GAUGE.1,
            width: GAUGE_WIDTH,
            height: GAUGE_HEIGHT,
        },
        u32::from(homunculus.spell_points),
        u32::from(homunculus.maximum_spell_points),
    );
}

fn draw_gauge(layout: &mut WindowLayout<'_, ClientState>, area: Area, current: u32, maximum: u32) {
    let ratio = if maximum == 0 {
        0.0
    } else {
        (current as f32 / maximum as f32).clamp(0.0, 1.0)
    };

    if ratio > 0.0 {
        let fill = ((area.width - 8.0) * ratio).max(1.0);
        let (left, mid, right) = if ratio < 0.25 {
            (
                SkinImage::HomunculusGaugeRedLeft,
                SkinImage::HomunculusGaugeRedMid,
                SkinImage::HomunculusGaugeRedRight,
            )
        } else {
            (
                SkinImage::HomunculusGaugeBlueLeft,
                SkinImage::HomunculusGaugeBlueMid,
                SkinImage::HomunculusGaugeBlueRight,
            )
        };

        layout.add_image(
            Area { left: area.left, top: area.top, width: 4.0, height: 8.0 },
            left,
            WHITE,
            Slice::NONE,
            false,
        );
        layout.add_image(
            Area { left: area.left + 4.0, top: area.top, width: fill, height: 8.0 },
            mid,
            WHITE,
            Slice::NONE,
            false,
        );
        layout.add_image(
            Area { left: area.left + 4.0 + fill, top: area.top, width: 4.0, height: 8.0 },
            right,
            WHITE,
            Slice::NONE,
            false,
        );
    }

    // The classic client draws the value with a one pixel dark shadow so it
    // stays readable on the light gauge fill.
    let text = format!("{current} / {maximum}");
    layout.add_text(
        Area {
            left: area.left + 1.0,
            top: area.top + 1.0,
            ..area
        },
        &text,
        FontSize(9.0),
        Color::rgb_u8(40, 40, 40),
        Color::TRANSPARENT,
        HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
        VerticalAlignment::Center { offset: 0.0 },
        OverflowBehavior::Shrink,
    );
    layout.add_text(
        area,
        &text,
        FontSize(9.0),
        GAUGE_TEXT_COLOR,
        Color::TRANSPARENT,
        HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
        VerticalAlignment::Center { offset: 0.0 },
        OverflowBehavior::Shrink,
    );
}

fn draw_exp_and_hunger(layout: &mut WindowLayout<'_, ClientState>, area: Area, homunculus: &HomunculusInfo) {
    draw_flat_bar(
        layout,
        rect_at(area, EXP_BAR),
        homunculus.experience,
        homunculus.maximum_experience,
        EXP_BAR_FILL,
    );
    draw_flat_bar(
        layout,
        rect_at(area, HUNGER_BAR),
        u32::from(homunculus.hunger),
        100,
        HUNGER_BAR_FILL,
    );
}

fn draw_flat_bar(layout: &mut WindowLayout<'_, ClientState>, area: Area, current: u32, maximum: u32, fill: Color) {
    layout.add_rectangle(
        area,
        crate::graphics::CornerDiameter::uniform(0.0),
        BAR_BACKGROUND,
        Color::TRANSPARENT,
        crate::graphics::ShadowPadding::uniform(0.0),
    );

    let ratio = if maximum == 0 {
        0.0
    } else {
        (current as f32 / maximum as f32).clamp(0.0, 1.0)
    };
    if ratio <= 0.0 {
        return;
    }

    let fill_color = if ratio < 0.25 { LOW_BAR_FILL } else { fill };
    layout.add_rectangle(
        Area {
            left: area.left + 1.0,
            top: area.top + 1.0,
            width: ((area.width - 2.0) * ratio).max(1.0),
            height: area.height - 2.0,
        },
        crate::graphics::CornerDiameter::uniform(0.0),
        fill_color,
        Color::TRANSPARENT,
        crate::graphics::ShadowPadding::uniform(0.0),
    );
}

static DELETE_CLICK: DeleteHomunculusClick = DeleteHomunculusClick;
static SKILL_CLICK: OpenHomunculusSkillClick = OpenHomunculusSkillClick;
static FEED_CLICK: FeedHomunculusClick = FeedHomunculusClick;
static RENAME_CLICK: RenameHomunculusClick = RenameHomunculusClick;

fn draw_buttons(layout: &mut WindowLayout<'_, ClientState>, state: &State<ClientState>, area: Area) {
    let companion = state.follow(client_state().companion());

    draw_bitmap_button(
        layout,
        rect_at(area, DELETE_BUTTON),
        SkinImage::HomunculusDelete,
        SkinImage::HomunculusDeleteHovered,
        &DELETE_CLICK,
    );
    draw_bitmap_button(
        layout,
        rect_at(area, SKILL_BUTTON),
        SkinImage::HomunculusSkill,
        SkinImage::HomunculusSkillHovered,
        &SKILL_CLICK,
    );
    draw_bitmap_button(
        layout,
        rect_at(area, FEED_BUTTON),
        SkinImage::HomunculusFeed,
        SkinImage::HomunculusFeedHovered,
        &FEED_CLICK,
    );
    draw_bitmap_button(
        layout,
        rect_at(area, RENAME_BUTTON),
        SkinImage::HomunculusRename,
        SkinImage::HomunculusRenameHovered,
        &RENAME_CLICK,
    );

    let checkbox_area = rect_at(area, AUTO_FEED_CHECKBOX);
    let hovered = checkbox_area.check().run(layout);
    if hovered {
        layout.set_hovered();
        layout.register_click_handler(MouseButton::Left, &TOGGLE_AUTO_FEED_CLICK);
    }
    let checkbox = if companion.homunculus_auto_feed {
        SkinImage::CheckboxChecked
    } else {
        SkinImage::CheckboxUnchecked
    };
    layout.add_image(checkbox_area, checkbox, WHITE, Slice::NONE, false);
}

fn draw_bitmap_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    area: Area,
    normal: SkinImage,
    hovered: SkinImage,
    handler: &'a dyn ClickHandler<ClientState>,
) {
    let is_hovered = area.check().run(layout);
    if is_hovered {
        layout.set_hovered();
        layout.register_click_handler(MouseButton::Left, handler);
    }
    layout.add_image(area, if is_hovered { hovered } else { normal }, WHITE, Slice::NONE, false);
}

// ---------------------------------------------------------------------------
// Click handlers
// ---------------------------------------------------------------------------

struct DeleteHomunculusClick;

impl ClickHandler<ClientState> for DeleteHomunculusClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::OpenHomunculusDeleteConfirm);
    }
}

struct OpenHomunculusSkillClick;

impl ClickHandler<ClientState> for OpenHomunculusSkillClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::OpenHomunculusSkillWindow);
    }
}

struct FeedHomunculusClick;

impl ClickHandler<ClientState> for FeedHomunculusClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::OpenHomunculusFeedConfirm);
    }
}

struct RenameHomunculusClick;

impl ClickHandler<ClientState> for RenameHomunculusClick {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let name = state.follow(client_state().companion()).homunculus_rename_text.clone();
        if !name.trim().is_empty() {
            queue.queue(InputEvent::HomunculusRename { name });
        }
    }
}

struct ToggleAutoFeedClick;

static TOGGLE_AUTO_FEED_CLICK: ToggleAutoFeedClick = ToggleAutoFeedClick;

impl ClickHandler<ClientState> for ToggleAutoFeedClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::ToggleHomunculusAutoFeed);
    }
}

// ---------------------------------------------------------------------------
// Info window
// ---------------------------------------------------------------------------

pub struct HomunculusWindow;

impl CustomWindow<ClientState> for HomunculusWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Homunculus)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let rename_box: ElementBox<ClientState> = ErasedElement::new(text_box! {
            ghost_text: "",
            state: client_state().companion().homunculus_rename_text(),
            input_handler: DefaultHandler::<_, _, 23>::new(
                client_state().companion().homunculus_rename_text(),
                RenameHomunculusClick,
            ),
            focus_id: HomunculusRenameFocus,
            overflow_behavior: OverflowBehavior::Shrink,
        });

        window! {
            title: "Homunculus Info",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: false,
            // The content is 280 px wide; the window frame adds its 4 px
            // border on both sides.
            minimum_width: CONTENT_WIDTH + 8.0,
            maximum_width: CONTENT_WIDTH + 8.0,
            elements: (
                HomunculusPanel::new(rename_box),
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Skill list window
// ---------------------------------------------------------------------------

/// One clickable row of the homunculus skill list.
struct HomunculusSkillRow {
    area: Area,
    skill_id: SkillId,
    skill_type: SkillType,
    level: SkillLevel,
    text: String,
}

struct HomunculusSkillListLayout {
    rows: Vec<HomunculusSkillRow>,
}

/// Dynamic skill list (the packet carries any number of entries).
#[derive(Default)]
struct HomunculusSkillList {
    click_handlers: Vec<HomunculusSkillClick>,
}

impl Element<ClientState> for HomunculusSkillList {
    type LayoutInfo = HomunculusSkillListLayout;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        let companion = state.follow(client_state().companion());
        let skill_count = companion.homunculus_skills.len().max(1);
        let height = skill_count as f32 * 22.0;

        with_single_resolver(resolvers, |resolver| {
            let area = resolver.with_height(height);
            let rows: Vec<HomunculusSkillRow> = companion
                .homunculus_skills
                .iter()
                .enumerate()
                .map(|(index, skill)| HomunculusSkillRow {
                    area: Area {
                        left: area.left,
                        top: area.top + index as f32 * 22.0,
                        width: area.width,
                        height: 22.0,
                    },
                    skill_id: skill.skill_id,
                    skill_type: skill.skill_type,
                    level: skill.level,
                    text: format!(
                        "{}   Lv {}   SP {}   Range {}",
                        skill_display_name(skill.skill_id, &skill.name),
                        skill.level.0,
                        skill.spell_point_cost,
                        skill.attack_range.0
                    ),
                })
                .collect();

            self.click_handlers = rows
                .iter()
                .map(|row| HomunculusSkillClick {
                    skill_id: row.skill_id,
                    skill_type: row.skill_type,
                    level: row.level,
                })
                .collect();

            HomunculusSkillListLayout { rows }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let color = *state.get(&client_theme().tokens().color().text_primary());
        let outline = Color::BLACK;

        if layout_info.rows.is_empty() {
            return;
        }

        for (index, row) in layout_info.rows.iter().enumerate() {
            layout.add_text(
                row.area,
                &row.text,
                FontSize(11.0),
                color,
                outline,
                HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                VerticalAlignment::Center { offset: 0.0 },
                OverflowBehavior::Shrink,
            );

            if row.area.check().run(layout)
                && let Some(click_handler) = self.click_handlers.get(index)
            {
                layout.set_hovered();
                layout.register_click_handler(MouseButton::Left, click_handler);
            }
        }
    }
}

struct HomunculusSkillClick {
    skill_id: SkillId,
    skill_type: SkillType,
    level: SkillLevel,
}

impl ClickHandler<ClientState> for HomunculusSkillClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::UseHomunculusSkill {
            skill_id: self.skill_id,
            skill_type: self.skill_type,
            level: self.level,
        });
    }
}

pub struct HomunculusSkillWindow;

impl CustomWindow<ClientState> for HomunculusSkillWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::HomunculusSkill)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        window! {
            title: "Skill Tree",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            minimum_width: 280.0,
            maximum_width: 420.0,
            elements: (
                text! {
                    text: "Click a skill to use it.",
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                scroll_view! {
                    scroll_bar: true,
                    fit_content_height: true,
                    children: (
                        HomunculusSkillList::default(),
                    ),
                },
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Confirmation window
// ---------------------------------------------------------------------------

/// Destructive homunculus action that has to be confirmed first.
#[derive(Clone, Copy)]
pub enum HomunculusConfirmKind {
    Feed,
    Delete,
}

/// Small confirmation prompt used for feeding and vaporizing the homunculus,
/// matching the official client's message boxes.
pub struct HomunculusConfirmWindow {
    kind: HomunculusConfirmKind,
}

impl HomunculusConfirmWindow {
    pub fn new(kind: HomunculusConfirmKind) -> Self {
        Self { kind }
    }
}

impl CustomWindow<ClientState> for HomunculusConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::HomunculusConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let (text, confirm_event) = match self.kind {
            HomunculusConfirmKind::Feed => (
                "Are you sure that you want to feed the homunculus?",
                InputEvent::ConfirmHomunculusFeed,
            ),
            HomunculusConfirmKind::Delete => (
                "You have decided to delete this Homunculus. When deleted, the homunculus and its history will be deleted. Continue?",
                InputEvent::ConfirmHomunculusDelete,
            ),
        };

        window! {
            title: "Homunculus",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: false,
            minimum_width: 300.0,
            maximum_width: 340.0,
            elements: (
                text! {
                    text: text,
                    overflow_behavior: OverflowBehavior::LineBreak,
                },
                split! {
                    gaps: theme().window().gaps(),
                    children: (
                        button! {
                            text: "Yes",
                            height: 20.0,
                            event: confirm_event,
                        },
                        button! {
                            text: "No",
                            height: 20.0,
                            event: InputEvent::CancelHomunculusConfirm,
                        },
                    ),
                },
            ),
        }
    }
}
