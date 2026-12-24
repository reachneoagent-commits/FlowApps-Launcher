//! Bundled images: each Craft App's icon and the launcher's own.

use egui::ImageSource;

/// The 128 px icon of a Craft App ([`catalog::app_icon_png`](flowapps_launcher_core::catalog::app_icon_png)).
pub fn app(id: &str) -> Option<ImageSource<'static>> {
    let png = flowapps_launcher_core::catalog::app_icon_png(id)?;
    let revision = icon_revision(id);
    Some(ImageSource::Bytes { uri: format!("bytes://app-icons/{id}/{revision}.png").into(), bytes: png.into() })
}

fn icon_revision(id: &str) -> &'static str {
    flowapps_launcher_core::hosted_catalog::metadata(id).map_or("bundled", |m| m.icon_sha256.as_str())
}

/// Brand tile for an app whose bundled icon is a plain white glyph on transparency (Gramflow,
/// Voxflow): (app id, tile colour, glyph colour), from each app's brand folder. The installed card
/// shows the glyph on its brand tile; the not-installed card keeps the same layout in greys.
const BRAND_TILES: [(&str, [u8; 3], [u8; 3]); 2] =
    [("gramflow", [0xeb, 0xf6, 0x6c], [0x2b, 0x2b, 0x2b]), ("voxflow", [0xa6, 0x95, 0xf8], [0x33, 0x2d, 0x51])];

/// Not-installed tile and glyph: the same two greys for every app. The tile is at least 3:1 against
/// the card in both themes and the glyph at least 4.5:1 on the tile (WCAG 2.2 AA, 1.4.11 and 1.4.3).
const GREY_TILE: [u8; 3] = [0x64, 0x64, 0x6c];
const GREY_GLYPH: [u8; 3] = [0xe3, 0xe3, 0xe7];

pub(crate) fn custom(ctx: &egui::Context, id: &str) -> Option<egui::TextureHandle> {
    ctx.data(|data| data.get_temp(egui::Id::unique(("custom-app-icon", id))))
}

/// The person's own icon for the app in greys, while the app is not installed.
fn custom_grey(ctx: &egui::Context, id: &str) -> Option<egui::TextureHandle> {
    ctx.data(|data| data.get_temp(egui::Id::unique(("grey-custom-app-icon", id))))
}

/// Sets or removes the person's own icon for the app. Its grey copy is made here, since a
/// texture's pixels cannot be read back later.
pub(crate) fn set_custom(ctx: &egui::Context, id: &str, image: Option<egui::ColorImage>) {
    let (key, grey_key) = (egui::Id::unique(("custom-app-icon", id)), egui::Id::unique(("grey-custom-app-icon", id)));
    if let Some(image) = image {
        let grey = ctx.load_texture(format!("grey-custom-app-icon-{id}"), in_greys(&image), egui::TextureOptions::LINEAR);
        let handle = ctx.load_texture(format!("custom-app-icon-{id}"), image, egui::TextureOptions::LINEAR);
        ctx.data_mut(|data| {
            data.insert_temp(key, handle);
            data.insert_temp(grey_key, grey);
        });
    } else {
        ctx.data_mut(|data| {
            data.remove::<egui::TextureHandle>(key);
            data.remove::<egui::TextureHandle>(grey_key);
        });
    }
}

fn in_greys(image: &egui::ColorImage) -> egui::ColorImage {
    let mut pixels: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    desaturate(&mut pixels);
    egui::ColorImage::from_rgba_premultiplied(image.size, &pixels)
}

/// A Craft App's icon: in colour, or in greys for an app that is not installed. The grey copy is
/// made once per app from the same picture, bundled or the person's own, and kept in the context.
pub fn app_image(ctx: &egui::Context, id: &str, in_colour: bool) -> Option<egui::Image<'static>> {
    if let Some(custom) = if in_colour { custom(ctx, id) } else { custom_grey(ctx, id) } {
        return Some(egui::Image::new(&custom));
    }
    let tile = BRAND_TILES.iter().find(|t| t.0 == id);
    if in_colour && tile.is_none() {
        return app(id).map(egui::Image::new);
    }
    let key = egui::Id::unique(("app-icon", id, in_colour, icon_revision(id)));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return Some(egui::Image::new(&texture));
    }
    let ImageSource::Bytes { bytes, .. } = app(id)? else { return None };
    let picture = image::load_from_memory(bytes.as_ref()).ok()?.to_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    let pixels = match (tile, in_colour) {
        (Some(&(_, tile, glyph)), true) => on_tile(&picture, tile, glyph),
        (Some(_), false) => on_tile(&picture, GREY_TILE, GREY_GLYPH),
        (None, _) => grey_tile(&picture),
    };
    let name = format!("app-icon-{id}-{in_colour}");
    let texture = ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, &pixels), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, texture.clone()));
    Some(egui::Image::new(&texture))
}

