use super::*;

/// Cell walk: (offset → payload) for allocated cells.
pub(crate) struct HiveReader<'a> {
    pub(crate) bins: &'a [u8],
}

impl<'a> HiveReader<'a> {
    pub(crate) fn cell_payload(&self, off: u32) -> &'a [u8] {
        let start = off as usize;
        let size = i32::from_le_bytes(self.bins[start..start + 4].try_into().unwrap());
        assert!(size < 0, "cell at {off:#x} should be allocated");
        let size = (-size) as usize;
        &self.bins[start + 4..start + size]
    }
}

struct ParsedValue {
    name: String,
    reg_type: u32,
    data: Vec<u8>,
}

struct ParsedKey {
    name: String,
    subkeys: Vec<ParsedKey>,
    values: Vec<ParsedValue>,
}

fn parse_string16(data: &[u8]) -> String {
    let mut s = String::new();
    for c in data.as_chunks::<2>().0 {
        let u = u16::from_le_bytes(*c);
        if u == 0 {
            break;
        }
        s.push(char::from_u32(u as u32).unwrap_or('\u{FFFD}'));
    }
    s
}

fn parse_vk(cells: &HiveReader, payload: &[u8]) -> ParsedValue {
    assert_eq!(&payload[0..2], b"vk");
    let name_len = u16::from_le_bytes(payload[2..4].try_into().unwrap()) as usize;
    let size_field = u32::from_le_bytes(payload[4..8].try_into().unwrap());
    let off_field = u32::from_le_bytes(payload[8..12].try_into().unwrap());
    let reg_type = u32::from_le_bytes(payload[12..16].try_into().unwrap());
    let name = String::from_utf8_lossy(&payload[20..20 + name_len]).to_string();
    let data = if size_field & 0x8000_0000 != 0 {
        let n = (size_field & 0x7FFF_FFFF) as usize;
        off_field.to_le_bytes()[..n].to_vec()
    } else if size_field == 0 {
        Vec::new()
    } else {
        cells.cell_payload(off_field)[..size_field as usize].to_vec()
    };
    ParsedValue {
        name,
        reg_type,
        data,
    }
}

fn parse_nk(cells: &HiveReader, off: u32) -> ParsedKey {
    let payload = cells.cell_payload(off);
    assert_eq!(&payload[0..2], b"nk");
    let flags = u16::from_le_bytes(payload[2..4].try_into().unwrap());
    let name_len = u16::from_le_bytes(payload[72..74].try_into().unwrap()) as usize;
    let name = if flags & 0x0020 != 0 {
        String::from_utf8_lossy(&payload[76..76 + name_len]).to_string()
    } else {
        parse_string16(&payload[76..76 + name_len])
    };
    // values
    let n_values = u32::from_le_bytes(payload[36..40].try_into().unwrap()) as usize;
    let mut values = Vec::new();
    if n_values > 0 {
        let list = u32::from_le_bytes(payload[40..44].try_into().unwrap());
        let lp = cells.cell_payload(list);
        for i in 0..n_values {
            let vk_off = u32::from_le_bytes(lp[i * 4..i * 4 + 4].try_into().unwrap());
            values.push(parse_vk(cells, cells.cell_payload(vk_off)));
        }
    }
    // subkeys (lf, the leaf type real BCD hives use)
    let n_subs = u32::from_le_bytes(payload[20..24].try_into().unwrap()) as usize;
    let mut subkeys = Vec::new();
    if n_subs > 0 {
        let list = u32::from_le_bytes(payload[28..32].try_into().unwrap());
        let lp = cells.cell_payload(list);
        assert_eq!(&lp[0..2], b"lf");
        let cnt = u16::from_le_bytes(lp[2..4].try_into().unwrap()) as usize;
        for i in 0..cnt {
            let sub_off = u32::from_le_bytes(lp[4 + i * 8..4 + i * 8 + 4].try_into().unwrap());
            subkeys.push(parse_nk(cells, sub_off));
        }
    }
    ParsedKey {
        name,
        subkeys,
        values,
    }
}

