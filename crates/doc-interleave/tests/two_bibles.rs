#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Two Bibles of one language (SF-4). The first Bible's verses and chapters set the order; no text of the second Bible is left out when the two do not line up:
//! * a verse row of the second Bible whose label equals a row of the first follows that row, as it always did;
//! * a row with no equal label (a bridge on one side, a verse only the second has) is printed once, after the first Bible's row that its number follows, under its own label;
//! * a chapter that only the second Bible has, or whose verses only the second has, is printed at its place among the first Bible's chapters.

use doc_interleave::run_json;
use serde_json::{json, Value};

fn rows(prefix: &str, labels: &[&str]) -> Value {
    json!(labels.iter().map(|l| json!([l, format!("<span>{prefix} {l};</span>")])).collect::<Vec<_>>())
}

fn chapter(n: u64, prefix: &str, labels: &[&str]) -> Value {
    json!([n, {"content": format!("<p>{prefix} chapter {n};</p>"), "verses": rows(&format!("{prefix} {n}:"), labels)}])
}

fn bible(resource_type: &str, name: &str, chapters: Vec<Value>) -> Value {
    json!({"lang_code": "en", "lang_name": "English", "book_code": "luk", "national_book_name": "Luke", "resource_type_name": name, "resource_type": resource_type, "chapters": chapters})
}

fn run_with(strategy: &str, first: Vec<Value>, second: Vec<Value>, compat: &str) -> Value {
    let v = json!({
        "request": {"assembly_strategy_kind": strategy, "document_request_source": "ui", "resource_requests": [
            {"lang_code": "en", "resource_type": "ulb", "book_code": "luk"}, {"lang_code": "en", "resource_type": "reg", "book_code": "luk"}]},
        "books": {"usfm": [bible("ulb", "First Bible", first), bible("reg", "Second Bible", second)]},
        "bug_compat": compat,
    });
    let out: Value = serde_json::from_str(&run_json(&v.to_string())).unwrap();
    assert_eq!(out["ok"], json!(true), "{strategy}: {out}");
    out
}

fn run(strategy: &str, first: Vec<Value>, second: Vec<Value>) -> Value {
    run_with(strategy, first, second, "fixed")
}

/// The Bible text of the document in order: `first 1:2`, `second 1:1-2`, ... for the verse rows, `first chapter 1` for a whole chapter.
fn texts(out: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for p in out["parts"].as_array().unwrap() {
        let c = p["content"].as_str().unwrap();
        for piece in c.split(['>', ';']) {
            if piece.starts_with("first ") || piece.starts_with("second ") {
                found.push(piece.to_string());
            }
        }
    }
    found
}

fn headings(out: &Value) -> Vec<String> {
    out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap()).filter(|c| c.contains("Luke ")).map(|c| c.split("Luke ").nth(1).unwrap().split('<').next().unwrap().to_string()).collect()
}

#[test]
fn rows_with_equal_labels_follow_each_other_as_before() {
    for strategy in ["lvo", "bvo"] {
        let out = run(strategy, vec![chapter(1, "first", &["1", "2", "3"])], vec![chapter(1, "second", &["1", "2", "3"])]);
        assert_eq!(texts(&out), ["first 1: 1", "second 1: 1", "first 1: 2", "second 1: 2", "first 1: 3", "second 1: 3"], "{strategy}");
        assert_eq!(headings(&out), ["1:1", "1:1", "1:2", "1:2", "1:3", "1:3"], "{strategy}");
        assert_eq!(out["findings"], json!([]), "{strategy}");
    }
}

#[test]
fn a_bridge_of_the_second_bible_is_printed_once_where_it_begins() {
    for strategy in ["lvo", "bvo"] {
        let out = run(strategy, vec![chapter(1, "first", &["1", "2", "3"])], vec![chapter(1, "second", &["1-2", "3"])]);
        assert_eq!(texts(&out), ["first 1: 1", "second 1: 1-2", "first 1: 2", "first 1: 3", "second 1: 3"], "{strategy}");
        // the bridge is printed under its own label
        assert_eq!(headings(&out), ["1:1", "1:1-2", "1:2", "1:3", "1:3"], "{strategy}");
    }
}

#[test]
fn the_verses_of_the_second_bible_under_a_bridge_of_the_first_are_all_printed() {
    for strategy in ["lvo", "bvo"] {
        let out = run(strategy, vec![chapter(1, "first", &["1-2", "3"])], vec![chapter(1, "second", &["1", "2", "3"])]);
        assert_eq!(texts(&out), ["first 1: 1-2", "second 1: 1", "second 1: 2", "first 1: 3", "second 1: 3"], "{strategy}");
        assert_eq!(headings(&out), ["1:1-2", "1:1", "1:2", "1:3", "1:3"], "{strategy}");
    }
}

#[test]
fn a_verse_only_the_second_bible_has_is_printed_after_the_verse_it_follows() {
    for strategy in ["lvo", "bvo"] {
        // verse 3 is missing from the first Bible; verse 1 is missing from it in chapter 2
        let out = run(strategy, vec![chapter(1, "first", &["1", "2", "4"]), chapter(2, "first", &["2", "3"])], vec![chapter(1, "second", &["1", "2", "3", "4"]), chapter(2, "second", &["1", "2", "3"])]);
        assert_eq!(
            texts(&out),
            ["first 1: 1", "second 1: 1", "first 1: 2", "second 1: 2", "second 1: 3", "first 1: 4", "second 1: 4", "second 2: 1", "first 2: 2", "second 2: 2", "first 2: 3", "second 2: 3"],
            "{strategy}"
        );
    }
}

