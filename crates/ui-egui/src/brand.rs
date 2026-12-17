//! The header's logo, in the style chosen in Settings > Appearance.
//!
//! FlowApps has one logo, the white FlowApps symbol (`assets/flowapps-logo-only.svg`), so every
//! style paints that symbol: untinted for Wordmark, tinted with theme tokens for the others.
//! Upstream's ArtCraft logo parts (`assets/logo-parts/`) are ArtCraft trademarks and are not drawn.

use egui::{Rect, Ui, Vec2, vec2};
use serde::{Deserialize, Serialize};

use crate::theme::Tokens;

/// How the ArtCraft logo is drawn in the header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogoStyle {
    /// The wordmark as supplied: one ink for the "A" and the letters.
    Wordmark,
    /// The whole wordmark in the theme's accent.
    AccentWordmark,
    /// The "A" alone, in ink.
    Mark,
    /// The "A" alone, in the theme's accent.
    AccentMark,
    /// The "A" cut out of an accent tile.
    Tile,
    /// The wordmark with the "A" in the theme's accent. Default, including unknown future styles.
    #[default]
    #[serde(other)]
    AccentA,
}

impl LogoStyle {
    pub const ALL: [Self; 6] = [Self::AccentA, Self::Wordmark, Self::AccentWordmark, Self::Mark, Self::AccentMark, Self::Tile];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wordmark => tl!("Wordmark"),
            Self::AccentA => tl!("Wordmark, accent A"),
            Self::AccentWordmark => tl!("Accent wordmark"),
            Self::Mark => tl!("A mark"),
            Self::AccentMark => tl!("Accent A mark"),
            Self::Tile => tl!("A mark on accent"),
        }
    }

    fn has_letters(self) -> bool {
        matches!(self, Self::Wordmark | Self::AccentA | Self::AccentWordmark)
    }
}

/// The wordmark's height in the header, and the side of the square the "A" alone is drawn in.
const WORDMARK_H: f32 = 14.0;
pub(crate) const MARK: f32 = 28.0;
/// The share of the accent tile's side that the "A" picture takes.
const TILE_MARK: f32 = 0.8;

/// The room `style` takes. `compact` is the narrow header, where every style is the "A" alone.
pub(crate) fn size(style: LogoStyle, compact: bool) -> Vec2 {
    let wordmark = WORDMARK_H * crate::icons::FLOWAPPS_LOGO_ASPECT;
    if style.has_letters() && !compact {
        vec2(wordmark, WORDMARK_H)
    } else {
        // The FlowApps symbol is nearly square, so its square is never wider than its "wordmark".
        Vec2::splat(MARK.min(wordmark.floor()))
    }
}

/// Paints `style` into `rect`, which is [`size`] for the same `style` and `compact`.
pub(crate) fn paint(ui: &Ui, style: LogoStyle, _compact: bool, rect: Rect, t: &Tokens) {
    let ink = match style {
        // As supplied, untinted.
        LogoStyle::Wordmark => {
            egui::Image::new(crate::icons::flowapps_logo(t.dark)).alt_text(tl!("FlowApps")).paint_at(ui, rect);
            return;
        }
        LogoStyle::AccentA | LogoStyle::AccentWordmark | LogoStyle::AccentMark => t.accent,
        LogoStyle::Mark => t.ink,
        LogoStyle::Tile => t.top_bar,
    };
    let mut room = rect;
    if style == LogoStyle::Tile {
        ui.painter().rect_filled(rect, (rect.width() * 0.21).round(), t.accent);
        room = Rect::from_center_size(rect.center(), rect.size() * TILE_MARK);
    }
    egui::Image::new(crate::icons::flowapps_logo(t.dark)).alt_text(tl!("FlowApps")).tint(ink).paint_at(ui, room);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_narrow_header_draws_every_style_as_a_square_no_wider_than_the_wordmark() {
        let wordmark = size(LogoStyle::Wordmark, false);
        for style in LogoStyle::ALL {
            let narrow = size(style, true);
            assert!((narrow.x - narrow.y).abs() < f32::EPSILON && narrow.x < wordmark.x, "{style:?}");
            assert!(size(style, false).x <= wordmark.x, "{style:?}");
        }
    }
}