fn parse_hive(bytes: &[u8]) -> ParsedKey {
    assert_eq!(&bytes[0..4], b"regf");
    // base-block checksum
    let stored = u32::from_le_bytes(bytes[508..512].try_into().unwrap());
    assert_eq!(stored, hive_checksum(&bytes[..508]), "base block checksum");
    let root_off = u32::from_le_bytes(bytes[36..40].try_into().unwrap());
    let bins_size = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    let bins = &bytes[4096..4096 + bins_size];
    assert_eq!(&bins[0..4], b"hbin");
    assert_eq!(bins_size % 4096, 0, "bin size is a multiple of 4096");
    let cells = HiveReader {
        bins: &bins[..bins_size],
    };
    parse_nk(&cells, root_off)
}

fn key<'a>(k: &'a ParsedKey, name: &str) -> &'a ParsedKey {
    k.subkeys
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("missing subkey {name} under {}", k.name))
}

fn value<'a>(k: &'a ParsedKey, name: &str) -> &'a ParsedValue {
    k.values
        .iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("missing value {name} under {}", k.name))
}

/// read a BCD element's data: Elements\<id> subkey, "Element" value
fn elem<'a>(k: &'a ParsedKey, id: &str) -> &'a ParsedValue {
    value(key(k, id), "Element")
}

fn sample_spec() -> BcdSpec {
    BcdSpec {
        boot_device: BcdDevice::Mbr {
            disk_signature: 0x2344A9FF,
            partition_offset: 0x40100000,
        },
        os_device: BcdDevice::Mbr {
            disk_signature: 0x2344A9FF,
            partition_offset: 0x40100000,
        },
        entry_guid: "{3afd365b-4349-11e3-b0da-a722f0df0a34}".into(),
        entry_description: "Windows To Go".into(),
        loader_path: "\\Windows\\system32\\winload.exe".into(),
        locale: "en-US".into(),
        kernel_debug: false,
    }
}

#[test]
fn device_element_matches_real_store_bytes() {
    // byte-identical to the qualified-partition element of a real
    // Windows 7 store (partition=C:, sig 0x2344A9FF, offset 0x40100000)
    let dev = BcdDevice::Mbr {
        disk_signature: 0x2344A9FF,
        partition_offset: 0x40100000,
    };
    let e = device_element(&dev);
    assert_eq!(e.len(), 88);
    assert_eq!(u32::from_le_bytes(e[0x10..0x14].try_into().unwrap()), 6);
    assert_eq!(u32::from_le_bytes(e[0x18..0x1C].try_into().unwrap()), 0x48);
    assert_eq!(
        u64::from_le_bytes(e[0x20..0x28].try_into().unwrap()),
        0x40100000
    );
    assert_eq!(u32::from_le_bytes(e[0x34..0x38].try_into().unwrap()), 1);
    assert_eq!(
        u32::from_le_bytes(e[0x38..0x3C].try_into().unwrap()),
        0x2344A9FF
    );
    assert!(e[0x3C..].iter().all(|&x| x == 0));
}

#[test]
fn device_element_gpt_layout() {
    // mirrors the real GPT store: partition GUID @0x20, disk GUID @0x38
    let disk = Guid([
        0xd2, 0x54, 0xac, 0xd9, 0x87, 0xea, 0x2c, 0x43, 0x86, 0xb5, 0x66, 0xc4, 0xe8, 0x10, 0x5f,
        0x9d,
    ]);
    let part = Guid([
        0x08, 0x63, 0xe5, 0xbb, 0xe7, 0x18, 0x34, 0x41, 0x9b, 0x6c, 0x4b, 0x31, 0x4d, 0x12, 0xea,
        0xb4,
    ]);
    let e = device_element(&BcdDevice::Gpt {
        disk_guid: disk,
        partition_guid: part,
    });
    assert_eq!(e.len(), 88);
    assert_eq!(&e[0x20..0x30], &part.0);
    assert_eq!(u64::from_le_bytes(e[0x30..0x38].try_into().unwrap()), 0);
    assert_eq!(&e[0x38..0x48], &disk.0);
    assert!(e[0x48..].iter().all(|&x| x == 0));
}

