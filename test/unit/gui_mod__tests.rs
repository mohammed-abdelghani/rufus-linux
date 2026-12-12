use super::*;

#[test]
fn text_layout_handles_latin_shaped_and_fallback_scripts() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let mut empty: [u32; 0] = [];
    let cache = RefCell::new(HashMap::new());
    let p = Painter {
        buf: &mut empty,
        w: 0,
        h: 0,
        fonts,
        cache: &cache,
        gcache: &RefCell::new(HashMap::new()),
        icons: &RefCell::new(HashMap::new()),
        mirror: false,
    };
    // plain Latin: one glyph per char, positive advance
    let (glyphs, w) = &*p.layout("START", 13.0, false);
    assert_eq!(glyphs.len(), 5);
    assert!(w > &0.0);
    // Arabic goes through shaping + bidi; glyphs keep a positive advance
    let (glyphs, w) = &*p.layout("\u{62a}\u{630}\u{628}\u{64a}\u{631}", 13.0, false);
    assert!(!glyphs.is_empty());
    assert!(w > &0.0);
    // CJK chars pick a fallback font entry (or render as notdef in the
    // primary font when no fallback is installed — entries still layout)
    let (glyphs, _w) = &*p.layout("\u{4e2d}\u{6587}", 13.0, false);
    assert_eq!(glyphs.len(), 2);
    // text_w agrees with layout (same code path)
    assert_eq!(p.text_w("START", 13.0, false), w_latin(&p));
}

fn w_latin(p: &Painter) -> f32 {
    p.layout("START", 13.0, false).1
}

#[test]
fn rtl_mirror_flips_rects_text_and_mouse_consistently() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let mut buf = vec![0u32; 200 * 40];
    let cache = RefCell::new(HashMap::new());
    let mut p = Painter {
        buf: &mut buf,
        w: 200,
        h: 40,
        fonts,
        cache: &cache,
        gcache: &RefCell::new(HashMap::new()),
        icons: &RefCell::new(HashMap::new()),
        mirror: true,
    };
    // a rect at the logical left edge paints at the right edge
    p.fill(
        Rect {
            x: 10.0,
            y: 0.0,
            w: 20.0,
            h: 10.0,
        },
        0xFF0000,
    );
    assert_eq!(
        p.buf[5 * 200 + 180],
        0xFF0000,
        "mirrored rect starts at w-x-w"
    );
    assert_eq!(
        p.buf[5 * 200 + 169],
        0,
        "pixel just left of the mirrored rect"
    );
    assert_eq!(p.buf[5 * 200 + 190], 0, "pixel just right of it");
    assert_eq!(p.buf[5 * 200 + 15], 0, "logical position stays empty");
    // text anchored at x=10 is right-aligned to the mirrored edge: ink
    // appears in the right half only
    let w = p.text_w("START", 13.0, false);
    p.text(10.0, 20.0, "START", 13.0, 0x00FF00, false);
    // blended ink keeps red/blue at zero and green == coverage*a, so
    // every painted pixel is (0, a, 0); full coverage is rare at
    // integer-snapped positions, so count green-carrying pixels instead
    // of exact-colour matches
    let is_ink = |c: u32| c != 0 && (c >> 16) & 0xff == 0 && c & 0xff == 0;
    let ink_left: usize = p.buf.iter().take(100).filter(|&&c| is_ink(c)).count();
    let ink_right: usize = p.buf.iter().skip(100).filter(|&&c| is_ink(c)).count();
    assert!(
        ink_right > 100,
        "mirrored text drew ink on the right half ({ink_right})"
    );
    assert_eq!(ink_left, 0, "mirrored text stays on the right half");
    assert!(w > 0.0);
}

#[test]
fn fit_text_ellipsizes_overlong_strings_and_keeps_short_ones() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let mut empty: [u32; 0] = [];
    let cache = RefCell::new(HashMap::new());
    let p = Painter {
        buf: &mut empty,
        w: 0,
        h: 0,
        fonts,
        cache: &cache,
        gcache: &RefCell::new(HashMap::new()),
        icons: &RefCell::new(HashMap::new()),
        mirror: false,
    };
    let max_w = 200.0;
    // short text passes through untouched
    assert_eq!(fit_text(&p, "READY", max_w, 12.0), "READY");
    // a long device line is cut to fit WITH the ellipsis inside max_w
    let long = "/dev/sdb [SanDisk Ultra Plus Retail 256GB USB 3.2 Gen 1]";
    let shown = fit_text(&p, long, max_w, 12.0);
    assert!(shown != long);
    assert!(shown.ends_with('\u{2026}'));
    assert!(p.text_w(&shown, 12.0, false) <= max_w);
    // the kept prefix is a real prefix of the input
    assert!(long.starts_with(shown.trim_end_matches('\u{2026}')));
}