/// The not-installed icon of an app whose bundled icon is a finished tile: its glyph, where it is in
/// the colour icon, on the shared grey tile. A picture with no clear glyph is only turned grey.
fn grey_tile(picture: &image::RgbaImage) -> Vec<u8> {
    let Some(mask) = glyph_mask(picture) else {
        let mut pixels = picture.clone().into_raw();
        desaturate(&mut pixels);
        return pixels;
    };
    let mut out = blank_tile(picture.width(), picture.height(), GREY_TILE);
    let (pixels, _) = out.as_chunks_mut::<4>();
    for (p, a) in pixels.iter_mut().zip(mask) {
        for c in 0..3 {
            p[c] = (f32::from(GREY_GLYPH[c]) * a + f32::from(GREY_TILE[c]) * (1.0 - a)).round() as u8;
        }
    }
    out
}

/// How much of each pixel is glyph (0 to 1), told from the tile by its colour. The tile may be a
/// gradient, so its colour at a pixel is read off a plane through the middles of the four edges.
/// `None` when the edges are not opaque (no tile) or what stands out is not the size of a glyph.
fn glyph_mask(picture: &image::RgbaImage) -> Option<Vec<f32>> {
    let (w, h) = (picture.width(), picture.height());
    if w < 16 || h < 16 {
        return None;
    }
    let (inset_x, inset_y) = (w / 16, h / 16);
    let edges = [(inset_x, h / 2), (w - 1 - inset_x, h / 2), (w / 2, inset_y), (w / 2, h - 1 - inset_y)];
    let edges = edges.map(|(x, y)| picture.get_pixel(x, y).0);
    if edges.iter().any(|p| p[3] < 250) {
        return None;
    }
    let [left, right, top, bottom] = edges.map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]);
    let span = (1.0 - 2.0 * inset_x as f32 / w as f32, 1.0 - 2.0 * inset_y as f32 / h as f32);
    let distance: Vec<f32> = picture
        .enumerate_pixels()
        .map(|(x, y, p)| {
            let (u, v) = ((x as f32 / w as f32 - 0.5) / span.0, (y as f32 / h as f32 - 0.5) / span.1);
            let off = |c: usize| {
                let middle = (left[c] + right[c] + top[c] + bottom[c]) / 4.0;
                f32::from(p[c]) - (middle + (right[c] - left[c]) * u + (bottom[c] - top[c]) * v).clamp(0.0, 255.0)
            };
            // The rounded corners are not part of the glyph.
            if p[3] < 250 { 0.0 } else { (off(0).powi(2) + off(1).powi(2) + off(2).powi(2)).sqrt() }
        })
        .collect();
    let mut sorted = distance.clone();
    sorted.sort_unstable_by(f32::total_cmp);
    // The glyph's own colour: near the far end, short of stray pixels.
    let full = sorted[sorted.len() * 98 / 100];
    if full < 40.0 {
        return None;
    }
    let mask: Vec<f32> = distance.iter().map(|d| ((d / full - 0.42) / 0.22).clamp(0.0, 1.0)).collect();
    let share = mask.iter().sum::<f32>() / mask.len() as f32;
    (0.03..0.6).contains(&share).then_some(mask)
}

/// A rounded square of `tile`, with a one pixel soft edge.
fn blank_tile(w: u32, h: u32, tile: [u8; 3]) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    let radius = w as f32 * 0.22;
    let half = (w as f32 / 2.0, h as f32 / 2.0);
    // Signed distance to the rounded square.
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = ((x as f32 + 0.5 - half.0).abs() - (half.0 - radius), (y as f32 + 0.5 - half.1).abs() - (half.1 - radius));
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            let at = ((y * w + x) * 4) as usize;
            out[at..at + 3].copy_from_slice(&tile);
            out[at + 3] = (alpha * 255.0) as u8;
        }
    }
    out
}

