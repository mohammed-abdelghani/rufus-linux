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
mod tests {
    use super::*;

    #[test]
    fn every_icon_parses_and_rasterizes_with_ink() {
        for (kind, _) in ICON_SVG {
            // 24px: the thin-stroke glyphs (chevron, check) cover little ink
            // at 16px but still rasterize fully
            let bm = rasterize(kind, "#0078D7", 24).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            assert_eq!((bm.w, bm.h), (24, 24));
            // opaque pixels (alpha > 128) — real icon ink, not an empty render
            let ink = bm
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 128)
                .count();
            assert!(ink > 40, "{kind:?}: too little ink ({ink})");
        }
    }

    #[test]
    fn accent_blue_keeps_blue_in_the_blue_channel() {
        // regression: tiny-skia emits RGBA (byteorder: RGBA) — treating the
        // bitmap as BGBA swapped R/B and rendered the accent blue as orange
        let bm = rasterize(IconKind::Globe, "#0078D7", 16).unwrap();
        let px = bm
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .find(|p| p[3] > 128)
            .unwrap();
        assert!(px[2] > px[0], "accent blue must have B > R, got {px:?}");
    }

    #[test]
    fn icons_scale_and_colours_differ() {
        let small = rasterize(IconKind::Globe, "#0078D7", 16).unwrap();
        let big = rasterize(IconKind::Globe, "#0078D7", 32).unwrap();
        let ink = |bm: &IconBitmap| {
            bm.data
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 128)
                .count()
        };
        // more pixels covered at the larger size (anti-aliased stroke scales)
        assert!(ink(&big) > ink(&small), "scaling must cover more pixels");
        // same shape, different colour: the blue channel carries the accent
        let grey = rasterize(IconKind::Globe, "#A0A0A0", 16).unwrap();
        let blue_at = |bm: &IconBitmap, i: usize| bm.data[i + 2];
        assert_ne!(
            blue_at(&small, 8 * 16 * 4 + 8 * 4),
            blue_at(&grey, 8 * 16 * 4 + 8 * 4)
        );
    }
}

#[cfg(test)]
mod sheet {
    use super::*;

    /// Dev-only: writes /tmp/rufus-icons.png — every icon at 16px (as the
    /// toolbar draws them) and 32px, on the dialog background, x4 zoomed.
    #[test]
    fn dump_contact_sheet() {
        let kinds: Vec<IconKind> = ICON_SVG.iter().map(|(k, _)| *k).collect();
        let bg: [u8; 3] = [0xF0, 0xF0, 0xF0];
        let zoom = 4usize;
        let cell = 40usize;
        let (w, h) = (cell * kinds.len() * zoom, cell * 2 * zoom);
        let mut rgb = vec![0u8; w * h * 3];
        for px in rgb.as_chunks_mut::<3>().0 {
            px.copy_from_slice(&bg);
        }
        for (row, size) in [16usize, 32usize].into_iter().enumerate() {
            for (col, kind) in kinds.iter().enumerate() {
                let bm = rasterize(*kind, "#0078D7", size as u32).unwrap();
                let ox = col * cell * zoom + (cell * zoom - size * zoom) / 2;
                let oy = row * cell * zoom + (cell * zoom - size * zoom) / 2;
                for y in 0..size {
                    for x in 0..size {
                        let i = (y * size + x) * 4;
                        let (a, r, g, b) = (
                            bm.data[i + 3] as u32,
                            bm.data[i] as u32,
                            bm.data[i + 1] as u32,
                            bm.data[i + 2] as u32,
                        );
                        if a == 0 {
                            continue;
                        }
                        // premultiplied over bg
                        let blend = |c: u32| (c + bg[0] as u32 * (255 - a) / 255) as u8;
                        for zy in 0..zoom {
                            for zx in 0..zoom {
                                let dx = ox + x * zoom + zx;
                                let dy = oy + y * zoom + zy;
                                let o = (dy * w + dx) * 3;
                                rgb[o] = blend(r);
                                rgb[o + 1] = blend(g);
                                rgb[o + 2] = blend(b);
                            }
                        }
                    }
                }
            }
        }
        // minimal PNG writer (stored, no compression tricks)
        let mut raw = Vec::new();
        for y in 0..h {
            raw.push(0);
            raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
        }
        fn chunk(out: &mut Vec<u8>, t: &[u8; 4], d: &[u8]) {
            out.extend_from_slice(&(d.len() as u32).to_be_bytes());
            let mut c = t.to_vec();
            c.extend_from_slice(d);
            let crc = {
                let mut crc = 0xFFFF_FFFFu32;
                for &b in &c {
                    crc ^= b as u32;
                    for _ in 0..8 {
                        crc = if crc & 1 != 0 {
                            crc >> 1 ^ 0xEDB8_8320
                        } else {
                            crc >> 1
                        };
                    }
                }
                !crc
            };
            out.extend_from_slice(&c);
            out.extend_from_slice(&crc.to_be_bytes());
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &zlib_stored(&raw));
        chunk(&mut png, b"IEND", &[]);
        std::fs::write("/tmp/rufus-icons.png", png).unwrap();
    }

    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        for (n, blk) in data.chunks(65535).enumerate() {
            let last = (n + 1) * 65535 >= data.len();
            out.push(if last { 1 } else { 0 });
            out.extend_from_slice(&(blk.len() as u16).to_le_bytes());
            out.extend_from_slice(&(!(blk.len() as u16)).to_le_bytes());
            out.extend_from_slice(blk);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &x in data {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        out.extend_from_slice(&((b << 16) | a).to_be_bytes());
        out
    }
}
