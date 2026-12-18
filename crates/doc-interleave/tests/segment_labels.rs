#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A verse row whose label has a segment letter (`5a`, LKP-8) is printed under its label as written and still takes the notes of its number: the notes are matched by the
//! number, not by the letters.

use doc_interleave::run_json;
use serde_json::{json, Value};

#[test]
fn a_row_labelled_with_a_segment_letter_takes_the_notes_of_its_number() {
    for strategy in ["lvo", "bvo"] {
        let input = json!({
            "request": {"assembly_strategy_kind": strategy, "document_request_source": "ui", "resource_requests": [
                {"lang_code": "en", "resource_type": "ulb", "book_code": "mat"}, {"lang_code": "en", "resource_type": "tn", "book_code": "mat"}]},
            "books": {
              "usfm": [{"lang_code": "en", "lang_name": "English", "book_code": "mat", "national_book_name": "Matthew", "resource_type_name": "Bible", "resource_type": "ulb",
                        "chapters": [[1, {"content": "<p>chapter</p>", "verses": [["4", "<span>four</span>"], ["5a", "<span>five a</span>"], ["5b", "<span>five b</span>"], ["6-7a", "<span>six</span>"]]}]]}],
              "tn": [{"lang_code": "en", "lang_name": "English", "book_code": "mat", "resource_type_name": "Translation Notes", "resource_type": "tn", "book_intro": "",
                      "chapters": [[1, {"intro_html": "", "verses": [["4", "<p>tn four</p>"], ["5", "<p>tn five</p>"], ["6-7", "<p>tn six</p>"]]}]]}]},
        });
        let out: Value = serde_json::from_str(&run_json(&input.to_string())).unwrap();
        assert_eq!(out["ok"], json!(true), "{strategy}: {out}");
        let parts: Vec<&str> = out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap()).collect();
        let at = |needle: &str| parts.iter().position(|p| p.contains(needle)).unwrap_or_else(|| panic!("{strategy}: no part with {needle}: {parts:#?}"));
        // the heading of the verse is its label as written
        assert!(at("Matthew 1:5a<") < at("five a"), "{strategy}");
        assert!(at("Matthew 1:5b<") < at("five b"), "{strategy}");
        assert!(at("Matthew 1:6-7a<") < at("six"), "{strategy}");
        // the notes of verse 5 are under 5a, and the notes of the bridge under the bridge
        let tn5 = at("tn five");
        assert!(at("five a") < tn5 && tn5 < at("five b"), "{strategy}: {parts:#?}");
        assert!(at("six") < at("tn six"), "{strategy}");
        // every note has a verse: no finding
        assert_eq!(out["findings"], json!([]), "{strategy}");
    }
}

/// A bridge written with an en dash or an em dash (`3–4`) is a row of a verse layout under its label as written, and takes the notes of the bridge as a bridge written
/// with a hyphen does.
#[test]
fn a_row_labelled_with_a_dash_bridge_is_printed_under_its_label_and_takes_the_notes_of_the_bridge() {
    for strategy in ["lvo", "bvo"] {
        for dash in ["\u{2013}", "\u{2014}"] {
            let label = format!("3{dash}4");
            let input = json!({
                "request": {"assembly_strategy_kind": strategy, "document_request_source": "ui", "resource_requests": [
                    {"lang_code": "en", "resource_type": "ulb", "book_code": "mat"}, {"lang_code": "en", "resource_type": "tn", "book_code": "mat"}]},
                "books": {
                  "usfm": [{"lang_code": "en", "lang_name": "English", "book_code": "mat", "national_book_name": "Matthew", "resource_type_name": "Bible", "resource_type": "ulb",
                            "chapters": [[1, {"content": "<p>chapter</p>", "verses": [["2", "<span>two</span>"], [label, "<span>three and four</span>"], ["5", "<span>five</span>"]]}]]}],
                  "tn": [{"lang_code": "en", "lang_name": "English", "book_code": "mat", "resource_type_name": "Translation Notes", "resource_type": "tn", "book_intro": "",
                          "chapters": [[1, {"intro_html": "", "verses": [["2", "<p>tn two</p>"], ["3-4", "<p>tn bridge</p>"], ["5", "<p>tn five</p>"]]}]]}]},
            });
            let out: Value = serde_json::from_str(&run_json(&input.to_string())).unwrap();
            assert_eq!(out["ok"], json!(true), "{strategy}: {out}");
            let parts: Vec<&str> = out["parts"].as_array().unwrap().iter().map(|p| p["content"].as_str().unwrap()).collect();
            let at = |needle: &str| parts.iter().position(|p| p.contains(needle)).unwrap_or_else(|| panic!("{strategy}: no part with {needle}: {parts:#?}"));
            assert!(at(&format!("Matthew 1:{label}<")) < at("three and four"), "{strategy}");
            let tn = at("tn bridge");
            assert!(at("three and four") < tn && tn < at("five"), "{strategy}: {parts:#?}");
            assert_eq!(out["findings"], json!([]), "{strategy}");
        }
    }
}
