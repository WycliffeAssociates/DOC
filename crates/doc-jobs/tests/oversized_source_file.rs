#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A source file above the size limit (LKP-23): DOC's core does not read it, makes the document without it and says in a finding which file of which repository it
//! was, how large it is and what the limit is. The repository here is a directory on disk read by the reader the product uses (`doc_acquire::DiskRepo`), with a
//! limit of 200 bytes so the files stay small: Jude is within it, 3 John is above it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use doc_acquire::DiskRepo;
use doc_jobs::core_stage::{run_core_with_readers, CoreInput};
use doc_jobs::pipeline::{label_sets, RepoInfo};
use doc_l10n::Labeler;
use doc_lookup::reader::RepoReader;
use serde_json::{json, Value};

const JUDE: &str = "\\id JUD\n\\h Jude\n\\mt Jude\n\\c 1\n\\p\n\\v 1 Jude, a servant of Jesus Christ.\n\\v 2 May mercy be multiplied to you.\n";

fn repository(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("doc-jobs-oversized-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("66-JUD.usfm"), JUDE).unwrap();
    let long = format!("\\id 3JN\n\\h 3 John\n\\mt 3 John\n\\c 1\n\\p\n\\v 1 The elder to beloved Gaius. {}\n", "Peace to you. ".repeat(30));
    assert!(JUDE.len() <= 200 && long.len() > 200);
    fs::write(dir.join("65-3JN.usfm"), long).unwrap();
    dir
}

fn run(dir: &Path, limit: u64) -> (String, Vec<Value>) {
    let raw = json!({"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": [
        {"lang_code": "en", "resource_type": "ulb", "book_code": "3jn"}, {"lang_code": "en", "resource_type": "ulb", "book_code": "jud"}]});
    let valid = doc_request::request::validate(&raw).unwrap();
    let labels = label_sets(&Labeler::shipped(), &valid);
    let infos: Vec<RepoInfo> = (0..2).map(|index| RepoInfo { index, url: "https://example.invalid/en_ulb".into(), segment: "en_ulb".into(), resource_type: "ulb".into(), lang_name: "English".into(), localized_lang_name: "English".into(), direction: "ltr".into() }).collect();
    let mut readers: HashMap<String, Arc<dyn RepoReader>> = HashMap::new();
    readers.insert("en_ulb".into(), Arc::new(DiskRepo::with_limit(dir.to_path_buf(), limit)));
    let out = run_core_with_readers(&raw, &infos, &[], &readers, "proposed_look", true, false, &labels, None, true).expect("the core runs");
    (out.parts.to_string(), out.findings.as_array().cloned().unwrap_or_default())
}

#[test]
fn the_document_is_made_without_the_file_and_a_finding_names_it_its_size_and_the_limit() {
    let dir = repository("small-limit");
    let size = fs::metadata(dir.join("65-3JN.usfm")).unwrap().len();
    let (parts, findings) = run(&dir, 200);
    assert!(parts.contains("Jude, a servant of Jesus Christ."), "the book within the limit is in the document");
    assert!(!parts.contains("beloved Gaius"), "the file above the limit was not read");
    let large: Vec<&Value> = findings.iter().filter(|f| f["code"] == "source_file_too_large").collect();
    assert_eq!(large.len(), 1, "one record for the file, though the repository was read for two books: {findings:?}");
    let f = large[0];
    assert_eq!((f["severity"].as_str(), f["lang"].as_str(), f["resource"].as_str(), f["repo"].as_str()), (Some("warning"), Some("en"), Some("ulb"), Some("https://example.invalid/en_ulb")));
    assert_eq!((f["file"].as_str(), f["bytes"].as_u64(), f["limit_bytes"].as_u64()), (Some("65-3JN.usfm"), Some(size), Some(200)));
    let message = f["message"].as_str().unwrap();
    for part in ["https://example.invalid/en_ulb", "65-3JN.usfm", &format!("({size} bytes)"), "(200 bytes)", "DOC_MAX_SOURCE_FILE_MIB", "was not read"] {
        assert!(message.contains(part), "{part}: {message}");
    }
    // the book whose file was not read is a book the repository does not have: the finding a missing book always had is still there
    assert!(findings.iter().any(|f| f["code"] == "usfm_not_found" && f["book"] == "3jn"), "{findings:?}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn within_the_limit_both_books_are_read_and_nothing_is_reported() {
    let dir = repository("default-limit");
    let (parts, findings) = run(&dir, doc_acquire::DEFAULT_MAX_FILE_BYTES);
    assert!(parts.contains("Jude, a servant of Jesus Christ.") && parts.contains("beloved Gaius"));
    assert!(!findings.iter().any(|f| f["code"] == "source_file_too_large" || f["code"] == "usfm_not_found"), "{findings:?}");
    let _ = fs::remove_dir_all(dir);
}

/// The core that runs as a child process opens the repositories itself: its input carries the limit, and an input written before the limit existed means the default.
#[test]
fn the_child_cores_input_carries_the_limit_and_an_input_without_it_means_the_default() {
    let old: CoreInput = serde_json::from_value(json!({"request": {}, "items": [], "structure": "proposed_look", "generate_docx": true})).unwrap();
    assert_eq!(old.max_source_file_bytes, doc_acquire::DEFAULT_MAX_FILE_BYTES);
    let set: CoreInput = serde_json::from_value(json!({"request": {}, "items": [], "structure": "proposed_look", "generate_docx": true, "max_source_file_bytes": 1048576})).unwrap();
    assert_eq!(set.max_source_file_bytes, 1_048_576);
    assert_eq!(serde_json::to_value(&set).unwrap()["max_source_file_bytes"], 1_048_576);
}
