//! A verse range or an end verse of billions is read in bounded time and memory, and the verses the text has are all there (LKP-1, P1).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use doc_passages::{build, Compat, LangInput, PassagesRequest};
use doc_verse::{BookVerses, ChapterVerses, Line, LineKind, VerseText};
use serde_json::json;

fn verse(n: u16) -> VerseText {
    VerseText { label: n.to_string(), written: n.to_string(), first: n, last: n, glued: false, lines: vec![Line { kind: LineKind::Prose, marker: "p".into(), level: 0, text: format!("t{n}") }], bare_lines: None, headings: Vec::new() }
}

fn book(code: &str, chapters: &[(u32, u16)]) -> BookVerses {
    BookVerses { book: code.into(), chapters: chapters.iter().map(|(number, count)| ChapterVerses { number: *number, verses: (1..=*count).map(verse).collect() }).collect() }
}

fn request(refs: Vec<serde_json::Value>) -> PassagesRequest {
    serde_json::from_value(json!({"bible_references": refs, "lang0_code": "en", "lang0_name": "English", "lang1_code": "xx", "lang1_name": "Other"})).unwrap()
}

fn one_chapter(book_code: &str, lang: &str, from: &str, to: &str) -> serde_json::Value {
    json!({"is_available": true, "reference": {"book_code": book_code, "book_name": book_code, "end_chapter": null, "end_chapter_verse_ref": null, "lang_code": lang, "start_chapter": 1, "start_chapter_verse_ref": format!("{from}-{to}")}})
}

fn across(book_code: &str, lang: &str, end_verse: &str) -> serde_json::Value {
    json!({"is_available": true, "reference": {"book_code": book_code, "book_name": book_code, "end_chapter": 2, "end_chapter_verse_ref": end_verse, "lang_code": lang, "start_chapter": 1, "start_chapter_verse_ref": "1"}})
}

fn modes() -> [(&'static str, Compat); 2] {
    [("as_built", Compat::as_built()), ("fixed", Compat::fixed())]
}

fn texts(b: &doc_passages::Built, col: usize) -> Vec<String> {
    b.rows
        .iter()
        .flat_map(|r| {
            let p = if col == 0 { r.lang0.as_ref() } else { r.lang1.as_ref() };
            p.into_iter().flat_map(|p| p.verses.iter().flat_map(|v| v.paragraphs.iter().cloned()))
        })
        .collect()
}

#[test]
fn a_range_of_billions_finds_every_verse_the_text_has_and_counts_the_rest() {
    for (mode, compat) in modes() {
        let (a, b) = (book("jud", &[(1, 8)]), book("jud", &[(1, 8)]));
        let req = request(vec![one_chapter("jud", "en", "1", "4000000000"), one_chapter("jud", "xx", "1", "4000000000")]);
        let built = build(&req, &LangInput { usfm_type: "ulb", books: &[a], scheme: None }, &LangInput { usfm_type: "ulb", books: &[b], scheme: None }, &compat).unwrap();
        assert_eq!(texts(&built, 0), (1..=8).map(|n| format!("t{n}")).collect::<Vec<_>>(), "{mode}: the eight verses of the chapter are all there");
        let f = built.findings.iter().find(|f| f.code == "verse_not_found").unwrap_or_else(|| panic!("{mode}: the verses past the chapter are a finding"));
        assert!(f.message.contains("more are not in"), "{mode}: {}", f.message);
        assert!(f.message.contains(" and 3999999892 more are not in"), "{mode}: {}", f.message);
        assert!(f.message.len() < 1_000, "{mode}: the finding names at most a hundred and counts the rest ({} bytes)", f.message.len());
    }
}

#[test]
fn the_longest_range_a_chapter_has_is_listed_as_it_was() {
    // 31 verses asked, 8 there: the 23 missing are all named (well under the limit), no count
    for (mode, compat) in modes() {
        let (a, b) = (book("jud", &[(1, 8)]), book("jud", &[(1, 8)]));
        let req = request(vec![one_chapter("jud", "en", "1", "31"), one_chapter("jud", "xx", "1", "31")]);
        let built = build(&req, &LangInput { usfm_type: "ulb", books: &[a], scheme: None }, &LangInput { usfm_type: "ulb", books: &[b], scheme: None }, &compat).unwrap();
        let f = built.findings.iter().find(|f| f.code == "verse_not_found").unwrap();
        assert!(f.message.starts_with("verse(s) 9, 10, 11,") && f.message.contains(", 31 are not in"), "{mode}: {}", f.message);
        assert!(!f.message.contains(" more"), "{mode}: {}", f.message);
    }
}

#[test]
fn an_end_verse_of_billions_in_another_chapter_is_bounded() {
    for (mode, compat) in modes() {
        let (a, b) = (book("gen", &[(1, 31), (2, 25)]), book("gen", &[(1, 31), (2, 25)]));
        let req = request(vec![across("gen", "en", "4000000000"), across("gen", "xx", "4000000000")]);
        let built = build(&req, &LangInput { usfm_type: "ulb", books: &[a], scheme: None }, &LangInput { usfm_type: "ulb", books: &[b], scheme: None }, &compat).unwrap();
        let all = texts(&built, 0);
        // chapter 1 whole and the 25 verses of chapter 2
        assert_eq!(all.len(), 31 + 25, "{mode}");
        let f = built.findings.iter().find(|f| f.code == "verse_not_found").unwrap();
        assert!(f.message.len() < 1_000, "{mode}: {} bytes", f.message.len());
    }
}

#[test]
fn many_references_with_long_ranges_make_short_findings() {
    let compat = Compat::fixed();
    let refs: Vec<_> = (0..300).flat_map(|_| [one_chapter("jud", "en", "1", "4999"), one_chapter("jud", "xx", "1", "4999")]).collect();
    let req = request(refs);
    let (a, b) = (book("jud", &[(1, 8)]), book("jud", &[(1, 8)]));
    let built = build(&req, &LangInput { usfm_type: "ulb", books: &[a], scheme: None }, &LangInput { usfm_type: "ulb", books: &[b], scheme: None }, &compat).unwrap();
    let longest = built.findings.iter().filter(|f| f.code == "verse_not_found").map(|f| f.message.len()).max().unwrap();
    assert!(longest < 1_000, "{longest}");
}
