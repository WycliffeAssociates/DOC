#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The four "Add OT Survey" buttons of the Passages page (`passages_add_ot_rg1` to `passages_add_ot_rg4`) name the first and the last book of a range. The names are never
//! drafted: the English message holds `{from}` and `{to}`, the 37 machine drafts hold only the words around them, and the page fills the placeholders with kitchen's names for
//! the page's language, English where there is none (docs/L10N.md, "Book names are never machine-drafted"). These tests read the catalog and kitchen's name table.

use std::collections::{BTreeMap, BTreeSet};

use canon::{BookKey, Canon, Form};
use doc_l10n::{web_drafts, Arg, Message, WEB_EN};

const IDS: [&str; 4] = ["passages_add_ot_rg1", "passages_add_ot_rg2", "passages_add_ot_rg3", "passages_add_ot_rg4"];

fn flat(json: &str) -> BTreeMap<String, String> {
    serde_json::from_str(json).expect("a flat JSON object of strings")
}

fn english() -> BTreeMap<String, String> {
    let (_, json) = WEB_EN.iter().find(|(area, _)| *area == "passages").expect("the passages area");
    flat(json)
}

/// Every name kitchen holds for a book of any canon, in every locale and every long and short form (the abbreviations are three letters of no use here), with the English names
/// and aliases of the book table.
fn kitchen_names() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let locales: Vec<&str> = canon::locales().collect();
    assert!(locales.len() >= 30, "kitchen holds the names of the drafted languages: {}", locales.len());
    for book in canon::books(Canon::All) {
        names.insert(book.english.to_string());
        names.extend(book.aliases.iter().map(|a| a.to_string()));
        for locale in &locales {
            for form in [Form::Long, Form::Short] {
                if let Some(named) = canon::name(book.code, &[locale], form) {
                    names.insert(named.text.to_string());
                }
            }
        }
    }
    names.retain(|n| !n.trim().is_empty());
    names
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

/// Whether `name` stands in `text`. A name written in plain Latin letters must stand as a word (so `Job` is not found in `Jobs`... and `Est` is not found in `West`); any
/// other name is found anywhere in the text (a script written without spaces, or a particle attached to the name), when it has two letters or more.
fn contains_name(text: &str, name: &str) -> bool {
    let (text, name) = (text.to_lowercase(), name.trim().to_lowercase());
    if name.is_empty() {
        return false;
    }
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '.');
    if !plain {
        return name.chars().count() >= 2 && text.contains(&name);
    }
    let mut from = 0;
    while let Some(at) = text[from..].find(&name) {
        let (start, end) = (from + at, from + at + name.len());
        let before = text[..start].chars().next_back().is_none_or(|c| !is_word(c));
        let after = text[end..].chars().next().is_none_or(|c| !is_word(c));
        if before && after {
            return true;
        }
        from = start + name.chars().next().map_or(1, char::len_utf8);
    }
    false
}

#[test]
fn the_english_of_the_four_buttons_has_the_two_placeholders_and_no_book_name() {
    let en = english();
    let names = kitchen_names();
    for id in IDS {
        let message = Message::new(en[id].clone());
        message.check().unwrap();
        let mut placeholders = message.placeholders().unwrap();
        placeholders.sort();
        assert_eq!(placeholders, ["from", "to"], "{id}");
        for name in &names {
            assert!(!contains_name(&en[id], name), "{id}: the English holds the book name {name:?}: {}", en[id]);
        }
    }
}

#[test]
fn the_english_message_formats_with_the_names_of_english_and_of_two_other_languages() {
    let en = english();
    let message = Message::new(en["passages_add_ot_rg1"].clone());
    // English: the English table's names
    assert_eq!(message.format("en", &[("from", Arg::Str("Genesis")), ("to", Arg::Str("Deuteronomy"))]).unwrap(), "Add OT Survey RG1 Passages only (Genesis to Deuteronomy)");
    // a language kitchen has names for (es-419): its names fill the placeholders of the English message, the draft message reads them in Spanish
    let es = |code: &str| canon::name(BookKey::new(code.as_bytes().try_into().unwrap()), &["es-419"], Form::Short).unwrap();
    let (from, to) = (es("GEN"), es("DEU"));
    assert_eq!((from.locale, to.locale), ("es-419", "es-419"), "kitchen has Spanish names for both");
    assert_eq!(
        message.format("en", &[("from", Arg::Str(from.text)), ("to", Arg::Str(to.text))]).unwrap(),
        format!("Add OT Survey RG1 Passages only ({} to {})", from.text, to.text)
    );
    // the draft of es-419 has the interface words only: with kitchen's Spanish names it reads as a sentence
    let (_, _, drafts, _) = web_drafts().into_iter().find(|(area, lang, _, _)| *area == "passages" && *lang == "es-419").unwrap();
    let draft = Message::new(flat(drafts)["passages_add_ot_rg1"].clone());
    assert_eq!(
        draft.format("es-419", &[("from", Arg::Str(from.text)), ("to", Arg::Str(to.text))]).unwrap(),
        format!("Agregar solo los pasajes RG1 del Antiguo Testamento (de {} a {})", from.text, to.text)
    );
    // a language kitchen has no names for (Papuan Malay, `pmy`): the answer is the English name, marked as the English of last resort, and that is what the page shows
    let pmy = canon::name(BookKey::new(*b"GEN"), &["pmy"], Form::Short).unwrap();
    assert!(canon::locale_for("pmy").is_none(), "kitchen holds no names for pmy");
    assert_eq!(pmy.locale, "en");
    assert_eq!(pmy.text, "Genesis");
}

#[test]
fn the_drafts_of_the_four_buttons_hold_the_english_placeholders_and_no_book_name_in_any_language() {
    let names = kitchen_names();
    let en = english();
    let mut checked = 0;
    for (area, lang, messages, _) in web_drafts() {
        if area != "passages" {
            continue;
        }
        let drafts = flat(messages);
        for id in IDS {
            let text = &drafts[id];
            let mut want = Message::new(en[id].clone()).placeholders().unwrap();
            let mut got = Message::new(text.clone()).placeholders().unwrap();
            want.sort();
            got.sort();
            assert_eq!(got, want, "{lang}/{id}: the placeholders of the English");
            // the placeholders stand where the names go: remove them and compare what is left with every name of kitchen, in every language
            let rest = text.replace("{from}", " ").replace("{to}", " ");
            for name in &names {
                assert!(!contains_name(&rest, name), "{lang}/{id}: the draft holds the book name {name:?}: {text}");
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 37 * 4, "37 drafted languages, four buttons");
}

#[test]
fn the_ranges_of_the_buttons_are_the_books_the_labels_said_and_song_of_songs_is_kitchens_name() {
    let english_of = |code: &str| canon::name(BookKey::new(code.to_ascii_uppercase().as_bytes().try_into().unwrap()), &["en"], Form::Short).unwrap().text;
    for (from, to) in [("gen", "deu"), ("jos", "est"), ("job", "sng"), ("isa", "mal")] {
        let (a, b) = (english_of(from), english_of(to));
        assert!(!a.is_empty() && !b.is_empty());
    }
    assert_eq!(english_of("sng"), "Song of Songs");
    assert_eq!(english_of("deu"), "Deuteronomy");
}
