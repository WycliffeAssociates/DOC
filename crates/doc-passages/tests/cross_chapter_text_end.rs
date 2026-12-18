//! A range across chapters ends a chapter where the text ends it, not where the numbering scheme does (SF-10): a verse the text has past the scheme's last verse of the
//! start chapter, or of a chapter between the two ends, is inside the range asked for and is printed. The scheme still says where a chapter ends when the text has no
//! verse past it, so a verse the scheme counts and the text lacks is still reported.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use doc_passages::{build, Compat, LangInput, PassagesRequest};
use doc_verse::{BookVerses, ChapterVerses, Line, LineKind, SchemeId, VerseText};
use serde_json::json;

fn verse(n: u16) -> VerseText {
    VerseText { label: n.to_string(), written: n.to_string(), first: n, last: n, glued: false, lines: vec![Line { kind: LineKind::Prose, marker: "p".into(), level: 0, text: format!("t{n}") }], bare_lines: None, headings: Vec::new() }
}

fn book(code: &str, chapters: &[(u32, u16)]) -> BookVerses {
    BookVerses { book: code.into(), chapters: chapters.iter().map(|(number, count)| ChapterVerses { number: *number, verses: (1..=*count).map(verse).collect() }).collect() }
}

fn across(book_code: &str, lang: &str, from: (u32, &str), to: (u32, &str)) -> serde_json::Value {
    json!({"is_available": true, "reference": {"book_code": book_code, "book_name": book_code, "end_chapter": to.0, "end_chapter_verse_ref": to.1, "lang_code": lang, "start_chapter": from.0, "start_chapter_verse_ref": from.1}})
}

fn request(refs: Vec<serde_json::Value>) -> PassagesRequest {
    serde_json::from_value(json!({"bible_references": refs, "lang0_code": "en", "lang0_name": "English", "lang1_code": "xx", "lang1_name": "Other"})).unwrap()
}

/// The `(chapter, label)` of every verse printed in the first language's column.
fn labels(b: &doc_passages::Built) -> Vec<(u32, String)> {
    b.rows.iter().flat_map(|r| r.lang0.iter().flat_map(|p| p.verses.iter().map(|v| (v.chapter, v.label.clone())))).collect()
}

fn built(books: &BookVerses, from: (u32, &str), to: (u32, &str), scheme: &str) -> doc_passages::Built {
    let code = books.book.clone();
    let req = request(vec![across(&code, "en", from, to), across(&code, "xx", from, to)]);
    let scheme = SchemeId::parse(scheme);
    assert!(scheme.is_some());
    build(&req, &LangInput { usfm_type: "ulb", books: std::slice::from_ref(books), scheme }, &LangInput { usfm_type: "ulb", books: std::slice::from_ref(books), scheme }, &Compat::fixed()).unwrap()
}

/// The reviewer's case: Acts 19 has 40 verses in the scheme `ulb`; this text has `\v 41`. Acts 19:39 to 20:2 has it.
#[test]
fn a_verse_past_the_schemes_last_verse_is_still_in_a_cross_chapter_range() {
    let acts = book("act", &[(19, 41), (20, 2)]);
    let b = built(&acts, (19, "39"), (20, "2"), "ulb");
    assert_eq!(labels(&b), [(19, "39".to_string()), (19, "40".to_string()), (19, "41".to_string()), (20, "1".to_string()), (20, "2".to_string())]);
    assert!(!b.findings.iter().any(|f| f.code == "verse_not_found"), "{:?}", b.findings.iter().map(|f| (&f.code, &f.message)).collect::<Vec<_>>());
}

/// The same for a chapter between the two ends: Psalm 51 numbered the Hebrew way has 21 verses, the scheme `eng` has 19.
#[test]
fn a_chapter_between_the_ends_is_shown_to_the_texts_last_verse() {
    let psalms = book("psa", &[(50, 23), (51, 21), (52, 9)]);
    let b = built(&psalms, (50, "23"), (52, "1"), "eng");
    let got = labels(&b);
    assert_eq!(got.first(), Some(&(50, "23".to_string())));
    assert_eq!(got.iter().filter(|(c, _)| *c == 51).map(|(_, l)| l.as_str()).collect::<Vec<_>>(), (1..=21).map(|n| n.to_string()).collect::<Vec<_>>());
    assert_eq!(got.last(), Some(&(52, "1".to_string())));
}

/// The scheme still decides where a chapter ends when the text does not go past it: a text of Acts 19 that stops at verse 40 under `eng` (41 verses) is told that 41 is
/// not there, as before; and a text with exactly the scheme's verses has no finding.
#[test]
fn a_verse_the_scheme_counts_and_the_text_lacks_is_still_reported() {
    let short = book("act", &[(19, 40), (20, 2)]);
    let b = built(&short, (19, "39"), (20, "2"), "eng");
    assert_eq!(labels(&b).iter().filter(|(c, _)| *c == 19).count(), 2);
    let f = b.findings.iter().find(|f| f.code == "verse_not_found").expect("verse 41 of the scheme is not in the text");
    assert!(f.message.contains("41"), "{}", f.message);
    let exact = built(&short, (19, "39"), (20, "2"), "ulb");
    assert!(!exact.findings.iter().any(|f| f.code == "verse_not_found"));
}

/// A bridge that ends past the scheme's last verse is found too (`\v 40-41`).
#[test]
fn a_bridge_past_the_schemes_last_verse_is_in_the_range() {
    let mut acts = book("act", &[(19, 39), (20, 2)]);
    acts.chapters[0].verses.push(VerseText { label: "40-41".into(), written: "40-41".into(), first: 40, last: 41, glued: false, lines: vec![Line { kind: LineKind::Prose, marker: "p".into(), level: 0, text: "bridge".into() }], bare_lines: None, headings: Vec::new() });
    let b = built(&acts, (19, "39"), (20, "2"), "ulb");
    let texts: Vec<String> = b.rows.iter().flat_map(|r| r.lang0.iter().flat_map(|p| p.verses.iter().flat_map(|v| v.paragraphs.iter().cloned()))).collect();
    assert!(texts.iter().any(|t| t == "bridge"), "{texts:?}");
    assert!(!b.findings.iter().any(|f| f.code == "verse_not_found"), "{:?}", b.findings.iter().map(|f| (&f.code, &f.message)).collect::<Vec<_>>());
}
