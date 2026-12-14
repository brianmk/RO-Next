//! Painting helpers for windows that draw their own layout instead of using
//! the component macros.
//!
//! These are deliberately thin: rectangles, 1 px frames, text and a hover
//! helper. Windows that use them keep full control of geometry (so a screen
//! ported from the Classic Plus client can match its native sizes) while the
//! window chrome is disabled with `title_height: 0.0`.
//!
//! Sub-rectangle hit testing: a painted window collects `(Area, Action)` pairs
//! while it paints, checks them with [`hit`] during `lay_out`, stores the
//! hovered action and registers itself as the click handler. Clicks arrive
//! only while the pointer is inside the painted area, so the handler can use
//! the stored action safely.

use ro_next_interface::layout::area::Area;
use ro_next_interface::layout::WindowLayout;
use ro_next_interface::prelude::{HorizontalAlignment, VerticalAlignment};

use std::sync::Arc;

use crate::graphics::{Color, CornerDiameter, ShadowPadding, Texture};
use crate::loaders::{FontSize, OverflowBehavior};
use crate::state::ClientState;

pub fn rect(layout: &mut WindowLayout<'_, ClientState>, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    layout.add_rectangle(
        Area {
            left: x,
            top: y,
            width: w,
            height: h,
        },
        CornerDiameter::uniform(radius.max(0.0)),
        color,
        Color::TRANSPARENT,
        ShadowPadding::uniform(0.0),
    );
}

/// 1 px border + fill, the way the source CSS draws `border: 1px solid`.
pub fn frame(
    layout: &mut WindowLayout<'_, ClientState>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    fill: Color,
    border: Color,
) {
    rect(layout, x, y, w, h, radius, border);
    rect(layout, x + 1.0, y + 1.0, w - 2.0, h - 2.0, radius - 1.0, fill);
}

#[allow(clippy::too_many_arguments)]
pub fn text(
    layout: &mut WindowLayout<'_, ClientState>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    value: &str,
    size: FontSize,
    color: Color,
    horizontal: HorizontalAlignment,
    vertical: VerticalAlignment,
) {
    layout.add_text(
        Area {
            left: x,
            top: y,
            width: w,
            height: h,
        },
        value,
        size,
        color,
        color,
        horizontal,
        vertical,
        OverflowBehavior::Shrink,
    );
}

pub fn left(offset: f32) -> HorizontalAlignment {
    HorizontalAlignment::Left { offset, border: 0.0 }
}

pub fn center() -> HorizontalAlignment {
    HorizontalAlignment::Center { offset: 0.0, border: 0.0 }
}

pub fn right(offset: f32) -> HorizontalAlignment {
    HorizontalAlignment::Right { offset, border: 0.0 }
}

pub fn middle() -> VerticalAlignment {
    VerticalAlignment::Center { offset: 0.0 }
}

pub fn t(layout: &mut WindowLayout<'_, ClientState>, x: f32, y: f32, w: f32, h: f32, value: &str, size: FontSize, color: Color) {
    text(layout, x, y, w, h, value, size, color, left(0.0), middle());
}

pub fn tr(layout: &mut WindowLayout<'_, ClientState>, x: f32, y: f32, w: f32, h: f32, value: &str, size: FontSize, color: Color) {
    text(layout, x, y, w, h, value, size, color, right(0.0), middle());
}

pub fn tc(layout: &mut WindowLayout<'_, ClientState>, x: f32, y: f32, w: f32, h: f32, value: &str, size: FontSize, color: Color) {
    text(layout, x, y, w, h, value, size, color, center(), middle());
}

/// Straight line of square dots, for radar axes and polygon outlines.
pub fn line(layout: &mut WindowLayout<'_, ClientState>, from: (f32, f32), to: (f32, f32), thickness: f32, color: Color) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;

    for index in 0..=steps {
        let t = index as f32 / steps as f32;
        let x = from.0 + dx * t - thickness * 0.5;
        let y = from.1 + dy * t - thickness * 0.5;
        rect(layout, x, y, thickness, thickness, 0.0, color);
    }
}

/// Filled polygon (scanline spans) with an optional outline, for the stats
/// radar chart. Works with the rectangle primitive only.
pub fn polygon(layout: &mut WindowLayout<'_, ClientState>, points: &[(f32, f32)], fill: Color, border: Color) {
    if points.len() < 3 {
        return;
    }

    let min_y = points.iter().map(|point| point.1).fold(f32::INFINITY, f32::min);
    let max_y = points.iter().map(|point| point.1).fold(f32::NEG_INFINITY, f32::max);

    let mut y = min_y.ceil();
    while y <= max_y {
        let mut crossings = Vec::new();

        for index in 0..points.len() {
            let (x0, y0) = points[index];
            let (x1, y1) = points[(index + 1) % points.len()];

            if (y0 <= y && y1 > y) || (y1 <= y && y0 > y) {
                let t = (y - y0) / (y1 - y0);
                crossings.push(x0 + t * (x1 - x0));
            }
        }

        crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        for pair in crossings.chunks_exact(2) {
            rect(layout, pair[0], y, pair[1] - pair[0], 1.0, 0.0, fill);
        }

        y += 1.0;
    }

    for index in 0..points.len() {
        line(layout, points[index], points[(index + 1) % points.len()], 1.0, border);
    }
}

/// Draws a texture stretched over `area` (guild emblems, icons).
pub fn texture(layout: &mut WindowLayout<'_, ClientState>, area: Area, image: Arc<Texture>) {
    use crate::renderer::LayoutExt;

    layout.add_texture(area, image, Color::WHITE, true);
}

/// Wrapped text block (long messages, notices).
pub fn paragraph(layout: &mut WindowLayout<'_, ClientState>, area: Area, value: &str, size: FontSize, color: Color) {
    layout.add_text(
        area,
        value,
        size,
        color,
        color,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        VerticalAlignment::Top { offset: 0.0 },
        OverflowBehavior::LineBreak,
    );
}

pub fn divider(layout: &mut WindowLayout<'_, ClientState>, x: f32, y: f32, w: f32, color: Color) {
    rect(layout, x, y, w, 1.0, 0.0, color);
}

/// Whether the pointer is inside `area` this frame.
///
/// Uses `dont_mark`: the window layout lets only the first marked check win, so
/// a painted window can test all of its sub-areas (buttons, rows) and still
/// register its click handler with [`consume_hover`] afterwards.
pub fn hovered(area: Area, layout: &mut WindowLayout<'_, ClientState>) -> bool {
    area.check().dont_mark().run(layout)
}

/// Marked hover check, for the one test that decides whether the element
/// registers its click handler. Call it after all [`hovered`] tests.
pub fn consume_hover(area: Area, layout: &mut WindowLayout<'_, ClientState>) -> bool {
    area.check().run(layout)
}

