#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The guard on the chapter text reaches the findings of a document (`doc_jobs::chapter_text`): a request in a chapter layout made in the Word look carries one quiet
//! finding for a book with a chapter whose printed letters are not the letters of the source's verses, and none for a book the look prints in full. A verse layout and
//! DOC's own HTML are not checked. The case is the caption of a picture (`\fig`): the look prints its words in the text of the verse and the list of verses does not have
//! them. Matthew 10:36 of the English ULB, on the line of a `\b` marker, is in the same chapters: the look prints it, and it is no cause of a finding.

use std::collections::HashMap;
use std::sync::Arc;

use doc_jobs::core_stage::run_core_with_readers;
use doc_jobs::pipeline::{label_sets, RepoInfo};
use doc_l10n::Labeler;
use doc_lookup::reader::{MemRepo, RepoReader};
use serde_json::{json, Value};

const MATTHEW: &str = "\\id MAT\n\\h Matthew\n\\toc1 Matthew\n\\toc2 Matthew\n\\mt Matthew\n\\c 1\n\\p\n\\v 1 The book of the genealogy.\n\\c 10\n\\q\n\\v 35 and a daughter-in-law against her mother-in-law.\n\\b\n\\v 36 A man's enemies will be those of his own household.\n\n\\s5\n\\v 37 He who loves father or mother more than me is not worthy of me.\n\\c 11\n\\p\n\\v 1 When Jesus had finished \\fig The caption of a picture|src=\"a.png\"\\fig* instructing.\n\\c 12\n\\q\n\\v 1 At that time\n\\b\n\\v 2 Jesus went.\n";
const JUDE: &str = "\\id JUD\n\\h Jude\n\\toc1 Jude\n\\toc2 Jude\n\\mt Jude\n\\c 1\n\\p\n\\v 1 Jude, a servant.\n\\s5\n\\v 2 May mercy be yours.\n";

/// The findings of a request for the English Bible text of Matthew and Jude: `strategy` is the layout, `look` the Word look (else DOC's own HTML).
fn findings(strategy: &str, look: bool) -> Vec<Value> {
    let mut infos: Vec<RepoInfo> = vec![];
    let mut readers: HashMap<String, Arc<dyn RepoReader>> = HashMap::new();
    let repo = MemRepo::new().with("41-MAT.usfm", MATTHEW).with("66-JUD.usfm", JUDE);
    // Matthew is asked for twice over (two requests read the same book): the finding is said once
    for index in 0..3 {
        infos.push(RepoInfo { index, url: "https://example.invalid/en_ulb".into(), segment: "en_ulb".into(), resource_type: "ulb".into(), lang_name: "English".into(), localized_lang_name: "English".into(), direction: "ltr".into() });
    }
    readers.insert("en_ulb".into(), Arc::new(repo));
    let raw = json!({"assembly_strategy_kind": strategy, "document_request_source": "ui", "resource_requests": [
        {"lang_code": "en", "resource_type": "ulb", "book_code": "mat"}, {"lang_code": "en", "resource_type": "ulb", "book_code": "jud"}, {"lang_code": "en", "resource_type": "ulb", "book_code": "mat"}]});
    let valid = doc_request::request::validate(&raw).unwrap();
    let labels = label_sets(&Labeler::shipped(), &valid);
    let out = if look { run_core_with_readers(&raw, &infos, &[], &readers, "proposed_look", true, false, &labels, None, true) } else { run_core_with_readers(&raw, &infos, &[], &readers, "as_built", false, true, &labels, None, true) };
    doc_jobs::chapter_text::of(&out.expect("the core runs").findings)
}

#[test]
fn a_chapter_layout_in_the_word_look_says_which_chapters_of_a_book_do_not_print_the_sources_letters() {
    for strategy in ["lbo", "blo"] {
        let found = findings(strategy, true);
        assert_eq!(found.len(), 1, "{strategy}: one finding for Matthew, none for Jude, however many requests read the book: {found:?}");
        let f = &found[0];
        assert_eq!((f["code"].as_str(), f["severity"].as_str(), f["lang"].as_str(), f["resource"].as_str(), f["book"].as_str()), (Some("chapter_text_differs"), Some("info"), Some("en"), Some("ulb"), Some("mat")));
        assert_eq!((&f["chapters"], f["count"].as_u64(), f["repo"].as_str()), (&json!([11]), Some(1), Some("https://example.invalid/en_ulb")));
        assert!(f.get("origin").is_none(), "{f}");
        let message = f["message"].as_str().unwrap();
        assert!(message.contains("mat") && message.contains("chapter(s) 11") && message.contains("may be missing from the document or added to it"), "{message}");
    }
}

#[test]
fn a_verse_layout_and_docs_own_html_are_not_checked() {
    for strategy in ["lvo", "bvo"] {
        assert_eq!(findings(strategy, true), Vec::<Value>::new(), "{strategy}: a verse layout prints the list of verses");
    }
    assert_eq!(findings("lbo", false), Vec::<Value>::new(), "DOC's own HTML is not the Word look");
}
