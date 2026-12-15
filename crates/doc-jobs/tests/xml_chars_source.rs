#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A source file with a character a Word file cannot hold (a Russian note with a form feed between two lines made a Luke document Word refused to open,
//! data/doc-rs-docx-illegal-xml-char/report.md): the text is read without it, so the Word file, the PDF and the web page are made from the same text, and one info finding
//! `xml_character_removed` per file names the file and the character. Nothing else of the text changes; a clean source gives no finding.

use std::collections::HashMap;
use std::sync::Arc;

use doc_jobs::core_stage::run_core_with_readers;
use doc_jobs::pipeline::{label_sets, RepoInfo};
use doc_l10n::Labeler;
use doc_lookup::reader::{MemRepo, RepoReader};
use serde_json::{json, Value};

const CLEAN_NOTE: &str = "# Note\n\nFor you.\n# After the research\nOr \"after the detailed research\".\n";
const FF_NOTE: &str = "# Note\n\nFor you.\n\u{c}# After the research\nOr \"after the detailed research\".\n";

fn usfm(verse: &str) -> String {
    format!("\\id JUD\n\\h Jude\n\\toc1 Jude\n\\mt Jude\n\\c 1\n\\p\n\\v 3 {verse}\n")
}

/// The parts (one string) and the findings of a `ulb` + `tn` document of `jud`, with the given USFM verse and note text.
fn built(verse: &str, note: &str) -> (String, Vec<Value>) {
    let mut resources = vec![];
    let mut infos: Vec<RepoInfo> = vec![];
    let mut readers: HashMap<String, Arc<dyn RepoReader>> = HashMap::new();
    for (t, repo) in [("ulb", MemRepo::new().with("51-JUD.usfm", &usfm(verse))), ("tn", MemRepo::new().with("jud/01/03.md", note))] {
        let index = infos.len();
        resources.push(json!({"lang_code": "qxr", "resource_type": t, "book_code": "jud"}));
        infos.push(RepoInfo { index, url: format!("https://example.invalid/qxr_{t}"), segment: format!("qxr_{t}"), resource_type: t.into(), lang_name: "Test".into(), localized_lang_name: "Test".into(), direction: "ltr".into() });
        readers.insert(format!("qxr_{t}"), Arc::new(repo));
    }
    let raw = json!({"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": resources});
    let valid = doc_request::request::validate(&raw).unwrap();
    let labels = label_sets(&Labeler::shipped(), &valid);
    let out = run_core_with_readers(&raw, &infos, &[], &readers, "proposed_look", true, false, &labels, None, true).expect("the core runs");
    (out.parts.to_string(), out.findings.as_array().cloned().unwrap_or_default())
}

fn removed(findings: &[Value]) -> Vec<&Value> {
    findings.iter().filter(|f| f["code"] == "xml_character_removed").collect()
}

#[test]
fn a_form_feed_in_a_note_is_left_out_and_the_finding_names_the_file() {
    let (parts, findings) = built("In the beginning.", FF_NOTE);
    let f = removed(&findings);
    assert_eq!(f.len(), 1, "{findings:?}");
    assert_eq!((f[0]["severity"].as_str(), f[0]["origin"].as_str(), f[0]["lang"].as_str(), f[0]["resource"].as_str(), f[0]["file"].as_str()), (Some("info"), Some("source"), Some("qxr"), Some("tn"), Some("jud/01/03.md")));
    assert_eq!(f[0]["repo"], "https://example.invalid/qxr_tn");
    assert_eq!((f[0]["count"].as_u64(), f[0]["characters"][0]["code_point"].as_str(), f[0]["characters"][0]["name"].as_str()), (Some(1), Some("U+000C"), Some("FORM FEED")));
    assert!(!parts.contains("\\u000c") && !parts.contains('\u{c}'), "the form feed is not in the document's parts");
    assert!(parts.contains("For you.") && parts.contains("After the research"), "the words around it are");
    // the parts are those of the note without the form feed
    let (clean_parts, clean_findings) = built("In the beginning.", CLEAN_NOTE);
    assert_eq!(parts, clean_parts, "nothing but the character is different");
    assert!(removed(&clean_findings).is_empty(), "a clean source has no such finding: {clean_findings:?}");
}

#[test]
fn a_null_and_a_non_character_in_the_usfm_are_left_out_and_the_file_is_named() {
    let (parts, findings) = built("In\u{0} the\u{ffff} begin\u{fffe}ning.", CLEAN_NOTE);
    let f = removed(&findings);
    assert_eq!(f.len(), 1, "{findings:?}");
    assert_eq!((f[0]["resource"].as_str(), f[0]["file"].as_str(), f[0]["count"].as_u64()), (Some("ulb"), Some("51-JUD.usfm"), Some(3)));
    let names: Vec<&str> = f[0]["characters"].as_array().unwrap().iter().filter_map(|c| c["code_point"].as_str()).collect();
    assert_eq!(names, ["U+0000", "U+FFFE", "U+FFFF"]);
    assert!(parts.contains("In the beginning."), "{parts}");
}
