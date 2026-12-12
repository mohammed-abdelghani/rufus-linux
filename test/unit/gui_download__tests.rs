use super::*;

#[test]
fn release_list_merges_windows_and_linux() {
    let v = items_for_dialog(&DlDialog::new(), DD::DlRelease);
    assert_eq!(v.len(), net::WIN_RELEASES.len() + net::DISTROS.len());
    assert!(v.first().unwrap().contains("Windows 11"));
    assert!(v.iter().any(|s| s == "Ubuntu"));
    assert!(v.iter().any(|s| s == "Arch Linux"));
}

#[test]
fn edition_and_variant_items_follow_release() {
    let d = DlDialog::new();
    assert!(!items_for_dialog(&d, DD::DlEdition).is_empty());
    assert!(items_for_dialog(&d, DD::DlVariant).is_empty());
    // a Linux release: variants instead of editions
    let mut d = DlDialog::new();
    d.sel_rel = net::WIN_RELEASES.len(); // first distro
    assert!(items_for_dialog(&d, DD::DlEdition).is_empty());
    assert!(!items_for_dialog(&d, DD::DlVariant).is_empty());
}

#[test]
fn language_and_arch_items_need_ready_state() {
    let mut d = DlDialog::new();
    d.langs = Fetch::Loading;
    assert!(items_for_dialog(&d, DD::DlLanguage).is_empty());
    d.langs = Fetch::Ready(vec![net::WinLang {
        name: "en-us".into(),
        display: "English (United States)".into(),
        skus: vec![],
    }]);
    assert_eq!(
        items_for_dialog(&d, DD::DlLanguage),
        vec!["English (United States)".to_string()]
    );
    d.links = Fetch::Ready(vec![net::WinLink {
        arch: "x64".into(),
        url: "u".into(),
    }]);
    assert_eq!(items_for_dialog(&d, DD::DlArch), vec!["x64".to_string()]);
}

#[test]
fn dialog_defaults_match_rufus() {
    let d = DlDialog::new();
    assert!(!d.is_open()); // closed until the user clicks ⬇ DOWNLOAD
    assert_eq!(d.selection(DD::DlRelease), 0);
    assert_eq!(d.selection(DD::DlArch), 0);
    assert!(!d.ready_to_download()); // nothing fetched yet
}

#[test]
fn combo_text_states() {
    let mut d = DlDialog::new();
    assert_eq!(combo_text(&d, DD::DlLanguage), "…");
    d.langs = Fetch::Loading;
    assert_eq!(combo_text(&d, DD::DlLanguage), "Fetching languages…");
    d.langs = Fetch::Failed("boom".into());
    assert_eq!(combo_text(&d, DD::DlLanguage), "(unavailable)");
}

#[test]
fn url_hint_strips_and_truncates() {
    assert_eq!(
        url_hint("https://x/y/Win11_25H2_English_x64.iso?t=1"),
        "Win11_25H2_English_x64.iso"
    );
    let long = url_hint(&format!("https://x/y/{}.iso", "a".repeat(100)));
    assert!(long.chars().count() <= 64);
}
