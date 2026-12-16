#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The cache key: pinned golden hashes and a differential run against DOC's own `request_key.py` module (the hashing and slug code, over the settings this platform
//! has) on 300 generated requests (`scripts/key_oracle.py`). The key is not DOC's Python key: the platform does not hash the settings it does not have.

use doc_jobs::pipeline::prepare;
use serde_json::Value;

fn cases() -> Vec<Value> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/key_cases.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v["cases"].as_array().unwrap().clone()
}

#[test]
fn the_two_pinned_golden_keys() {
    for c in cases().iter().take(2) {
        let p = prepare(&c["request"]).unwrap_or_else(|v| panic!("{v:?}"));
        assert_eq!(p.key, c["key"].as_str().unwrap(), "{}", c["name"]);
    }
    // the literals: the key of the platform for DOC's golden requests (DOC's own keys, en_ulb_mat_51e0ec31fcf6 and en_ulb-tw_mat_3aedae0c17cc, hash settings the platform has not)
    let p = prepare(&cases()[0]["request"]).unwrap();
    assert_eq!(p.key, "en_ulb_mat_304e15909aa8");
    assert_ne!(p.key, "en_ulb_mat_51e0ec31fcf6");
    // the second request sends `limit_words: false`, a field the platform ignores: its key is the one of the request without it
    let p = prepare(&cases()[1]["request"]).unwrap();
    assert_eq!(p.key, "en_ulb-tw_mat_d385cc530841");
    assert_ne!(p.key, "en_ulb-tw_mat_3aedae0c17cc");
}

#[test]
fn the_pinned_key_for_the_slice_request() {
    let p = prepare(&cases()[2]["request"]).unwrap();
    assert_eq!(p.key, "en_ulb-tn_jud_14979c4c5aa9");
}

#[test]
fn differential_against_docs_request_key_module() {
    let (mut checked, mut rejected) = (0, 0);
    for c in cases() {
        match prepare(&c["request"]) {
            Ok(p) => {
                assert_eq!(p.key, c["key"].as_str().unwrap(), "{}: {}", c["name"], c["request"]);
                checked += 1;
            }
            Err(_) => rejected += 1,
        }
    }
    println!("checked {checked}, rejected by validation {rejected}");
    assert!(checked >= 100, "the differential run must cover many requests (checked {checked}, rejected {rejected})");
}

/// `limit_words` is no setting: a request that carries it (any value) has the key of the same request without it, one with Translation Words and one without.
/// (A request that carries a two-column note field is refused, see `crates/doc-request`.)
#[test]
fn a_limit_words_field_does_not_change_the_key() {
    for resource_types in [vec!["ulb", "tw"], vec!["tw"], vec!["ulb", "tn"]] {
        let rr: Vec<Value> = resource_types.iter().map(|t| serde_json::json!({"lang_code": "en", "resource_type": t, "book_code": "jud"})).collect();
        let base = serde_json::json!({"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": rr});
        let key = prepare(&base).unwrap().key;
        for value in [serde_json::json!(true), serde_json::json!(false), serde_json::json!(null), serde_json::json!("yes")] {
            let mut other = base.clone();
            other["limit_words"] = value.clone();
            assert_eq!(prepare(&other).unwrap().key, key, "{resource_types:?} limit_words={value}");
        }
    }
}

#[test]
fn delivery_only_settings_do_not_change_the_key() {
    let base = serde_json::json!({"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": [{"lang_code": "en", "resource_type": "ulb", "book_code": "jud"}]});
    let mut other = base.clone();
    other["email_address"] = serde_json::json!("x@y.org");
    other["generate_pdf"] = serde_json::json!(false);
    other["generate_epub"] = serde_json::json!(true);
    assert_eq!(prepare(&base).unwrap().key, prepare(&other).unwrap().key);
    let mut docx = base.clone();
    docx["generate_docx"] = serde_json::json!(true);
    assert_ne!(prepare(&base).unwrap().key, prepare(&docx).unwrap().key, "a docx request must not share a key with the HTML one");
}

/// The same request gives the same key, and every setting the key hashes changes it: the strategy, the layout, each option, the resources.
#[test]
fn every_real_field_changes_the_key_and_the_same_request_gives_the_same_key() {
    let base = serde_json::json!({"assembly_strategy_kind": "lbo", "document_request_source": "test", "assembly_layout_kind": "1c",
        "resource_requests": [{"lang_code": "en", "resource_type": "ulb", "book_code": "jud"}, {"lang_code": "en", "resource_type": "tn", "book_code": "jud"}]});
    let key = prepare(&base).unwrap().key;
    assert_eq!(prepare(&base.clone()).unwrap().key, key);
    let mut seen = std::collections::BTreeSet::from([key.clone()]);
    // each option flipped from its default (the show_* options default to true, the others to false)
    for (field, value) in [
        ("generate_docx", true), ("use_chapter_labels", true), ("use_prince", true),
        ("show_tn_book_intro", false), ("show_bc_book_intro", false), ("show_tn_chapter_intro", false), ("show_bc_chapter_commentary", false),
    ] {
        let mut other = base.clone();
        other[field] = serde_json::json!(value);
        let k = prepare(&other).unwrap().key;
        assert_ne!(k, key, "{field}");
        assert!(seen.insert(k), "{field}: the key is another field's key");
    }
    let mut other = base.clone();
    other["assembly_strategy_kind"] = serde_json::json!("blo");
    assert!(seen.insert(prepare(&other).unwrap().key), "assembly_strategy_kind");
    // the two column layout needs the book language order strategy and two languages
    let two = serde_json::json!({"assembly_strategy_kind": "blo", "document_request_source": "test", "assembly_layout_kind": "1c",
        "resource_requests": [{"lang_code": "en", "resource_type": "ulb", "book_code": "jud"}, {"lang_code": "fr", "resource_type": "ulb", "book_code": "jud"}]});
    let mut two_column = two.clone();
    two_column["assembly_layout_kind"] = serde_json::json!("2c_sl_sr");
    assert_ne!(prepare(&two).unwrap().key, prepare(&two_column).unwrap().key, "assembly_layout_kind");
    let mut other = base.clone();
    other["resource_requests"][1]["book_code"] = serde_json::json!("mat");
    assert!(seen.insert(prepare(&other).unwrap().key), "resources");
}
