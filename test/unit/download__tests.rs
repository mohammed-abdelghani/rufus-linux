use super::*;

/// Streamed digest helper for the known-vector test (the production
/// download path now hashes while streaming instead of a second pass).
fn stream_sha256(path: &Path) -> Result<String> {
    use sha2::Digest as _;
    let mut f = std::fs::File::open(path)?;
    let mut d = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        d.update(&buf[..n]);
    }
    Ok(hex(&d.finalize()))
}

#[test]
fn parse_sums_handles_all_published_formats() {
    let h1 = "1a".repeat(32);
    let h2 = "2b".repeat(32);
    let h3 = "3c".repeat(32);
    let standard = format!(
        "{h1}  ubuntu-24.04.3-desktop-amd64.iso\n{h2} *ubuntu-24.04.3-live-server-amd64.iso\n"
    );
    let v = parse_sums(&standard);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].1, h1);
    assert_eq!(v[0].0, "ubuntu-24.04.3-desktop-amd64.iso");

    let fedora = format!("SHA256 (Fedora-Workstation-44-1.1-x86_64-live.iso) = {h3}\n");
    let v = parse_sums(&fedora);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].0, "Fedora-Workstation-44-1.1-x86_64-live.iso");
    assert_eq!(v[0].1, h3);
}

#[test]
fn pick_sums_filters_ubuntu_variants() {
    let h1 = "1a".repeat(32);
    let h2 = "2b".repeat(32);
    let h3 = "3c".repeat(32);
    let h4 = "4d".repeat(32);
    let h5 = "5e".repeat(32);
    let text = format!(
        "{h1}  ubuntu-24.04.3-desktop-amd64.iso\n\
             {h2}  ubuntu-24.04.3-live-server-amd64.iso\n\
             {h3}  wubi.exe\n"
    );
    let (name, hash) = pick_sums(&text, &["desktop-amd64.iso"], &["server", "wubi"]).unwrap();
    assert_eq!(name, "ubuntu-24.04.3-desktop-amd64.iso");
    assert_eq!(hash, h1);
    assert!(pick_sums(&text, &["nonexistent"], &[]).is_none());
    // firmware variants are skipped for Debian
    let deb = format!(
        "{h4}  firmware.debian-13.1.0-amd64-netinst.iso\n\
             {h5}  debian-13.1.0-amd64-netinst.iso\n"
    );
    let (name, _) = pick_sums(&deb, &["amd64-netinst.iso"], &["firmware"]).unwrap();
    assert_eq!(name, "debian-13.1.0-amd64-netinst.iso");
}

#[test]
fn pick_dir_name_picks_highest_point_release() {
    let html = "<a href=\"Fedora-Workstation-44-1.1-x86_64-live.iso\">..</a>\n\
                    <a href=\"Fedora-Workstation-44-1.2-x86_64-live.iso\">..</a>\n\
                    <a href=\"Fedora-Workstation-44-1.2-x86_64-CHECKSUM\">..</a>\n\
                    <a href=\"Fedora-Workstation-44-1.2-aarch64-live.iso\">..</a>\n";
    let name = pick_dir_name(html, &["Workstation", "x86_64"], &["CHECKSUM", "aarch64"]).unwrap();
    assert_eq!(name, "Fedora-Workstation-44-1.2-x86_64-live.iso");

    let pop = "\"pop-os_24.04_amd64_nvidia_5.iso\" \"pop-os_24.04_amd64_intel_6.iso\"";
    let name = pick_dir_name(pop, &["24.04", "intel"], &["nvidia"]).unwrap();
    assert_eq!(name, "pop-os_24.04_amd64_intel_6.iso");
}

#[test]
fn extracts_ovdf_w_and_rticks() {
    let body = r#"var x={url:"https://ov-df.microsoft.com/?w=ABCDEF0123456789&mdt=123"};rticks=\"+9876543210\";"#;
    assert_eq!(extract_w(body).unwrap(), "ABCDEF0123456789");
    assert_eq!(extract_rticks(body).unwrap(), "9876543210");
    // unescaped form too
    assert_eq!(extract_rticks("rticks=\"+42\"").unwrap(), "42");
    assert!(extract_w("no data here").is_none());
}

