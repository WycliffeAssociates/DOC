#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! (Only the by-chapter strategies, `blo` and `bvo`, loop over the chapter numbers; `lbo` and `lvo` go through the files: there a chapter number that the file has many times
//! prints its notes, questions, commentary and introductions once, and each chapter's own text as written, SF-11.)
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

/// SF-11: in the language-ordered layouts every `\c` of the file is a chapter of the list. A chapter number that is there many times (a file of `\c 1` lines, or a `\c 3` typed
/// twice) prints the notes, the introduction and the second Bible's chapter of that number once; the text under each `\c` is printed as the source has it.
#[test]
fn a_chapter_marker_repeated_many_times_does_not_repeat_that_chapters_notes() {
    const COPIES: usize = 2_000;
    for strategy in ["lbo", "lvo"] {
        let mut v = input(strategy, "mat", &[1]);
        v["books"]["usfm"][0]["chapters"] = json!((0..COPIES).map(|i| json!([1, {"content": format!("<p>text copy {i};</p>"), "verses": [["1", format!("<span>verse copy {i};</span>")]]}])).collect::<Vec<_>>());
        v["books"]["usfm"].as_array_mut().unwrap().push(json!({"lang_code": "en", "lang_name": "English", "book_code": "mat", "national_book_name": "Book", "resource_type_name": "Second Bible",
            "resource_type": "reg", "chapters": [[1, {"content": "<p>second text</p>", "verses": [["1", "<span>second verse</span>"]]}]]}));
        v["books"]["tn"][0]["chapters"][0][1]["intro_html"] = json!("<h2>Intro</h2><p>chapter intro</p>");
        v["books"]["bc"] = json!([{"lang_code": "en", "lang_name": "English", "book_code": "mat", "resource_type_name": "Bible Commentary", "resource_type": "bc", "book_intro": "",
            "chapters": [[1, {"commentary": "<p>commentary 1</p>"}]]}]);
        v["request"]["resource_requests"].as_array_mut().unwrap().extend([json!({"lang_code": "en", "resource_type": "reg", "book_code": "mat"}), json!({"lang_code": "en", "resource_type": "bc", "book_code": "mat"})]);
        let out: Value = serde_json::from_str(&run_json(&v.to_string())).unwrap();
        assert_eq!(out["ok"], json!(true), "{strategy}: {out}");
        let parts: Vec<&str> = out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap()).collect();
        let count = |needle: &str| parts.iter().filter(|p| p.contains(needle)).count();
        assert_eq!(count("note 1</p>"), 1, "{strategy}: the notes of chapter 1");
        assert_eq!(count("chapter intro"), 1, "{strategy}: the introduction of chapter 1");
        assert_eq!(count(if strategy == "lbo" { "second text" } else { "second verse" }), 1, "{strategy}: the second Bible's chapter 1");
        if strategy == "lbo" {
            assert_eq!(count("commentary 1"), 1, "{strategy}: the commentary of chapter 1");
        }
        // the text under every `\c 1` is in the document, once, in the order of the file
        let text = if strategy == "lbo" { "text copy" } else { "verse copy" };
        let copies: Vec<usize> = parts.iter().filter(|p| p.contains(text)).map(|p| p.split("copy ").nth(1).unwrap().split(';').next().unwrap().parse().unwrap()).collect();
        assert_eq!(copies, (0..COPIES).collect::<Vec<_>>(), "{strategy}");
        // and the document grows with the file, not with the file times the chapter's notes: a few parts for each `\c`
        assert!(parts.len() <= 4 * COPIES + 20, "{strategy}: {} parts", parts.len());
    }
}

/// The small form of the same: a `\c 3` typed twice. Both texts are printed; the notes of chapter 3 once.
#[test]
fn a_chapter_marker_typed_twice_prints_both_texts_and_the_notes_once() {
    for strategy in ["lbo", "lvo"] {
        let mut v = input(strategy, "mat", &[3, 5]);
        let ch = |n: u64, t: &str| json!([n, {"content": format!("<p>{t}</p>"), "verses": [["1", format!("<span>{t}</span>")]]}]);
        v["books"]["usfm"][0]["chapters"] = json!([ch(3, "AAA"), ch(3, "BBB"), ch(5, "CCC")]);
        let out: Value = serde_json::from_str(&run_json(&v.to_string())).unwrap();
        let parts: Vec<&str> = out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap()).collect();
        let at = |needle: &str| parts.iter().position(|p| p.contains(needle)).unwrap_or_else(|| panic!("{strategy}: no part with {needle}"));
        assert!(at("AAA") < at("BBB") && at("BBB") < at("CCC"), "{strategy}");
        assert_eq!(parts.iter().filter(|p| p.contains("note 3</p>")).count(), 1, "{strategy}: the notes of chapter 3");
        assert_eq!(parts.iter().filter(|p| p.contains("note 5</p>")).count(), 1, "{strategy}: the notes of chapter 5");
        // the notes follow the first text of chapter 3
        assert!(at("AAA") < at("note 3</p>") && at("note 3</p>") < at("BBB"), "{strategy}");
    }
}
