//! SVG icon set (assets/icons/*.svg) rasterized with resvg.
//!
//! FIX(icons-svg): the toolbar glyphs were hand-assembled from fill rects
//! and discs — serviceable, but blocky and without anti-aliased curves.
//! Real vector icons render smoothly at any size. Each asset is embedded
//! via include_str! (like the boot assets), rasterized once per
//! (kind, colour scheme, size) into a premultiplied-RGBA bitmap and
//! alpha-composited over the framebuffer.

use anyhow::Context as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use super::{App, IconKind};

/// A rasterized icon: premultiplied RGBA bytes straight from tiny-skia.
pub(super) struct IconBitmap {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) data: Vec<u8>,
}

const ICON_SVG: [(IconKind, &str); 9] = [
    (
        IconKind::Globe,
        include_str!("../../assets/icons/globe.svg"),
    ),
    (IconKind::Disk, include_str!("../../assets/icons/disk.svg")),
    (IconKind::Info, include_str!("../../assets/icons/info.svg")),
    (
        IconKind::Settings,
        include_str!("../../assets/icons/settings.svg"),
    ),
    (IconKind::Log, include_str!("../../assets/icons/log.svg")),
    (
        IconKind::CheckCircle,
        include_str!("../../assets/icons/check-circle.svg"),
    ),
    (
        IconKind::ChevronDown,
        include_str!("../../assets/icons/chevron-down.svg"),
    ),
    (
        IconKind::Check,
        include_str!("../../assets/icons/check.svg"),
    ),
    (
        IconKind::HelpCircle,
        include_str!("../../assets/icons/help-circle.svg"),
    ),
];

fn svg_source(kind: IconKind) -> &'static str {
    ICON_SVG
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, s)| *s)
        .expect("icon asset registered")
}

/// The assets carry `#ICON` placeholders; bake the 0xRRGGBB colour in.
fn hex_color(color: u32) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (color >> 16) & 0xff,
        (color >> 8) & 0xff,
        color & 0xff
    )
}

/// Rasterize an icon into a square `px`-pixel premultiplied-RGBA bitmap.
fn rasterize(kind: IconKind, color: &str, px: u32) -> anyhow::Result<IconBitmap> {
    let src = svg_source(kind).replace("#ICON", color);
    let tree = resvg::usvg::Tree::from_str(
        &src,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .map_err(|e| anyhow::anyhow!("icon parse failed: {e}"))?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px).context("icon pixmap alloc")?;
    let s = px as f32 / tree.size().width();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(s, s),
        &mut pixmap.as_mut(),
    );
    Ok(IconBitmap {
        w: px as usize,
        h: px as usize,
        data: pixmap.data().to_vec(),
    })
}

/// Cache key: (kind, colour, size).
pub(super) type IconCache = RefCell<HashMap<(u8, u32, u32), Arc<IconBitmap>>>;

/// Rasterize once per (kind, colour, size), then reuse. Shared by App
/// (pre-fetch before the painter borrow) and Painter (on-demand blits).
pub(super) fn cached(cache: &IconCache, kind: IconKind, color: u32, px: u32) -> Arc<IconBitmap> {
    let key = (kind as u8, color, px);
    if let Some(hit) = cache.borrow().get(&key) {
        return Arc::clone(hit);
    }
    let hex = hex_color(color);
    let bm = Arc::new(rasterize(kind, &hex, px).unwrap_or_else(|e| {
        tracing::warn!("icon {kind:?} rasterization failed: {e}");
        // an empty bitmap blits nothing — the widget itself stays usable
        IconBitmap {
            w: 0,
            h: 0,
            data: Vec::new(),
        }
    }));
    let mut cache = cache.borrow_mut();
    // the icon set is fixed and small; the cap only guards a future
    // dynamic-size caller
    if cache.len() >= 512 {
        cache.clear();
    }
    cache.insert(key, Arc::clone(&bm));
    bm
}

impl App {
    /// FIX(icons-svg): rasterize once per (kind, colour, size), then reuse.
    pub(super) fn icon_bitmap(&self, kind: IconKind, color: u32, px: u32) -> Arc<IconBitmap> {
        cached(&self.icon_cache, kind, color, px)
    }
}

#[cfg(test)]
#[path = "../../test/unit/gui_icons__tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../test/unit/gui_icons__sheet.rs"]
mod sheet;
