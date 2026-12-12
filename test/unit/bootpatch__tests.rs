use super::*;

// ---- GRUB2 ----

/// A synthetic core.img of `sectors` sectors with the pristine diskboot
/// blocklist area (all zeros).
fn fake_core(sectors: usize) -> Vec<u8> {
    let mut core = vec![0u8; sectors * 512];
    core[0] = 0x52; // diskboot prologue markers
    core[1] = 0x56;
    core[0x146] = 0xC3; // last code byte, like the real asset
    core
}

fn read_entry(core: &[u8], k: usize) -> (u64, u16, u16) {
    let off = GRUB_BLOCKLIST_TOP - k * GRUB_BLOCKLIST_ENTRY;
    let start = u64::from_le_bytes(core[off..off + 8].try_into().unwrap());
    let len = u16::from_le_bytes(core[off + 8..off + 10].try_into().unwrap());
    let seg = u16::from_le_bytes(core[off + 10..off + 12].try_into().unwrap());
    (start, len, seg)
}

#[test]
fn grub_blocklist_contiguous() {
    // 85 contiguous sectors at volume LBA 1000, partition at 2048 —
    // exactly the shape of assets/core.img on a fresh volume
    let mut core = fake_core(85);
    let lbas: Vec<u64> = (1000..1085).collect();
    patch_core_blocklists(&mut core, &lbas, 2048).unwrap();
    // entry 0 covers sectors 1..84 (sector 0 belongs to boot.img)
    assert_eq!(read_entry(&core, 0), (2048 + 1001, 84, 0x820));
    // terminator below the last entry
    assert_eq!(&core[0x1E8..0x1F4], &[0u8; 12]);
    // no residue anywhere else in the blocklist area
    assert!(core[0x14C..0x1F4].iter().all(|&b| b == 0));
}

#[test]
fn grub_blocklist_fragmented_and_segments() {
    let mut core = fake_core(10);
    // sectors: 0-2 @10..13, 3-4 @20..22, 5-9 @30..35
    let mut lbas = vec![10, 11, 12, 20, 21, 30, 31, 32, 33, 34];
    lbas.truncate(10);
    patch_core_blocklists(&mut core, &lbas, 100).unwrap();
    assert_eq!(read_entry(&core, 0), (100 + 11, 2, 0x820));
    assert_eq!(read_entry(&core, 1), (100 + 20, 2, 0x820 + 2 * 32));
    assert_eq!(read_entry(&core, 2), (100 + 30, 5, 0x820 + 4 * 32));
}

#[test]
fn grub_blocklist_rejects_fragmentation_and_size() {
    // 16 extents -> over the 15-slot table
    let mut core = fake_core(32);
    let lbas: Vec<u64> = (0..32).map(|i| i * 100).collect();
    assert!(patch_core_blocklists(&mut core, &lbas, 0)
        .unwrap_err()
        .to_string()
        .contains("fragmented"));
    // over the 888-sector grub cap
    let mut core = fake_core(900);
    let lbas: Vec<u64> = (0..900).collect();
    assert!(patch_core_blocklists(&mut core, &lbas, 0)
        .unwrap_err()
        .to_string()
        .contains("too big"));
}

#[test]
fn grub_boot_bpb_and_kernel_sector() {
    let mut boot = crate::engine::GRUB2_BOOT.to_vec();
    let mut vbr = vec![0u8; 512];
    for (i, b) in vbr.iter_mut().enumerate().skip(3).take(0x5A - 3) {
        *b = (i & 0xFF) as u8; // recognizable BPB bytes
    }
    vbr[510..512].copy_from_slice(&[0x55, 0xAA]);
    patch_grub_boot(&mut boot, &vbr, 2048 + 500).unwrap();
    assert_eq!(&boot[3..0x5A], &vbr[3..0x5A]);
    assert_eq!(
        u64::from_le_bytes(boot[0x5C..0x64].try_into().unwrap()),
        2548
    );
    assert_eq!(boot[0x64], 0xFF);
    // untouched boot.img fields
    assert_eq!(&boot[0x5A..0x5C], &[0x00, 0x80]); // kernel_address
    assert_eq!(&boot[510..512], &[0x55, 0xAA]);
}

// ---- syslinux ----

fn ldlinux_v6() -> &'static [u8] {
    crate::engine::LDLINUX_V6_SYS
}
fn ldlinux_v4() -> &'static [u8] {
    crate::engine::LDLINUX_V4_SYS
}