#[test]
fn url_file_names_strip_query_and_enforce_iso() {
    assert_eq!(
        url_file_name("https://x/y/Win11_25H2_English_x64.iso?t=abc&sig=def"),
        "Win11_25H2_English_x64.iso"
    );
    assert_eq!(
        url_file_name("https://x/y/openSUSE-Tumbleweed-DVD-x86_64-Current.iso?xyz"),
        "openSUSE-Tumbleweed-DVD-x86_64-Current.iso"
    );
    assert_eq!(url_file_name("https://x/y/plainfile"), "plainfile.iso");
}

#[test]
fn unique_dest_never_overwrites() {
    let base = std::env::temp_dir().join(format!("rufus-dl-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a.iso"), b"x").unwrap();
    let d = unique_dest(&base, "a.iso");
    assert!(d.ends_with("a (1).iso"));
    std::fs::write(&d, b"x").unwrap();
    let d2 = unique_dest(&base, "a.iso");
    assert!(d2.ends_with("a (2).iso"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn arch_mapping_and_dedupe() {
    assert_eq!(arch_from_type(0), "x86");
    assert_eq!(arch_from_type(1), "x64");
    assert_eq!(arch_from_type(2), "ARM64");
    let links = vec![
        WinLink {
            arch: "x64".into(),
            url: "u1".into(),
        },
        WinLink {
            arch: "ARM64".into(),
            url: "u2".into(),
        },
        WinLink {
            arch: "x64".into(),
            url: "u3".into(),
        },
    ];
    let dd = dedupe_archs(links);
    assert_eq!(dd.len(), 2);
    assert_eq!(default_arch_index(&dd), 0); // x64 preferred
    assert_eq!(default_arch_index(&[]), 0);
}

#[test]
fn default_lang_matches_system_locale_prefix() {
    let langs = vec![
        WinLang {
            name: "en-us".into(),
            display: "English".into(),
            skus: vec![],
        },
        WinLang {
            name: "ar-sa".into(),
            display: "Arabic".into(),
            skus: vec![],
        },
        WinLang {
            name: "fr-fr".into(),
            display: "French".into(),
            skus: vec![],
        },
    ];
    assert_eq!(default_lang_index(&langs, "ar_EG.UTF-8"), 1);
    assert_eq!(default_lang_index(&langs, "en_US.UTF-8"), 0);
    assert_eq!(default_lang_index(&langs, "de_DE.UTF-8"), 0);
    assert_eq!(default_lang_index(&[], "ar"), 0);
}

#[test]
fn uuid_v4_is_well_formed() {
    let u = new_uuid_v4();
    assert_eq!(u.len(), 36);
    assert_eq!(u.matches('-').count(), 4);
    assert!(u.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    // version nibble
    let v = u.chars().nth(14).unwrap();
    assert_eq!(v, '4');
}

#[test]
fn catalog_is_sane() {
    // every release has editions with ids; every distro has variants
    assert!(!WIN_RELEASES.is_empty());
    for r in WIN_RELEASES {
        assert!(!r.editions.is_empty());
        for e in r.editions {
            assert!(!e.ids.is_empty());
        }
    }
    assert!(!DISTROS.is_empty());
    let mut names = Vec::new();
    for d in DISTROS {
        assert!(!d.variants.is_empty());
        names.push(d.name);
    }
    names.dedup();
    assert_eq!(names.len(), DISTROS.len(), "distro names must be unique");
    // spot-check the resolver data of a few entries
    for d in DISTROS {
        for v in d.variants {
            match v.target {
                IsoTarget::Fixed { url, .. } => assert!(url.starts_with("https://")),
                IsoTarget::PickSums { sums_url, .. } => {
                    assert!(sums_url.starts_with("https://"))
                }
                IsoTarget::PickDir { dir_url, .. } => assert!(dir_url.starts_with("https://")),
            }
        }
    }
}

#[test]
fn dir_base_and_percent_decode() {
    assert_eq!(dir_base("https://x/y/SHA256SUMS"), "https://x/y/");
    assert_eq!(dir_base("no-slash"), "");
    assert_eq!(percent_decode("a%20b%2Bc.iso"), "a b+c.iso");
    assert_eq!(percent_decode("plain.iso"), "plain.iso");
}

/// stream_sha256 must produce the published FIPS 180-4 test vectors,
/// verified independently of this crate's implementation.
#[test]
fn stream_sha256_known_vectors() {
    let tmp = std::env::temp_dir().join(format!("rufus-linux-test-sha-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let empty = tmp.join("empty.bin");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(
        stream_sha256(&empty).unwrap(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let abc = tmp.join("abc.bin");
    std::fs::write(&abc, b"abc").unwrap();
    assert_eq!(
        stream_sha256(&abc).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