/// Draws the white glyph of `picture`, recoloured, centred on a rounded square of `tile`.
fn on_tile(picture: &image::RgbaImage, tile: [u8; 3], glyph: [u8; 3]) -> Vec<u8> {
    let (w, h) = (picture.width(), picture.height());
    let mut out = blank_tile(w, h, tile);
    // Glyph: the picture's opaque area, scaled to 58 % of the tile.
    let bounds = picture.enumerate_pixels().filter(|(_, _, p)| p[3] > 8).fold(None, |b: Option<(u32, u32, u32, u32)>, (x, y, _)| {
        Some(b.map_or((x, y, x, y), |(x0, y0, x1, y1)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y))))
    });
    let Some((x0, y0, x1, y1)) = bounds else { return out };
    let (gw, gh) = (x1 - x0 + 1, y1 - y0 + 1);
    let fit = (w as f32 * 0.58) / gw.max(gh) as f32;
    let (tw, th) = (((gw as f32 * fit).round() as u32).max(1), ((gh as f32 * fit).round() as u32).max(1));
    let cropped = image::imageops::crop_imm(picture, x0, y0, gw, gh).to_image();
    let scaled = image::imageops::resize(&cropped, tw, th, image::imageops::FilterType::Lanczos3);
    let (ox, oy) = ((w - tw) / 2, (h - th) / 2);
    for (x, y, p) in scaled.enumerate_pixels() {
        let a = f32::from(p[3]) / 255.0;
        let at = (((oy + y) * w + ox + x) * 4) as usize;
        for c in 0..3 {
            out[at + c] = (f32::from(glyph[c]) * a + f32::from(out[at + c]) * (1.0 - a)).round() as u8;
        }
    }
    out
}

/// Turns RGBA pixels grey by their luminance, leaving the alpha as it was, and lifts the darkest
/// greys so a dark icon doesn't vanish on the dark window.
fn desaturate(pixels: &mut [u8]) {
    let (pixels, _) = pixels.as_chunks_mut::<4>();
    for p in pixels {
        let lum = 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]);
        let grey = (0x30 as f32 + lum * (255.0 - 0x30 as f32) / 255.0).round() as u8;
        p[..3].fill(grey);
    }
}

/// The FlowApps symbol mark: white on dark backgrounds, used for the app icon and card logos.
pub fn flowapps_logo(_dark_background: bool) -> ImageSource<'static> {
    egui::include_image!("../../../assets/flowapps-logo-only.svg")
}

/// The FlowApps symbol mark's width / height (its SVG view box: 63.4 × 42.91).
pub const FLOWAPPS_LOGO_ASPECT: f32 = 63.4 / 42.91;

/// A social service's logo (Simple Icons, white, for tinting), by its name in `catalog::SOCIAL`.
pub fn social(service: &str) -> Option<ImageSource<'static>> {
    Some(match service {
        "X" => egui::include_image!("../../../assets/social/x.svg"),
        "YouTube" => egui::include_image!("../../../assets/social/youtube.svg"),
        "TikTok" => egui::include_image!("../../../assets/social/tiktok.svg"),
        "Instagram" => egui::include_image!("../../../assets/social/instagram.svg"),
        "GitHub" => egui::include_image!("../../../assets/social/github.svg"),
        "Discord" => egui::include_image!("../../../assets/social/discord.svg"),
        "Website" => egui::include_image!("../../../assets/social/globe.svg"),
        "LinkedIn" => egui::include_image!("../../../assets/social/linkedin.svg"),
        _ => return None,
    })
}

