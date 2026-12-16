#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! (Only the by-chapter strategies, `blo` and `bvo`, loop over the chapter numbers; `lbo` and `lvo` go through the files.)
//! A chapter number from a file or directory name (`20240101`, or a number too large for any type, which the readers saturate to 4 294 967 295) must not make the chapter loops run to it,
//! with a part for each chapter and language: the loops stop at a limit far above any book's chapters, the finding `chapter_beyond_table` names the number, and a book that has
//! real chapters (all 150 of Psalms) is walked whole (ILV-1).

use doc_interleave::run_json;
use serde_json::{json, Value};

fn tn_chapter(n: u64) -> Value {
    json!([n, {"intro_html": "", "verses": [["1", format!("<h4>Matthew {n}:1</h4><p>note {n}</p>")]]}])
}

fn input(strategy: &str, book: &str, chapters: &[u64]) -> Value {
    json!({
        "request": {"assembly_strategy_kind": strategy, "document_request_source": "ui", "resource_requests": [
            {"lang_code": "en", "resource_type": "ulb", "book_code": book}, {"lang_code": "en", "resource_type": "tn", "book_code": book}]},
        "books": {
          "usfm": [{"lang_code": "en", "lang_name": "English", "book_code": book, "national_book_name": "Book", "resource_type_name": "Bible", "resource_type": "ulb",
                    "chapters": chapters.iter().filter(|n| **n <= 150).map(|n| json!([n, {"content": format!("<p>text {n}</p>"), "verses": [["1", "<span>one</span>"]]}])).collect::<Vec<_>>()}],
          "tn": [{"lang_code": "en", "lang_name": "English", "book_code": book, "resource_type_name": "Translation Notes", "resource_type": "tn", "book_intro": "",
                  "chapters": chapters.iter().map(|n| tn_chapter(*n)).collect::<Vec<_>>()}]},
    })
}

fn run(strategy: &str, book: &str, chapters: &[u64]) -> Value {
    let out: Value = serde_json::from_str(&run_json(&input(strategy, book, chapters).to_string())).unwrap();
    assert_eq!(out["ok"], json!(true), "{strategy}: {out}");
    out
}

#[test]
fn a_chapter_number_of_billions_does_not_run_the_chapter_loops_to_it() {
    for strategy in ["blo", "bvo"] {
        for huge in [20_240_101_u64, 4_294_967_295] {
            let out = run(strategy, "mat", &[1, huge]);
            let parts = out["parts"].as_array().unwrap().len();
            assert!(parts < 5_000, "{strategy} {huge}: {parts} parts");
            let findings = out["findings"].as_array().unwrap();
            assert!(findings.iter().any(|f| f["code"] == "chapter_beyond_table"), "{strategy} {huge}: {findings:?}");
        }
    }
}

#[test]
fn every_chapter_of_the_longest_book_is_walked() {

    for strategy in ["blo", "bvo"] {
        let chapters: Vec<u64> = (1..=150).collect();
        let out = run(strategy, "psa", &chapters);
        let text = out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap().to_string()).collect::<Vec<_>>().join("\n");
        for n in [1, 2, 118, 119, 150] {
            assert!(text.contains(&format!("note {n}</p>")), "{strategy}: the notes of Psalm {n} are not in the document");
        }
        let findings = out["findings"].as_array().unwrap();
        assert!(!findings.iter().any(|f| f["code"] == "chapter_beyond_table"), "{strategy}: {findings:?}");
    }
}

#[test]
fn the_largest_chapter_the_loops_walk_is_far_above_any_book() {
    assert!(doc_interleave::interleave::MAX_CHAPTER_NUMBER >= 300);
}