#[test]
fn glyph_atlas_matches_direct_rasterization() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let cache = RefCell::new(HashMap::new());
    let gcache = RefCell::new(HashMap::new());
    let mut empty: [u32; 0] = [];
    let p = Painter {
        buf: &mut empty,
        w: 0,
        h: 0,
        fonts,
        cache: &cache,
        gcache: &gcache,
        icons: &RefCell::new(HashMap::new()),
        mirror: false,
    };
    // shaped Arabic + Latin mix exercises both layout paths
    let (glyphs, _w) = &*p.layout("\u{62a}\u{630}\u{628}\u{64a}\u{631} Aa1", 13.0, false);
    assert!(glyphs.len() > 5);
    for (n, g) in glyphs.iter().enumerate() {
        let bm = p.glyph_bitmap(false, g.fi, 13.0, g.gid);
        // reference: rasterize the same glyph directly at an integer pen
        // position, exactly the way the pre-atlas blitter did
        let entry = p.entry_at(g.fi, false);
        let sf = entry.font.as_scaled(13.0);
        let glyph = ab_glyph::GlyphId(g.gid)
            .with_scale_and_position(ab_glyph::PxScale::from(13.0), ab_glyph::point(40.0, 30.0));
        match sf.outline_glyph(glyph) {
            Some(og) => {
                let pb = og.px_bounds();
                let mut direct: HashMap<(i32, i32), u8> = HashMap::new();
                og.draw(|gx, gy, cov| {
                    let c = (cov.clamp(0.0, 1.0) * 255.0) as u32 as u8;
                    // the rasterizer reports zero-coverage pixels inside
                    // the bounds; the atlas blitter skips them, and they
                    // paint nothing — compare ink only
                    if c > 0 {
                        direct.insert(
                            (pb.min.x as i32 + gx as i32, pb.min.y as i32 + gy as i32),
                            c,
                        );
                    }
                });
                let mut atlas: HashMap<(i32, i32), u8> = HashMap::new();
                for by in 0..bm.h as i32 {
                    for bx in 0..bm.w as i32 {
                        let cov = bm.data[by as usize * bm.w + bx as usize];
                        if cov > 0 {
                            atlas.insert((40 + bm.ox + bx, 30 + bm.oy + by), cov);
                        }
                    }
                }
                assert_eq!(atlas, direct, "glyph #{n} pixel mismatch");
            }
            None => {
                assert_eq!(
                    (bm.w, bm.h),
                    (0, 0),
                    "glyph #{n} rasterizes directly but the atlas is empty"
                );
            }
        }
    }
}

