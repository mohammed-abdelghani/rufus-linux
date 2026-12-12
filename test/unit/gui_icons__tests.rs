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