/// The Lucide glyphs specified for launcher controls. Tint at the point of use.
pub fn glyph(name: &str) -> Option<ImageSource<'static>> {
    Some(match name {
        "arrow-right" => egui::include_image!("../../../assets/ui-icons/arrow-right.svg"),
        "arrow-up" => egui::include_image!("../../../assets/ui-icons/arrow-up.svg"),
        "arrow-up-right" => egui::include_image!("../../../assets/ui-icons/arrow-up-right.svg"),
        "bell" => egui::include_image!("../../../assets/ui-icons/bell.svg"),
        "boxes" => egui::include_image!("../../../assets/ui-icons/boxes.svg"),
        "check" => egui::include_image!("../../../assets/ui-icons/check.svg"),
        "chevron-down" => egui::include_image!("../../../assets/ui-icons/chevron-down.svg"),
        "copy" => egui::include_image!("../../../assets/ui-icons/copy.svg"),
        "download" => egui::include_image!("../../../assets/ui-icons/download.svg"),
        "ellipsis" => egui::include_image!("../../../assets/ui-icons/ellipsis.svg"),
        "grid-3x3" => egui::include_image!("../../../assets/ui-icons/grid-3x3.svg"),
        "layout-grid" => egui::include_image!("../../../assets/ui-icons/layout-grid.svg"),
        "list" => egui::include_image!("../../../assets/ui-icons/list.svg"),
        "minus" => egui::include_image!("../../../assets/ui-icons/minus.svg"),
        "paintbrush" => egui::include_image!("../../../assets/ui-icons/paintbrush.svg"),
        "palette" => egui::include_image!("../../../assets/ui-icons/palette.svg"),
        "pipette" => egui::include_image!("../../../assets/ui-icons/pipette.svg"),
        "plus" => egui::include_image!("../../../assets/ui-icons/plus.svg"),
        "puzzle" => egui::include_image!("../../../assets/ui-icons/puzzle.svg"),
        "refresh-cw" => egui::include_image!("../../../assets/ui-icons/refresh-cw.svg"),
        "search" => egui::include_image!("../../../assets/ui-icons/search.svg"),
        "settings" => egui::include_image!("../../../assets/ui-icons/settings.svg"),
        "sliders" => egui::include_image!("../../../assets/ui-icons/sliders.svg"),
        "sliders-horizontal" => egui::include_image!("../../../assets/ui-icons/sliders-horizontal.svg"),
        "square" => egui::include_image!("../../../assets/ui-icons/square.svg"),
        "star" => egui::include_image!("../../../assets/ui-icons/star.svg"),
        "star-filled" => egui::include_image!("../../../assets/ui-icons/star-filled.svg"),
        "x" => egui::include_image!("../../../assets/ui-icons/x.svg"),
        _ => return None,
    })
}

/// The header's Settings gear (Lucide, white, for tinting).
pub fn settings() -> ImageSource<'static> {
    egui::include_image!("../../../assets/ui-icons/settings.svg")
}

/// The header's announcements bell (Lucide, white, for tinting).
pub fn bell() -> ImageSource<'static> {
    egui::include_image!("../../../assets/ui-icons/bell.svg")
}

pub(crate) fn platform(name: &str) -> Option<ImageSource<'static>> {
    Some(match name {
        "macOS" => egui::include_image!("../../../assets/ui-icons/apple.svg"),
        "Windows" => egui::include_image!("../../../assets/ui-icons/windows.svg"),
        "Linux" => egui::include_image!("../../../assets/ui-icons/linux.svg"),
        "FreeBSD" => egui::include_image!("../../../assets/ui-icons/freebsd.svg"),
        name if name.eq_ignore_ascii_case("web") => social("Website")?,
        _ => return None,
    })
}

/// The FlowApps symbol, used in dialog headers.
pub fn artcraft_mark() -> ImageSource<'static> {
    egui::include_image!("../../../assets/flowapps-logo-only.svg")
}

fn nightly_icon_revision(id: &str) -> &'static str {
    flowapps_launcher_core::hosted_catalog::metadata(id).and_then(|m| m.nightly_icon_sha256.as_deref()).unwrap_or("bundled")
}