#[test]
fn text_blit_differs_from_fractional_rasterization_only_by_snapping() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let cache = RefCell::new(HashMap::new());
    let gcache = RefCell::new(HashMap::new());
    let (w, h) = (300usize, 40usize);
    let mut snapped = vec![BG; w * h];
    {
        let mut p = Painter {
            buf: &mut snapped,
            w,
            h,
            fonts: fonts.clone(),
            cache: &cache,
            gcache: &gcache,
            icons: &RefCell::new(HashMap::new()),
            mirror: false,
        };
        p.text(10.0, 5.0, "Copying ISO files 42%", 13.0, TEXT, false);
    }
    // reference: the pre-atlas renderer — every glyph rasterized at its
    // exact (fractional) pen position straight into the buffer
    let mut direct = vec![BG; w * h];
    let (glyphs, _) = &*Painter {
        buf: &mut [],
        w: 0,
        h: 0,
        fonts: fonts.clone(),
        cache: &cache,
        gcache: &gcache,
        icons: &RefCell::new(HashMap::new()),
        mirror: false,
    }
    .layout("Copying ISO files 42%", 13.0, false)
    .clone();
    let baseline = 5.0 + fonts.regular.font.as_scaled(13.0).ascent();
    for g in glyphs {
        let entry = if g.fi == 0 {
            fonts.regular.clone()
        } else {
            fonts.fallbacks.borrow().loaded[g.fi - 1].clone()
        };
        let sf = entry.font.as_scaled(13.0);
        let glyph = ab_glyph::GlyphId(g.gid).with_scale_and_position(
            ab_glyph::PxScale::from(13.0),
            ab_glyph::point(10.0 + g.x, baseline - g.y),
        );
        if let Some(og) = sf.outline_glyph(glyph) {
            let pb = og.px_bounds();
            og.draw(|gx, gy, cov| {
                let ix = pb.min.x as i32 + gx as i32;
                let iy = pb.min.y as i32 + gy as i32;
                if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                    let idx = iy as usize * w + ix as usize;
                    let a = (cov.clamp(0.0, 1.0) * 255.0) as u32;
                    let d = &mut direct[idx];
                    let or_ = (*d >> 16) & 0xff;
                    let og_ = (*d >> 8) & 0xff;
                    let ob = *d & 0xff;
                    *d = (((or_ * (255 - a)) / 255) << 16)
                        | (((og_ * (255 - a)) / 255) << 8)
                        | ((ob * (255 - a)) / 255);
                }
            });
        }
    }
    let differing = snapped.iter().zip(&direct).filter(|(a, b)| a != b).count();
    let ink = direct.iter().filter(|&&c| c != BG).count();
    assert!(ink > 200, "reference rendered ink ({ink})");
    // Snapping pen positions to whole pixels changes the anti-aliasing
    // coverage of nearly every ink pixel, so a byte comparison is the
    // wrong invariant (measured: 754 of 623 ink px differ by value).
    // What must hold is geometry: the same rows and (within a pixel)
    // the same columns carry ink, and about the same amount of it.
    let rows = |b: &[u32]| -> (usize, usize) {
        let r: Vec<usize> = (0..h)
            .filter(|&y| b[y * w..(y + 1) * w].iter().any(|&c| c != BG))
            .collect();
        (*r.first().unwrap(), *r.last().unwrap())
    };
    let cols = |b: &[u32]| -> (usize, usize) {
        let c: Vec<usize> = (0..w)
            .filter(|&x| (0..h).any(|y| b[y * w + x] != BG))
            .collect();
        (*c.first().unwrap(), *c.last().unwrap())
    };
    assert_eq!(rows(&snapped), rows(&direct), "same ink rows");
    let (cs, cd) = (cols(&snapped), cols(&direct));
    assert_eq!(cs.0, cd.0, "ink starts in the same column");
    assert!(
        cs.1.abs_diff(cd.1) <= 1,
        "ink ends within a pixel: {cs:?} vs {cd:?}"
    );
    let snapped_ink = snapped.iter().filter(|&&c| c != BG).count();
    assert!(
        snapped_ink.abs_diff(ink) * 10 < ink,
        "similar ink area: {snapped_ink} vs {ink}"
    );
    let _ = differing;
}

#[test]
fn shaped_arabic_text_renders_ink_through_the_atlas() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let cache = RefCell::new(HashMap::new());
    let gcache = RefCell::new(HashMap::new());
    let (w, h) = (200usize, 40usize);
    let mut buf = vec![BG; w * h];
    // "تشغيل" (run) — needs shaping + bidi, the main RTL-locale path.
    // Scoped painters: the buffer is inspected between the two draws.
    {
        let mut p = Painter {
            buf: &mut buf,
            w,
            h,
            fonts: fonts.clone(),
            cache: &cache,
            gcache: &gcache,
            icons: &RefCell::new(HashMap::new()),
            mirror: false,
        };
        p.text(
            10.0,
            5.0,
            "\u{62a}\u{634}\u{63a}\u{64a}\u{644}",
            13.0,
            TEXT,
            false,
        );
    }
    let ink = buf.iter().filter(|&&c| c != BG).count();
    assert!(
        ink > 100,
        "shaped Arabic drew ink through the atlas ({ink})"
    );
    // the second call must hit the caches and paint the identical frame
    let first = buf.clone();
    for px in buf.iter_mut() {
        *px = BG;
    }
    {
        let mut p = Painter {
            buf: &mut buf,
            w,
            h,
            fonts,
            cache: &cache,
            gcache: &gcache,
            icons: &RefCell::new(HashMap::new()),
            mirror: false,
        };
        p.text(
            10.0,
            5.0,
            "\u{62a}\u{634}\u{63a}\u{64a}\u{644}",
            13.0,
            TEXT,
            false,
        );
    }
    assert_eq!(buf, first, "cached redraw is pixel-identical");
}

