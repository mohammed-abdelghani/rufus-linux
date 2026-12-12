use super::*;

#[test]
fn english_falls_back_to_the_key() {
    assert_eq!(tr(0, "Device"), "Device");
    assert_eq!(tr(0, "No such string"), "No such string");
    assert_eq!(tr(LANGS.len() + 7, "Device"), "Device"); // out of range
}

#[test]
fn language_count_matches_rufus_locales() {
    // Rufus res/loc/po ships 37 .po files + the built-in English;
    // Hebrew (he-IL) is intentionally not shipped in this build
    assert_eq!(LANGS.len(), 37);
    assert_eq!(
        LANGS[0],
        Lang {
            code: "en",
            name: "English",
            rtl: false
        }
    );
    assert_eq!(LANGS[1].code, "ar-SA");
    assert_eq!(LANGS[36].code, "zh-TW");
}

#[test]
fn rufus_sourced_translations_resolve() {
    let ar = lang_index("ar-SA").unwrap();
    assert_eq!(tr(ar, "Device"), "الجهاز");
    let fr = lang_index("fr-FR").unwrap();
    assert_eq!(tr(fr, "Device"), "Périphérique");
    assert_eq!(tr(fr, "No such string"), "No such string"); // untranslated -> English
}

#[test]
fn untranslated_strings_fall_back_to_english() {
    // "Windows To Go" is empty in several Rufus po files (fr, de, …)
    let fr = lang_index("fr-FR").unwrap();
    assert_eq!(tr(fr, "Windows To Go"), "Windows To Go");
    // "MBR" is untranslated everywhere
    for i in 0..LANGS.len() {
        assert_eq!(tr(i, "FreeDOS"), "FreeDOS");
    }
}

#[test]
fn placeholder_substitution() {
    let ar = lang_index("ar-SA").unwrap();
    let s = trf(ar, "WARNING: ALL DATA ON DEVICE '{0}' WILL BE DESTROYED.\nTo continue with this operation, click OK. To quit click CANCEL.", &["/dev/sdb"]);
    assert!(s.contains("'/dev/sdb'"), "got {s}");
    assert!(s.contains('\n'));
    assert_eq!(trf(0, "{0} device found", &["1"]), "1 device found");
    // args beyond the placeholders present in the string are ignored
    assert_eq!(trf(0, "{0} of {1}", &["a"]), "a of {1}");
}

#[test]
fn percent_placeholders_substitute_in_the_fallback_key() {
    // English (source locale) returns the msgid key itself, which keeps
    // Rufus's original "%s" spelling — the args must still land there
    assert_eq!(trf(0, "%s (Default)", &["FAT32"]), "FAT32 (Default)");
    assert_eq!(
        trf(0, "Show %s", &["advanced drive properties"]),
        "Show advanced drive properties"
    );
    assert_eq!(
        trf(0, "%s enabled", &["Use Rufus MBR"]),
        "Use Rufus MBR enabled"
    );
    // translated values carry {0} — both spellings resolve end to end
    let ar = lang_index("ar-SA").unwrap();
    let s = trf(ar, "%s (Default)", &["FAT32"]);
    assert!(s.contains("FAT32") && !s.contains('%'), "got {s}");
    let s = trf(ar, "%s enabled", &["X"]);
    assert!(s.contains("X") && !s.contains('%'), "got {s}");
    // "%d" behaves the same way
    assert_eq!(trf(0, "%d device found", &["2"]), "2 device found");
    // a literal % with no placeholder args stays untouched
    assert_eq!(trf(0, "100% done", &[]), "100% done");
}

#[test]
fn lang_index_accepts_spelling_variants() {
    assert_eq!(lang_index("pt-BR"), lang_index("pt_br"));
    assert_eq!(lang_index("zh-TW"), lang_index("zh_tw"));
    assert_eq!(lang_index("zh-CN"), lang_index("zh_cn"));
    assert_eq!(lang_index("fr-FR"), lang_index("fr"));
    assert_eq!(lang_index("ar"), lang_index("ar-SA"));
    assert!(lang_index("xx").is_none());
    assert!(lang_index("").is_none());
}

#[test]
fn system_detection_stays_in_range() {
    assert!(detect_system() < LANGS.len());
}

#[test]
fn all_tables_are_wellformed() {
    for (i, lang) in LANGS.iter().enumerate().skip(1) {
        let t = table(i);
        assert!(!t.is_empty(), "{} has an empty table", lang.code);
        for (k, v) in t {
            assert!(!k.is_empty() && !v.is_empty(), "{}: empty entry", lang.code);
        }
        // keys are unique (binary-searchable later if needed)
        let mut ks: Vec<&str> = t.iter().map(|(k, _)| *k).collect();
        ks.sort_unstable();
        ks.dedup();
        assert_eq!(ks.len(), t.len(), "{}: duplicate keys", lang.code);
    }
}

#[test]
fn rtl_flag_matches_script() {
    let rtl = |code: &str| LANGS[lang_index(code).unwrap()].rtl;
    assert!(rtl("ar-SA"));
    assert!(rtl("fa-IR"));
    assert!(!rtl("ru-RU"));
    assert!(!LANGS[0].rtl);
}