#[test]
fn hive_has_expected_tree_and_values() {
    let bytes = build_bcd(&sample_spec()).unwrap();
    let root = parse_hive(&bytes);
    assert_eq!(root.name, "System", "real BCD hives name their root System");

    let desc = key(&root, "Description");
    assert_eq!(value(desc, "KeyName").reg_type, 1); // REG_SZ

    let objects = key(&root, "Objects");
    let bootmgr = key(objects, "{9dea862c-5cdd-4e70-acc1-f32b344d4795}");
    let bm_type = value(key(bootmgr, "Description"), "Type");
    assert_eq!(bm_type.reg_type, 4);
    assert_eq!(bm_type.data, OBJ_BOOTMGR.to_le_bytes());
    let bm_elems = key(bootmgr, "Elements");
    let dev = elem(bm_elems, "11000001");
    assert_eq!(dev.reg_type, 3); // REG_BINARY
    assert_eq!(
        dev.data,
        device_element(&BcdDevice::Mbr {
            disk_signature: 0x2344A9FF,
            partition_offset: 0x40100000
        })
    );
    assert_eq!(
        elem(bm_elems, "12000004").data,
        to_utf16("Windows Boot Manager")
    );
    assert_eq!(elem(bm_elems, "25000004").data, 30u64.to_le_bytes());
    let default = elem(bm_elems, "23000003");
    assert_eq!(default.reg_type, 1); // REG_SZ
    assert_eq!(
        default.data,
        to_utf16("{3afd365b-4349-11e3-b0da-a722f0df0a34}")
    );
    let order = elem(bm_elems, "24000001");
    assert_eq!(order.reg_type, 7); // REG_MULTI_SZ
    let mut expect = to_utf16("{3afd365b-4349-11e3-b0da-a722f0df0a34}");
    expect.extend_from_slice(&[0, 0]);
    assert_eq!(order.data, expect);

    let entry = key(objects, "{3afd365b-4349-11e3-b0da-a722f0df0a34}");
    let e_type = value(key(entry, "Description"), "Type");
    assert_eq!(e_type.data, OBJ_OSLOADER.to_le_bytes());
    let e_elems = key(entry, "Elements");
    assert_eq!(
        elem(e_elems, "12000002").data,
        to_utf16("\\Windows\\system32\\winload.exe")
    );
    assert_eq!(elem(e_elems, "22000002").data, to_utf16("\\Windows"));
    assert_eq!(elem(e_elems, "12000004").data, to_utf16("Windows To Go"));
    // recoveryenabled = no → one 0 byte (like the real store's booleans)
    let rec = elem(e_elems, "16000009");
    assert_eq!(rec.reg_type, 3);
    assert_eq!(rec.data, vec![0]);
    assert_eq!(elem(e_elems, "25000020").data, [0u8; 8]);
    assert_eq!(elem(e_elems, "21000001").data, dev.data);
}

#[test]
fn hive_cells_are_aligned_and_checksummed() {
    let bytes = build_bcd(&sample_spec()).unwrap();
    assert_eq!(bytes.len() % 4096, 0);
    // every allocated cell start is 8-aligned with a sane negative size
    let bins_size = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    let bins = &bytes[4096..4096 + bins_size];
    assert_eq!(bins_size % 4096, 0, "bins are 4096-byte multiples");
    let mut bin = 0usize;
    while bin + 4096 <= bins_size {
        assert_eq!(&bins[bin..bin + 4], b"hbin", "bin magic at {bin:#x}");
        assert_eq!(
            u32::from_le_bytes(bins[bin + 4..bin + 8].try_into().unwrap()),
            bin as u32,
            "bin offset field"
        );
        assert_eq!(
            u32::from_le_bytes(bins[bin + 8..bin + 12].try_into().unwrap()),
            4096,
            "bin size field"
        );
        let mut off = bin + 32;
        while off + 8 <= bin + 4096 {
            let size = i32::from_le_bytes(bins[off..off + 4].try_into().unwrap());
            if size == 0 {
                break;
            }
            let abs = size.unsigned_abs() as usize;
            assert!(abs >= 8 && off + abs <= bin + 4096, "cell at {off:#x}");
            assert_eq!(abs % 8, 0, "cell size 8-aligned at {off:#x}");
            off += abs;
        }
        bin += 4096;
    }
}