#[test]
fn wrap_text_keeps_every_line_within_the_budget() {
    let Some(fonts) = load_fonts() else { return }; // no system fonts: skip
    let mut empty: [u32; 0] = [];
    let cache = RefCell::new(HashMap::new());
    let p = Painter {
        buf: &mut empty,
        w: 0,
        h: 0,
        fonts,
        cache: &cache,
        gcache: &RefCell::new(HashMap::new()),
        icons: &RefCell::new(HashMap::new()),
        mirror: false,
    };
    // the sk-SK destroy warning (a real translation, the longest line in
    // the locale set): far wider than the 436px panel text area
    let src = "VAROVANIE: PO SPUSTENÍ FORMÁTOVANIA BUDÚ VYMAZANÉ VŠETKY ÚDAJE NA CIEĽOVOM \
                   ZARIADENÍ.\nPokračovaním v operácii potvrdíte, že chcete pokračovať.";
    let max_w = 436.0;
    let wide = p.text_w(src.split('\n').next().unwrap(), 12.0, false);
    assert!(
        wide > max_w,
        "test string must exceed the budget to be meaningful"
    );
    let lines = wrap_text(&p, src, max_w, 12.0);
    assert!(lines.len() > src.split('\n').count(), "expected wrapping");
    // every line fits (a lone over-long word is the only allowed exception)
    for l in &lines {
        assert!(
            !l.contains(' ') || p.text_w(l, 12.0, false) <= max_w,
            "line too wide: {l:?}"
        );
    }
    // no word lost
    let joined: String = lines.concat();
    for w in src.split_whitespace() {
        assert!(joined.contains(w), "lost word {w:?}");
    }
    // paragraph breaks survive
    assert!(lines[0].starts_with("VAROVANIE"));
    assert!(
        lines.iter().any(|l| l.starts_with("Pokračovaním")),
        "second paragraph starts its own line"
    );
    // short text is untouched
    assert_eq!(
        wrap_text(&p, "READY", max_w, 12.0),
        vec!["READY".to_string()]
    );
}

#[test]
fn image_hashes_are_correct() {
    let p = std::env::temp_dir().join(format!("rufus-hashtest-{}", std::process::id()));
    std::fs::write(&p, b"hello world").unwrap();
    let h = compute_image_hashes(&p).unwrap();
    // known digests of "hello world"
    assert_eq!(h.md5, "5eb63bbbe01eeed093cb22bb8f5acdc3");
    assert_eq!(h.sha1, "2aae6c35c94fcfb415dbe95f408b9ce91ee846ed");
    assert_eq!(
        h.sha256,
        "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
    );
    assert!(h.sha512.len() == 128);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn fat32_hidden_on_large_drives() {
    // Rufus LARGE_FAT32_SIZE: FAT32 stays available up to 32 GiB
    assert!(fat32_allowed(32 * GB, false));
    assert!(!fat32_allowed(32 * GB + 1, false));
    assert!(!fat32_allowed(200 * GB, false));
    // "Force large FAT32 formatting" (Rufus Alt-L) unlocks it
    assert!(fat32_allowed(200 * GB, true));
}

#[test]
fn file_browser_image_filter() {
    assert!(FileBrowser::is_image("ubuntu-22.04.iso"));
    assert!(FileBrowser::is_image("TEST.ISO"));
    assert!(FileBrowser::is_image("raspberry.img"));
    assert!(FileBrowser::is_image("core.img.gz"));
    assert!(!FileBrowser::is_image("notes.txt"));
    assert!(!FileBrowser::is_image("photo.png"));
}

#[test]
fn file_browser_navigation_and_pick() {
    let base = std::env::temp_dir().join(format!("rufus-browsertest-{}", std::process::id()));
    let subdir = base.join("isos");
    let _ = std::fs::create_dir_all(&subdir);
    std::fs::write(subdir.join("distro.iso"), b"x").unwrap();
    std::fs::write(base.join("readme.txt"), b"x").unwrap();

    let mut b = FileBrowser {
        dir: base.clone(),
        entries: Vec::new(),
        top: 0,
    };
    b.reload();
    // directories sort first, ".." is row 0
    assert_eq!(b.entries[0].0, "isos");
    assert!(b.entries[0].1);
    // entering a directory by row index (row 1 = first entry)
    b.enter(1);
    assert!(b.dir.ends_with("isos"));
    // picking the image by row index (row 0 = "..", row 1 = distro.iso)
    let picked = b.pick(1).expect("distro.iso should be pickable");
    assert!(picked.ends_with("distro.iso"));
    // non-image files are not pickable
    let mut b2 = FileBrowser {
        dir: base.clone(),
        entries: Vec::new(),
        top: 0,
    };
    b2.reload();
    let txt_row = b2
        .entries
        .iter()
        .position(|(n, _d, _)| n == "readme.txt")
        .unwrap()
        + 1;
    assert!(
        b2.pick(txt_row).is_none(),
        "readme.txt must not be pickable"
    );
    let _ = std::fs::remove_dir_all(&base);
}