#[test]
fn blank_adv_structure() {
    let adv = blank_adv();
    for half in adv.as_chunks::<512>().0 {
        assert_eq!(
            u32::from_le_bytes(half[0..4].try_into().unwrap()),
            0x5A2D_2FA5
        );
        // checksum balance: dword[4] + sum(dwords 8..508) == 0xA3041767
        let mut sum = u32::from_le_bytes(half[4..8].try_into().unwrap());
        for d in half[8..508].as_chunks::<4>().0 {
            sum = sum.wrapping_add(u32::from_le_bytes(*d));
        }
        assert_eq!(sum, 0xA304_1767);
        assert_eq!(
            u32::from_le_bytes(half[508..512].try_into().unwrap()),
            0xDD28_BF64
        );
    }
}

#[test]
fn build_file_pads_and_appends_adv() {
    let f = build_ldlinux_file(ldlinux_v6());
    let img_sectors = ldlinux_v6().len().div_ceil(512);
    assert_eq!(f.len(), img_sectors * 512 + 1024);
    assert_eq!(&f[..ldlinux_v6().len()], ldlinux_v6());
    // padding is zero and the ADV halves are identical
    assert!(f[ldlinux_v6().len()..img_sectors * 512]
        .iter()
        .all(|&b| b == 0));
    assert_eq!(
        f[img_sectors * 512..img_sectors * 512 + 512],
        f[img_sectors * 512 + 512..]
    );
}

/// ext-patch-area offsets read out of a patched ldlinux.sys buffer.
fn epa_fields(file: &[u8]) -> (usize, usize, usize) {
    let epa_off = u16::from_le_bytes(
        file[0x18 + PA_EPA_OFFSET..0x18 + PA_EPA_OFFSET + 2]
            .try_into()
            .unwrap(),
    ) as usize;
    let u16_at = |off: usize| u16::from_le_bytes(file[off..off + 2].try_into().unwrap()) as usize;
    (
        u16_at(epa_off + EPA_ADV_PTR),
        u16_at(epa_off + EPA_SECPTR),
        u16_at(epa_off + EPA_SECPTR_CNT),
    )
}

/// Reconstruct the checksum independently: sum over the whole patched
/// image (with the checksum field zeroed) must equal 0x3EB202FE - csum.
fn recompute_checksum(file: &[u8], raw_len: usize) -> u32 {
    let cs = 0x18 + PA_CHECKSUM; // magic sits at 0x18 in our assets
    let mut sum = 0u32;
    let domain = raw_len & !3;
    for (i, chunk) in file[..domain].as_chunks::<4>().0.iter().enumerate() {
        let mut v = u32::from_le_bytes(*chunk);
        if i * 4 == cs {
            v = 0; // the field is zeroed before the installer sums
        }
        sum = sum.wrapping_add(v);
    }
    LDLINUX_MAGIC.wrapping_sub(sum)
}

#[test]
fn patch_v6_contiguous() {
    let image = ldlinux_v6();
    let raw_len = image.len();
    let mut file = build_ldlinux_file(image);
    let nsect = file.len() / 512;
    assert_eq!(nsect, 136);
    let lbas: Vec<u64> = (5000..5000 + nsect as u64).collect();
    let patch = patch_ldlinux(&mut file, raw_len, &lbas).unwrap();

    // patch-area counters (magic dword at 0x18)
    assert_eq!(
        u16::from_le_bytes(
            file[0x18 + PA_DATA_SECTORS..0x18 + PA_DATA_SECTORS + 2]
                .try_into()
                .unwrap()
        ),
        134
    );
    assert_eq!(
        u16::from_le_bytes(
            file[0x18 + PA_ADV_SECTORS..0x18 + PA_ADV_SECTORS + 2]
                .try_into()
                .unwrap()
        ),
        2
    );
    assert_eq!(
        u32::from_le_bytes(
            file[0x18 + PA_DWORDS..0x18 + PA_DWORDS + 4]
                .try_into()
                .unwrap()
        ),
        (raw_len >> 2) as u32
    );

    // extents: base for sector 1 is 0x8200, so the first run stops at
    // the 64 KiB boundary (63 sectors); the rest is contiguous
    let (advptr, secptr, secptr_cnt) = epa_fields(&file);
    assert_eq!(secptr, 0x1EE);
    assert_eq!(advptr, 0x16D8);
    assert_eq!(secptr_cnt, 192);
    let rd_ext = |k: usize| {
        let e = &file[secptr + k * 10..secptr + k * 10 + 10];
        (
            u64::from_le_bytes(e[0..8].try_into().unwrap()),
            u16::from_le_bytes(e[8..10].try_into().unwrap()),
        )
    };
    assert_eq!(rd_ext(0), (5001, 63));
    assert_eq!(rd_ext(1), (5064, 70));
    assert_eq!(rd_ext(2), (0, 0)); // terminator

    // ADV pointers = last two sectors
    assert_eq!(
        u64::from_le_bytes(file[0x16D8..0x16E0].try_into().unwrap()),
        5000 + nsect as u64 - 2
    );
    assert_eq!(
        u64::from_le_bytes(file[0x16E0..0x16E8].try_into().unwrap()),
        5000 + nsect as u64 - 1
    );

    // checksum matches an independent recomputation
    assert_eq!(
        u32::from_le_bytes(
            file[0x18 + PA_CHECKSUM..0x18 + PA_CHECKSUM + 4]
                .try_into()
                .unwrap()
        ),
        recompute_checksum(&file, raw_len)
    );

    // bss pointer offsets for the VBR assembler
    assert_eq!(patch.sect1ptr0, 0x11A);
    assert_eq!(patch.sect1ptr1, 0x120);
}

