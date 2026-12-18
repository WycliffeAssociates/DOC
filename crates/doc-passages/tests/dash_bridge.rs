//! A bridge written with an en dash or an em dash (`\v 3–4`) in Passages: the verse the second number names is in the text, under the bridge, so it is not reported as
//! not found and is not marked as missing beside the other language; the findings are those of a bridge written with a hyphen.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use doc_passages::{build, Built, Compat, LangInput, PassagesRequest};
use doc_verse::BookVerses;
use serde_json::json;

fn product() -> Compat {
    Compat::from_values(None, None).unwrap()
}

fn book(usfm: &str, compat: &Compat) -> BookVerses {
    let source = doc_verse::source::for_compat(usfm, &compat.verse()).into_owned();
    BookVerses::from_usfm(&doc_usfm::usfm::parse_book(&source), &compat.verse())
}

fn bridged(designator: &str) -> String {
    format!("\\id GEN\n\\c 1\n\\p\n\\v 1 one\n\\v 2 two\n\\v {designator} three and four\n\\v 5 five\n")
}

const PLAIN: &str = "\\id GEN\n\\c 1\n\\p\n\\v 1 uno\n\\v 2 dos\n\\v 3 tres\n\\v 4 cuatro\n\\v 5 cinco\n";

/// Genesis 1, the verses `asked`, in two languages: the first reads `first`, the second a text with every verse on its own.
fn built(first: &str, asked: &str, compat: &Compat) -> Built {
    let reference = |lang: &str| json!({"is_available": true, "reference": {"book_code": "gen", "book_name": "Genesis", "end_chapter": null, "end_chapter_verse_ref": null, "lang_code": lang, "start_chapter": 1, "start_chapter_verse_ref": asked}});
    let req: PassagesRequest = serde_json::from_value(json!({"bible_references": [reference("en"), reference("es-419")], "lang0_code": "en", "lang0_name": "English", "lang1_code": "es-419", "lang1_name": "Spanish"})).unwrap();
    let (b0, b1) = (book(first, compat), book(PLAIN, compat));
    build(&req, &LangInput { usfm_type: "ulb", books: &[b0], scheme: None }, &LangInput { usfm_type: "ulb", books: &[b1], scheme: None }, compat).unwrap()
}

/// One printed verse: `(label, text, missing, bridge)`.
type Printed = (String, String, bool, Option<(u32, u32)>);

/// Every verse of the first language's column.
fn verses(b: &Built) -> Vec<Printed> {
    b.rows.iter().filter_map(|r| r.lang0.as_ref()).flat_map(|p| p.verses.iter()).map(|v| (v.label.clone(), v.paragraphs.join(" | "), v.missing, v.bridge)).collect()
}

/// The findings about the first language, the dash of the label written as a hyphen (to compare with the bridge written with a hyphen).
fn findings(b: &Built, dash: char) -> Vec<(String, String)> {
    b.findings.iter().map(|f| (f.code.clone(), f.message.replace(dash, "-"))).collect()
}

#[test]
fn the_second_number_of_a_dash_bridge_is_not_reported_as_not_found() {
    for dash in ['\u{2013}', '\u{2014}'] {
        let label = format!("3{dash}4");
        for asked in ["4", "3", "3-4", "1-5", "2,4"] {
            let b = built(&bridged(&label), asked, &product());
            let codes: Vec<&str> = b.findings.iter().map(|f| f.code.as_str()).collect();
            assert!(!codes.contains(&"verse_not_found"), "{asked}: {:?}", b.findings.iter().map(|f| (&f.code, &f.message)).collect::<Vec<_>>());
            assert!(!codes.contains(&"verse_label_not_plain"), "{asked}: a range of two numbers is not described as a letter, a list or a word: {codes:?}");
            let got = verses(&b);
            // no verse is marked as one this Bible does not have, and the bridge's text is there once, under its label as written
            assert!(got.iter().all(|v| !v.2), "{asked}: {got:?}");
            assert_eq!(got.iter().filter(|v| v.1 == "three and four").map(|v| v.0.as_str()).collect::<Vec<_>>(), vec![label.as_str()], "{asked}: {got:?}");
            // everything is as for the bridge written with a hyphen, but for the label
            let hyphen = built(&bridged("3-4"), asked, &product());
            assert_eq!(findings(&b, dash), findings(&hyphen, '-'), "{asked}");
            assert_eq!(got.iter().map(|v| (v.0.replace(dash, "-"), v.1.clone(), v.2, v.3)).collect::<Vec<_>>(), verses(&hyphen), "{asked}");
        }
        // asked for by its second number alone: the true bridge message, and the bridge named under the verse
        let b = built(&bridged(&label), "4", &product());
        assert_eq!(verses(&b), vec![(label.clone(), "three and four".to_string(), false, Some((3, 4)))]);
        assert!(b.findings.iter().any(|f| f.code == "bridge_text_under_member" && f.message.contains("verse 4 is part of a bridge")), "{:?}", b.findings.iter().map(|f| (&f.code, &f.message)).collect::<Vec<_>>());
    }
}

#[test]
fn as_built_the_verse_is_found_by_its_first_number_as_it_was() {
    let compat = Compat::from_values(Some("as_built"), None).unwrap();
    let b = built(&bridged("3\u{2013}4"), "3", &compat);
    assert_eq!(verses(&b).iter().map(|v| v.1.as_str()).collect::<Vec<_>>(), vec!["\u{2013}4 three and four"]);
}
