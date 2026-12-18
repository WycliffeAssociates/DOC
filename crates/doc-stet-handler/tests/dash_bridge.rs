#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A bridge written with an en dash or an em dash (`\v 3–4`) in STET: the verse the second number names is in the text, under the bridge, so it is not reported as missing
//! and is not marked as a verse this Bible does not have; the entry and its findings are those of a bridge written with a hyphen.

use doc_stet::{build_entries, BuildInput, BuildOutput, Compat, LoadedBook, PassageRefDto, WordEntryDto};
use doc_verse::BookVerses;

fn bridged(designator: &str) -> String {
    format!("\\id GEN\n\\c 1\n\\p\n\\v 1 one\n\\v 2 two\n\\v {designator} three and four\n\\v 5 five\n")
}

const PLAIN: &str = "\\id GEN\n\\c 1\n\\p\n\\v 1 uno\n\\v 2 dos\n\\v 3 tres\n\\v 4 cuatro\n\\v 5 cinco\n";

fn loaded(lang: &str, usfm: &str, compat: &Compat) -> LoadedBook {
    let text = doc_verse::source::for_compat(usfm, &compat.verse()).into_owned();
    LoadedBook { lang: lang.into(), resource_type_name: doc_l10n::resource_type_name("ulb").unwrap().to_string(), national_book_name: "Genesis".into(), verses: BookVerses::from_usfm(&doc_usfm::usfm::parse_book(&text), &compat.verse()) }
}

/// Genesis 1, the verses `asked`: the source language reads `source`, the target a text with every verse on its own.
fn built(source: &str, asked: &[&str], compat: &Compat) -> BuildOutput {
    let (src, tgt) = ([loaded("en", source, compat)], [loaded("es-419", PLAIN, compat)]);
    let dtos = [WordEntryDto {
        words: vec!["word".into()],
        strongs_numbers: String::new(),
        definition: "A definition.".into(),
        passage_ref_dtos: vec![PassageRefDto {
            lang0_code: "en".into(),
            lang1_code: "es-419".into(),
            book_code: "gen".into(),
            book_name: "Genesis".into(),
            chapter_num: 1,
            source_reference: format!("Genesis 1:{}", asked.join(",")),
            target_reference: format!("Genesis 1:{}", asked.join(",")),
            verse_refs: asked.iter().map(|v| (*v).to_string()).collect(),
            source_text_with_bolding: None,
        }],
        bolded_phrases: Vec::new(),
    }];
    let input = BuildInput { lang0: "en", lang1: "es-419", lang0_type: "ulb", lang1_type: "ulb", dtos: &dtos, source_books: &src, target_books: &tgt };
    build_entries(&input, compat).unwrap()
}

/// The findings, the dash of the label written as a hyphen (to compare with the bridge written with a hyphen).
fn findings(out: &BuildOutput, dash: char) -> Vec<(String, String)> {
    out.findings.iter().map(|f| (f.code.clone(), f.message.replace(dash, "-"))).collect()
}

#[test]
fn the_second_number_of_a_dash_bridge_is_not_reported_as_missing() {
    let compat = Compat::product();
    for dash in ['\u{2013}', '\u{2014}'] {
        let label = format!("3{dash}4");
        for asked in [vec!["4"], vec!["3"], vec!["3", "4"], vec!["2", "3", "4", "5"]] {
            let out = built(&bridged(&label), &asked, &compat);
            let entry = &out.entries[0].passage_entries[0];
            let codes: Vec<&str> = out.findings.iter().map(|f| f.code.as_str()).collect();
            for wrong in ["verse_missing", "range_verses_not_found", "verse_label_not_plain", "verse_inside_bridge"] {
                assert!(!codes.contains(&wrong), "{asked:?}: {:?}", out.findings.iter().map(|f| (&f.code, &f.message)).collect::<Vec<_>>());
            }
            assert!(entry.source_text.contains("three and four") && !entry.source_text.contains(dash), "{asked:?}: {}", entry.source_text);
            // no verse of the source cell is marked as one this Bible does not have; the bridge is printed under its label as written
            assert!(entry.source_verses.iter().all(|v| !v.missing), "{asked:?}: {:?}", entry.source_verses);
            assert!(entry.source_verses.iter().any(|v| v.number == label && v.paragraphs.join(" ") == "three and four"), "{asked:?}: {:?}", entry.source_verses);
            // everything is as for the bridge written with a hyphen, but for the label
            let hyphen = built(&bridged("3-4"), &asked, &compat);
            assert_eq!(findings(&out, dash), findings(&hyphen, '-'), "{asked:?}");
            let twin = &hyphen.entries[0].passage_entries[0];
            assert_eq!((entry.source_text.as_str(), entry.target_text.as_str()), (twin.source_text.as_str(), twin.target_text.as_str()), "{asked:?}");
            assert_eq!(entry.source_verses.iter().map(|v| (v.number.replace(dash, "-"), &v.paragraphs, v.missing, v.bridge.as_ref().map(|b| b.replace(dash, "-")))).collect::<Vec<_>>(), twin.source_verses.iter().map(|v| (v.number.clone(), &v.paragraphs, v.missing, v.bridge.clone())).collect::<Vec<_>>(), "{asked:?}");
        }
        // asked for by its second number alone: the true bridge message
        let out = built(&bridged(&label), &["4"], &compat);
        assert!(out.findings.iter().any(|f| f.code == "verse_from_bridge" && f.message.contains(&format!("verse 4 is part of the bridge {label}; its text is the bridge's"))), "{:?}", out.findings.iter().map(|f| (&f.code, &f.message)).collect::<Vec<_>>());
    }
}