/// Deep-background nightly artwork: prefers the signed hosted catalog's nightly icon from
/// `getartcraft.com/launcher-nightly-icons/`, falling back to bundled artwork for offline use.
/// Community or future unknown brands retain their supplied artwork, never a runtime tint.
fn nightly_app(id: &str) -> Option<ImageSource<'static>> {
    if let Some(png) = flowapps_launcher_core::hosted_catalog::nightly_icon(id) {
        let revision = nightly_icon_revision(id);
        return Some(ImageSource::Bytes { uri: format!("bytes://nightly-icons/{id}/{revision}.png").into(), bytes: png.into() });
    }
    Some(match id {
        "photocraft" => egui::include_image!("../../../assets/nightly-icons/photocraft.png"),
        "vectorcraft" => egui::include_image!("../../../assets/nightly-icons/vectorcraft.png"),
        "filmcraft" => egui::include_image!("../../../assets/nightly-icons/filmcraft.png"),
        "lightcraft" => egui::include_image!("../../../assets/nightly-icons/lightcraft.png"),
        "pdfcraft" => egui::include_image!("../../../assets/nightly-icons/pdfcraft.png"),
        "effectcraft" => egui::include_image!("../../../assets/nightly-icons/effectcraft.png"),
        "anicraft" => egui::include_image!("../../../assets/nightly-icons/anicraft.png"),
        "designcraft" => egui::include_image!("../../../assets/nightly-icons/designcraft.png"),
        "figcraft" => egui::include_image!("../../../assets/nightly-icons/figcraft.png"),
        "soundcraft" => egui::include_image!("../../../assets/nightly-icons/soundcraft.png"),
        "wordcraft" => egui::include_image!("../../../assets/nightly-icons/wordcraft.png"),
        "deckcraft" => egui::include_image!("../../../assets/nightly-icons/deckcraft.png"),
        "cadcraft" => egui::include_image!("../../../assets/nightly-icons/cadcraft.png"),
        "gridcraft" => egui::include_image!("../../../assets/nightly-icons/gridcraft.png"),
        "texturecraft" => egui::include_image!("../../../assets/nightly-icons/texturecraft.png"),
        "materialcraft" => egui::include_image!("../../../assets/nightly-icons/materialcraft.png"),
        "craft-anything" => egui::include_image!("../../../assets/nightly-icons/craft-anything.png"),
        flowapps_launcher_core::catalog::LAUNCHER_ID => egui::include_image!("../../../assets/nightly-icons/artcraft-launcher.png"),
        _ => return app(id),
    })
}

/// Nightly-only artwork; the explicit translated Developer Build tag stays beside the title.
/// Stable cards and the ordinary Launcher's Settings hero never use these sources.
pub(crate) fn nightly_icon(ui: &mut egui::Ui, id: &str, name: &str, size: f32) {
    let Some(source) = nightly_app(id) else { return };
    let name = format!("{name} · {}", tl!("Developer Build"));
    ui.add(egui::Image::new(source).fit_to_exact_size(egui::Vec2::splat(size)).alt_text(crate::i18n::fmt(tl!("{name} icon"), &[("name", &name)])));
}

#[cfg(test)]
mod tests {
    use super::{app_image, desaturate, in_greys, nightly_app, nightly_icon_revision, set_custom};

    #[test]
    #[ignore = "written for ArtCraft's app catalog; port to the FlowApps catalog"]
    fn a_custom_icon_is_grey_while_its_app_is_not_installed() {
        let ctx = egui::Context::default();
        let texture = |in_colour| match app_image(&ctx, "photocraft", in_colour).unwrap().source(&ctx) {
            egui::ImageSource::Texture(texture) => Some(texture.id),
            _ => None,
        };
        let bundled_grey = texture(false);
        let red = egui::ColorImage::filled([2, 2], egui::Color32::RED);
        assert!(in_greys(&red).pixels.iter().all(|p| p.r() == p.g() && p.g() == p.b() && p.a() == 255));
        set_custom(&ctx, "photocraft", Some(red));
        assert!(texture(true).is_some() && texture(false).is_some());
        assert!(texture(false) != texture(true) && texture(false) != bundled_grey, "the grey copy is of the custom icon");
        set_custom(&ctx, "photocraft", None);
        assert_eq!(texture(false), bundled_grey, "Reset brings the bundled icon back, grey too");
    }

    #[test]
    fn nightly_icon_falls_back_to_bundled_or_app_icon_when_unactivated() {
        assert_eq!(nightly_icon_revision("photocraft"), "bundled");
        assert!(nightly_app("photocraft").is_some());
        assert!(nightly_app("nonexistent-app-id").is_none());
    }

    #[test]
    fn grey_pixels_have_no_colour_and_keep_their_alpha() {
        let mut px = [255, 0, 0, 200, 0, 128, 255, 17, 10, 10, 10, 255];
        desaturate(&mut px);
        for p in px.as_chunks::<4>().0 {
            assert!(p[0] == p[1] && p[1] == p[2], "{p:?}");
        }
        assert_eq!([px[3], px[7], px[11]], [200, 17, 255]);
        // Pure red is darker than pure white, and even the darkest grey is lifted off the black window.
        assert!(px[0] < 255 && px[8] >= 0x30);
    }
}