/// Two rows of the second Bible with one label (`\v 5a` and `\v 5b` were both rows labelled `5`), and two of the first: each row is printed once.
#[test]
fn rows_that_share_a_label_are_each_printed_once() {
    for strategy in ["lvo", "bvo"] {
        let second = json!([1, {"content": "<p>second chapter 1;</p>", "verses": [["4", "<span>second four;</span>"], ["5", "<span>second five a;</span>"], ["5", "<span>second five b;</span>"]]}]);
        let out = run(strategy, vec![chapter(1, "first", &["4", "5"])], vec![second.clone()]);
        assert_eq!(texts(&out), ["first 1: 4", "second four", "first 1: 5", "second five a", "second five b"], "{strategy}");
        // the other way round: the second Bible's one row is not printed twice
        let first = json!([1, {"content": "<p>first chapter 1;</p>", "verses": [["5", "<span>first five a;</span>"], ["5", "<span>first five b;</span>"]]}]);
        let out = run(strategy, vec![first], vec![chapter(1, "second", &["5"])]);
        assert_eq!(texts(&out), ["first five a", "second 1: 5", "first five b"], "{strategy}");
    }
}

/// A label with no number in it cannot be placed by number: the row follows the row before it in its own Bible.
#[test]
fn a_row_whose_label_has_no_number_follows_the_row_before_it() {
    for strategy in ["lvo", "bvo"] {
        let out = run(strategy, vec![chapter(1, "first", &["1", "2"])], vec![chapter(1, "second", &["1", "x", "2"])]);
        assert_eq!(texts(&out), ["first 1: 1", "second 1: 1", "second 1: x", "first 1: 2", "second 1: 2"], "{strategy}");
    }
}

#[test]
fn a_chapter_only_the_second_bible_has_is_printed_at_its_place() {
    let first = || vec![chapter(1, "first", &["1"]), chapter(3, "first", &["1"])];
    let second = || vec![chapter(1, "second", &["1"]), chapter(2, "second", &["1", "2"]), chapter(3, "second", &["1"]), chapter(4, "second", &["1"])];
    for strategy in ["lbo", "blo"] {
        let out = run(strategy, first(), second());
        assert_eq!(texts(&out), ["first chapter 1", "second chapter 1", "second chapter 2", "first chapter 3", "second chapter 3", "second chapter 4"], "{strategy}");
    }
    for strategy in ["lvo", "bvo"] {
        let out = run(strategy, first(), second());
        assert_eq!(texts(&out), ["first 1: 1", "second 1: 1", "second 2: 1", "second 2: 2", "first 3: 1", "second 3: 1", "second 4: 1"], "{strategy}");
        assert_eq!(headings(&out), ["1:1", "1:1", "2:1", "2:2", "3:1", "3:1", "4:1"], "{strategy}");
    }
}

/// The first Bible has the chapter and no verse in it (a chapter that is only its `\c`): the second Bible's verses of that chapter are still printed.
#[test]
fn the_second_bibles_verses_are_printed_when_the_first_has_the_chapter_and_no_verse() {
    for strategy in ["lvo", "bvo"] {
        let out = run(strategy, vec![chapter(1, "first", &["1"]), chapter(2, "first", &[])], vec![chapter(1, "second", &["1"]), chapter(2, "second", &["1", "2"])]);
        assert_eq!(texts(&out), ["first 1: 1", "second 1: 1", "second 2: 1", "second 2: 2"], "{strategy}");
    }
}

/// The chapter's source note of the second Bible goes with the first of its rows that is printed, whichever row of the first Bible that is under.
#[test]
fn the_second_bibles_chapter_note_is_printed_once_with_its_first_row() {
    for strategy in ["lvo", "bvo"] {
        let mut second = chapter(1, "second", &["1-2", "3"]);
        second[1]["note"] = json!("<p class=\"verse-notice\">a note about the source</p>");
        let out = run(strategy, vec![chapter(1, "first", &["1", "2", "3"])], vec![second]);
        let parts: Vec<&str> = out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap()).collect();
        let notes: Vec<usize> = parts.iter().enumerate().filter(|(_, p)| p.contains("a note about the source")).map(|(i, _)| i).collect();
        assert_eq!(notes.len(), 1, "{strategy}: {parts:#?}");
        assert!(parts[notes[0] + 1].contains("second 1: 1-2"), "{strategy}: {parts:#?}");
    }
}

/// The Python-parity set prints what Python prints: a row of the second Bible only under an equal label of the first.
#[test]
fn the_as_built_set_is_unchanged() {
    let compat = "as_built";
    let out = run_with("lvo", vec![chapter(1, "first", &["1", "2", "3"])], vec![chapter(1, "second", &["1-2", "3"])], compat);
    assert_eq!(texts(&out), ["first 1: 1", "first 1: 2", "first 1: 3", "second 1: 3"]);
    let out = run_with("lbo", vec![chapter(1, "first", &["1"])], vec![chapter(1, "second", &["1"]), chapter(2, "second", &["1"])], compat);
    assert_eq!(texts(&out), ["first chapter 1", "second chapter 1"]);
}
