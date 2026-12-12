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
