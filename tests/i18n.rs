use lightdisks::i18n::{self, Lang, Text, fill};

fn placeholders(s: &str) -> usize {
    s.matches("{}").count()
}

#[test]
fn every_translation_fills_the_same_placeholders_as_english() {
    let english = Lang::En.text().strings();
    assert_eq!(english.len(), Text::FIELDS.len());
    let mut wrong = Vec::new();
    for lang in Lang::ALL {
        for ((field, en), s) in Text::FIELDS.iter().zip(&english).zip(lang.text().strings()) {
            // A brace not in a `{}` pair, such as `{0}` or `{:.0}`, would print literally.
            let braces = s.matches(['{', '}']).count();
            if placeholders(s) != placeholders(en) || braces != 2 * placeholders(s) {
                wrong.push(format!("{lang:?}.{field}: {s:?}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "placeholders differ from English:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn no_translation_is_empty() {
    let mut empty = Vec::new();
    for lang in Lang::ALL {
        for (field, s) in Text::FIELDS.iter().zip(lang.text().strings()) {
            if s.trim().is_empty() {
                empty.push(format!("{lang:?}.{field}"));
            }
        }
    }
    assert!(empty.is_empty(), "empty strings: {empty:?}");
}

#[test]
fn locale_tags_map_by_language() {
    assert_eq!(Lang::from_tag("zh-Hans-US"), Lang::Zh);
    assert_eq!(Lang::from_tag("zh-Hant-TW"), Lang::Zh);
    assert_eq!(Lang::from_tag("pt-BR"), Lang::En);
    assert_eq!(Lang::from_tag("ja"), Lang::Ja);
    assert_eq!(Lang::from_tag("ko-KR"), Lang::Ko);
    assert_eq!(Lang::from_tag("de_CH"), Lang::De);
    assert_eq!(Lang::from_tag("FR-ca"), Lang::Fr);
    assert_eq!(Lang::from_tag(""), Lang::En);
}

#[test]
fn saved_codes_read_back_as_the_same_language() {
    for lang in Lang::ALL {
        assert_eq!(Lang::from_code(lang.code()), Some(lang));
    }
    assert_eq!(Lang::from_code("pt"), None);
}

#[test]
fn fill_puts_values_in_order() {
    assert_eq!(
        fill("{} free of {}", &[&"2 GB", &"8 GB"]),
        "2 GB free of 8 GB"
    );
    assert_eq!(fill("vor {} Tagen", &[&3]), "vor 3 Tagen");
    assert_eq!(fill("no values", &[]), "no values");
}

#[test]
fn the_language_set_is_the_one_shown() {
    for lang in Lang::ALL {
        i18n::set(lang);
        assert_eq!(i18n::current(), lang);
        assert!(std::ptr::eq(i18n::t(), lang.text()));
    }
}

#[test]
fn a_saved_choice_wins_and_a_bad_file_falls_back_to_the_system() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: no other test in this binary reads the environment.
    unsafe { std::env::set_var("HOME", home.path()) };
    let system = i18n::preferred();
    let other = Lang::ALL.into_iter().find(|&l| l != system).unwrap();

    i18n::save(other).unwrap();
    assert_eq!(i18n::preferred(), other);

    let file = home
        .path()
        .join("Library/Application Support/lightdisks/language");
    std::fs::write(&file, "klingon").unwrap();
    assert_eq!(i18n::preferred(), system);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(i18n::preferred(), system);
}