#[test]
fn patch_bcd_retargets_osloader_like_qemu_test() {
    // synthetic stand-in for the ISO's own store: built with build_bcd
    // (same structural conventions: "System" root, Description/Type,
    // Elements with id-named keys), with qualified-partition device
    // elements like a store patch_bcd_for_wtg can retarget, then
    // retargeted like the WTG flow
    let dev = BcdDevice::Gpt {
        disk_guid: Guid([1u8; 16]),
        partition_guid: Guid([2u8; 16]),
    };
    let spec = BcdSpec {
        boot_device: dev.clone(),
        os_device: dev.clone(),
        entry_guid: "{3afd365b-4349-11e3-b0da-a722f0df0a34}".into(),
        entry_description: "Windows Setup".into(),
        loader_path: "\\Windows\\system32\\boot\\winload.efi".into(),
        locale: "en-US".into(),
        kernel_debug: false,
    };
    let mut hive = build_bcd(&spec).unwrap();

    patch_bcd_for_wtg(
        &mut hive,
        &BcdDevice::Gpt {
            disk_guid: Guid([7u8; 16]),
            partition_guid: Guid([9u8; 16]),
        },
        "\\Windows\\system32\\winload.efi",
        "Windows To Go",
    )
    .expect("patch must succeed on our own store");

    // the osloader's device elements must now be our qualified partition
    let root = parse_hive(&hive);
    let objects = key(&root, "Objects");
    let entry = key(objects, "{3afd365b-4349-11e3-b0da-a722f0df0a34}");
    let elems = key(entry, "Elements");
    let want = device_element(&BcdDevice::Gpt {
        disk_guid: Guid([7u8; 16]),
        partition_guid: Guid([9u8; 16]),
    });
    assert_eq!(elem(elems, "11000001").data, want, "device retargeted");
    assert_eq!(elem(elems, "21000001").data, want, "osdevice retargeted");
    // loader path retargeted to winload.efi
    assert_eq!(
        elem(elems, "12000002").data,
        to_utf16("\\Windows\\system32\\winload.efi")
    );
    // description retargeted (cell allows it: "Windows To Go" fits where
    // "Windows Setup" was)
    assert_eq!(elem(elems, "12000004").data, to_utf16("Windows To Go"));
}

#[test]
fn patch_bcd_rejects_non_hive() {
    let mut garbage = vec![0u8; 4096];
    assert!(patch_bcd_for_wtg(
        &mut garbage,
        &BcdDevice::Boot,
        "\\Windows\\system32\\winload.efi",
        "x",
    )
    .is_err());
}

#[test]
fn patch_bcd_bails_when_device_element_too_small() {
    // an osloader whose device element is a small "boot device" blob
    // (like the plain Windows-ISO stores) can't hold the qualified
    // partition blob the WTG drive needs — the patch must fail so the
    // engine falls back to a freshly built store
    let spec = BcdSpec {
        boot_device: BcdDevice::Boot,
        os_device: BcdDevice::Boot,
        entry_guid: "{3afd365b-4349-11e3-b0da-a722f0df0a34}".into(),
        entry_description: "Windows Setup".into(),
        loader_path: "\\Windows\\system32\\boot\\winload.efi".into(),
        locale: "en-US".into(),
        kernel_debug: false,
    };
    let mut hive = build_bcd(&spec).unwrap();
    let res = patch_bcd_for_wtg(
        &mut hive,
        &BcdDevice::Gpt {
            disk_guid: Guid([7u8; 16]),
            partition_guid: Guid([9u8; 16]),
        },
        "\\Windows\\system32\\winload.efi",
        "Windows To Go",
    );
    let err = res.expect_err("too-small device element must fail the patch");
    assert!(
        err.to_string().contains("qualified-partition blob"),
        "unexpected error: {err:#}"
    );
}

#[test]
fn build_bcd_accepts_guid_without_braces() {
    let mut spec = sample_spec();
    spec.entry_guid = "3afd365b-4349-11e3-b0da-a722f0df0a34".into();
    let bytes = build_bcd(&spec).unwrap();
    let root = parse_hive(&bytes);
    let objects = key(&root, "Objects");
    // both the bootmgr default and the object key use the braced form
    let bootmgr = key(objects, "{9dea862c-5cdd-4e70-acc1-f32b344d4795}");
    assert_eq!(
        elem(key(bootmgr, "Elements"), "23000003").data,
        to_utf16("{3afd365b-4349-11e3-b0da-a722f0df0a34}")
    );
    assert!(key(objects, "{3afd365b-4349-11e3-b0da-a722f0df0a34}")
        .name
        .starts_with('{'));
}