#[test]
fn patch_v4_and_fragmented() {
    let image = ldlinux_v4();
    let raw_len = image.len();
    let mut file = build_ldlinux_file(image);
    let nsect = file.len() / 512;
    assert_eq!(nsect, 74);
    // fragmented map: gaps every 20 sectors
    let mut lbas = Vec::new();
    let mut l = 100u64;
    for i in 0..nsect {
        if i > 0 && i % 20 == 0 {
            l += 1000;
        }
        lbas.push(l);
        l += 1;
    }
    patch_ldlinux(&mut file, raw_len, &lbas).unwrap();
    // 71 data sectors (1..71) split at every gap: 19+20+20, then the
    // last run is cut by the 64 KiB dest rule at 0xF800 (4 sectors) and
    // continues aligned at 0x10000 (8 sectors)
    let (_, secptr, _) = epa_fields(&file);
    let rd_ext = |k: usize| {
        let e = &file[secptr + k * 10..secptr + k * 10 + 10];
        (
            u64::from_le_bytes(e[0..8].try_into().unwrap()),
            u16::from_le_bytes(e[8..10].try_into().unwrap()),
        )
    };
    assert_eq!(rd_ext(0), (101, 19));
    assert_eq!(rd_ext(1), (1120, 20));
    assert_eq!(rd_ext(2), (2140, 20));
    assert_eq!(rd_ext(3), (3160, 4));
    assert_eq!(rd_ext(4), (3164, 8));
    assert_eq!(rd_ext(5), (0, 0)); // terminator
    assert_eq!(
        u32::from_le_bytes(
            file[0x18 + PA_DWORDS..0x18 + PA_DWORDS + 4]
                .try_into()
                .unwrap()
        ),
        9122
    );
    assert_eq!(
        u32::from_le_bytes(
            file[0x18 + PA_CHECKSUM..0x18 + PA_CHECKSUM + 4]
                .try_into()
                .unwrap()
        ),
        recompute_checksum(&file, raw_len)
    );
}

#[test]
fn assemble_vbr_layout() {
    let bss = crate::engine::LDLINUX_V6_BSS;
    let mut vbr = vec![0u8; 512];
    vbr[11..90].fill(0x5A); // synthetic BPB area
    let out = assemble_syslinux_vbr(bss, &vbr, 12345, 2048, 0x11A, 0x120).unwrap();
    assert_eq!(&out[0..3], &bss[0..3]); // jump
    assert_eq!(&out[3..11], b"SYSLINUX");
    // BPB kept from the volume, except the hidden-sectors field
    assert_eq!(&out[11..0x1C], &vbr[11..0x1C]);
    assert_eq!(&out[0x20..90], &vbr[0x20..90]);
    // loader code from the bss, except the two patched sector pointers
    assert_eq!(&out[90..0x11A], &bss[90..0x11A]);
    assert_eq!(&out[0x11E..0x120], &bss[0x11E..0x120]);
    assert_eq!(&out[0x124..510], &bss[0x124..510]);
    assert_eq!(
        u32::from_le_bytes(out[0x1C..0x20].try_into().unwrap()),
        2048
    );
    assert_eq!(
        u32::from_le_bytes(out[0x11A..0x11E].try_into().unwrap()),
        12345
    );
    assert_eq!(u32::from_le_bytes(out[0x120..0x124].try_into().unwrap()), 0);
    assert_eq!(&out[510..512], &[0x55, 0xAA]);
    // the placeholders from the pristine bss are gone
    assert_ne!(
        u32::from_le_bytes(out[0x11A..0x11E].try_into().unwrap()),
        0xDEAD_BEEF
    );
}

/// The v4/v6 .bss templates only differ in the instance constant — one
/// patcher serves both, so the first-sector pointer offsets must match.
#[test]
fn bss_templates_share_patch_offsets() {
    for bss in [crate::engine::LDLINUX_V6_BSS, crate::engine::LDLINUX_V4_BSS] {
        assert_eq!(
            u32::from_le_bytes(bss[0x11A..0x11E].try_into().unwrap()),
            0xDEAD_BEEF
        );
        assert_eq!(
            u32::from_le_bytes(bss[0x120..0x124].try_into().unwrap()),
            0xFEED_FACE
        );
    }
}
