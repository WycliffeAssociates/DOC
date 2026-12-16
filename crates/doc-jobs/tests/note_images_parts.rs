#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A picture in a note (markdown `![x](ADDRESS)`), through the REAL core and the real Jude fixtures: the notes' HTML carries an `<img>` with the address as written, and
//! `doc_jobs::note_images::finding` reads it from the parts, for the Word file and for the PDF; a note without a picture gives none; the Word body is the same with the picture
//! and with its `<img>` tag taken out (the picture adds nothing to the document).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use doc_jobs::core_stage::run_core_with_readers;
use doc_jobs::note_images::{finding, Output};
use doc_jobs::pipeline::{label_sets, prepare, RepoInfo};
use doc_l10n::Labeler;
use doc_lookup::reader::{MemRepo, RepoReader};
use serde_json::{json, Value};

const HTTPS: &str = "![a concept](https://pictures.example.org/concept.png)";
const RELATIVE: &str = "![local](pictures/local.png)";

fn content_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/content")
}

fn walk(root: &Path, dir: &Path, repo: &mut MemRepo) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(root, &p, repo);
        } else {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            *repo = std::mem::take(repo).with_bytes(&rel, &std::fs::read(&p).unwrap());
        }
    }
}

/// The fixture repository `name`; with `tail` the Jude verse-3 note ends with it.
fn repo(name: &str, tail: &str) -> Arc<dyn RepoReader> {
    let root = content_root().join(name);
    let mut r = MemRepo::new();
    walk(&root, &root, &mut r);
    if !tail.is_empty() && name.ends_with("_tn") {
        let note = std::fs::read_to_string(root.join("jud/01/03.md")).unwrap();
        r = r.with("jud/01/03.md", &format!("{note}\n\n{tail}\n"));
    }
    Arc::new(r)
}

/// The look's parts of the English Jude with the notes.
fn parts(tail: &str) -> Value {
    let types = ["ulb", "tn"];
    let resources: Vec<Value> = types.iter().map(|t| json!({"lang_code": "en", "resource_type": t, "book_code": "jud"})).collect();
    let raw = json!({"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": resources});
    let p = prepare(&raw).unwrap();
    let mut infos = Vec::new();
    let mut readers: HashMap<String, Arc<dyn RepoReader>> = HashMap::new();
    for (i, t) in types.iter().enumerate() {
        let segment = format!("en_{t}");
        infos.push(RepoInfo { index: i, url: format!("https://content.example.invalid/unfoldingWord/{segment}"), segment: segment.clone(), resource_type: (*t).into(), lang_name: "L".into(), localized_lang_name: "L".into(), direction: "ltr".into() });
        readers.insert(segment.clone(), repo(&segment, tail));
    }
    let labels = label_sets(&Labeler::shipped(), &p.valid);
    run_core_with_readers(&raw, &infos, &[], &readers, "proposed_look", true, false, &labels, None, true).expect("the core builds the document").parts
}

fn word_body(parts: &Value) -> String {
    let list: Vec<&Value> = parts.as_array().unwrap().iter().filter(|p| p["content"].is_string()).collect();
    let contents: Vec<&str> = list.iter().map(|p| p["content"].as_str().unwrap()).collect();
    let rtl: Vec<bool> = list.iter().map(|p| p["is_rtl"].as_bool().unwrap_or(false)).collect();
    let job = doc_docx::Job { book: "Jude", title1: "t1", title2: "t2", year: 2026, parts: &contents, books: &[], page_footer: None, generated_half_points: None, generated_on: None, label_lang: None, rtl: &rtl };
    let built = doc_docx::body::build(&job).expect("the docx is written");
    String::from_utf8(built.files.iter().find(|(n, _)| n == "word/document.xml").expect("the body part").1.clone()).unwrap()
}

fn all_content(parts: &Value) -> String {
    parts.as_array().unwrap().iter().filter_map(|p| p["content"].as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_markdown_picture_in_a_note_is_one_finding_for_the_word_file_and_for_the_pdf() {
    // Translation Notes: a relative picture reaches the HTML as an <img> (the address as written); an https one is reduced to the text `![alt]` by the notes' link pass (the
    // address is dropped, as DOC's Python did), and is counted from that
    let with = parts(&format!("{HTTPS}\n\n{RELATIVE}"));
    assert!(all_content(&with).contains("<img src=\"pictures/local.png\""), "the notes' HTML has the relative picture, the address as written");
    assert!(all_content(&with).contains("![a concept]") && !all_content(&with).contains("pictures.example.org"), "the https picture is the text `![alt]` and its address is dropped");
    for (output, who) in [(Output::Word, "Word file"), (Output::Pdf, "PDF")] {
        let f = finding(&with, output).unwrap_or_else(|| panic!("{who}: no finding"));
        assert_eq!((f["code"].as_str(), f["severity"].as_str(), f["count"].as_u64()), (Some("note_image_left_out"), Some("info"), Some(2)), "{f}");
        let m = f["message"].as_str().unwrap();
        assert!(m.contains(who) && m.contains("pictures/local.png") && m.contains("![a concept]") && m.contains("Jude"), "{who}: {m}");
        assert!(f.get("origin").is_none() && f.get("lang").is_none(), "a plain finding: {f}");
    }
}

#[test]
fn a_note_without_a_picture_gives_no_finding_and_a_picture_adds_nothing_to_the_word_file() {
    let without = parts("");
    assert!(!all_content(&without).contains("<img") && !all_content(&without).contains("!["), "the fixtures have no picture");
    assert!(finding(&without, Output::Word).is_none() && finding(&without, Output::Pdf).is_none());
    // the same document: the Word body with a relative picture is the one without it (the writer carries no picture)
    assert_eq!(word_body(&parts(RELATIVE)), word_body(&without), "the picture changes nothing in the Word body");
}