#[cfg(test)]
mod grey_tile_tests {
    use super::{BRAND_TILES, GREY_GLYPH, GREY_TILE, glyph_mask, grey_tile, on_tile};
    use flowapps_launcher_core::catalog::{SUITE, app_icon_png};

    fn grey(id: &str) -> (u32, Vec<u8>) {
        let picture = image::load_from_memory(app_icon_png(id).unwrap()).unwrap().to_rgba8();
        let own = BRAND_TILES.iter().any(|t| t.0 == id);
        assert!(own || glyph_mask(&picture).is_some(), "{id}: no glyph found, so its tile would not match the others");
        (picture.width(), if own { on_tile(&picture, GREY_TILE, GREY_GLYPH) } else { grey_tile(&picture) })
    }

    /// Every app that is not installed has the same tile, with a glyph in the same grey on it.
    #[test]
    fn every_app_has_the_same_grey_tile_and_glyph() {
        for app in &SUITE {
            let (w, px) = grey(app.id);
            let at = |x: u32, y: u32| px[((y * w + x) * 4) as usize..][..4].to_vec();
            let (near, mid, far) = (w / 16, w / 2, w - 1 - w / 16);
            for (x, y) in [(near, mid), (far, mid), (mid, near), (mid, far)] {
                assert_eq!(at(x, y), [GREY_TILE[0], GREY_TILE[1], GREY_TILE[2], 255], "{} tile at {x},{y}", app.id);
            }
            assert_eq!(at(0, 0)[3], 0, "{} corner", app.id);
            let solid = px.as_chunks::<4>().0.iter().filter(|p| p[..3] == GREY_GLYPH).count();
            assert!(solid * 100 > (w * w) as usize * 3, "{} has too little solid glyph: {solid}", app.id);
        }
    }

    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        let luminance = |c: [u8; 3]| {
            let [r, g, b] = c.map(|v| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_greys_meet_wcag_aa_in_both_themes() {
        assert!(contrast(GREY_GLYPH, GREY_TILE) >= 4.5, "glyph on tile {}", contrast(GREY_GLYPH, GREY_TILE));
        for t in [crate::theme::Tokens::DARK, crate::theme::Tokens::LIGHT] {
            let [r, g, b, _] = t.surface.to_array();
            assert!(contrast(GREY_TILE, [r, g, b]) >= 3.0, "tile on card {}", contrast(GREY_TILE, [r, g, b]));
        }
    }
}

#[cfg(test)]
mod preview_tests {
    #[test]
    #[ignore = "writes preview PNGs to $ICON_PREVIEW_DIR"]
    fn write_previews() {
        let Ok(dir) = std::env::var("ICON_PREVIEW_DIR") else { return };
        let apps = &flowapps_launcher_core::catalog::SUITE;
        let mut sheet = image::RgbaImage::from_pixel(136 * apps.len() as u32, 272, image::Rgba([0x14, 0x16, 0x1b, 255]));
        for (n, app) in apps.iter().enumerate() {
            let png = flowapps_launcher_core::catalog::app_icon_png(app.id).unwrap_or_default();
            let picture = image::load_from_memory(png).unwrap().to_rgba8();
            let tile = super::BRAND_TILES.iter().find(|t| t.0 == app.id);
            for (row, colour) in [true, false].into_iter().enumerate() {
                let px = match (tile, colour) {
                    (Some(&(_, t, g)), true) => super::on_tile(&picture, t, g),
                    (Some(_), false) => super::on_tile(&picture, super::GREY_TILE, super::GREY_GLYPH),
                    (None, true) => picture.clone().into_raw(),
                    (None, false) => super::grey_tile(&picture),
                };
                let icon = image::RgbaImage::from_raw(picture.width(), picture.height(), px).unwrap();
                let icon = image::imageops::resize(&icon, 128, 128, image::imageops::FilterType::Lanczos3);
                image::imageops::overlay(&mut sheet, &icon, n as i64 * 136 + 4, row as i64 * 136 + 4);
            }
        }
        sheet.save(format!("{dir}/icons.png")).unwrap();
    }
}
