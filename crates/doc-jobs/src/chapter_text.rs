//! The chapter text of the Word look is checked against the source's verses: the finding `chapter_text_differs`.
//!
//! In a chapter layout the Word file and the PDF made in its look print each chapter as paragraphs (`doc_canon::look`). For every chapter the letters and digits of
//! those paragraphs are compared, in order, with the letters and digits of the chapter's list of verses, of the text before its first verse and of its heading lines
//! (`doc_canon::chapter_text`; white space and punctuation are not compared). A chapter in which they differ is a chapter where source text may be missing from the
//! document or added to it.
//!
//! * One finding per book (language, resource type, book), with the chapters: the first [`MAX_CHAPTERS_TOLD`] by number, and how many there are in all.
//! * Info, no `origin`: it is about the document, not about a defect of the source. The findings do not block, and the document is not changed by this.
//! * A verse layout prints the list of verses itself, and DOC's own HTML is not the Word look: neither is checked here.

use doc_request::request::Strategy;
use serde_json::{json, Value};

pub const CODE: &str = "chapter_text_differs";

/// The most chapters the finding names; the rest are counted.
pub const MAX_CHAPTERS_TOLD: usize = 10;

/// The layouts that print a chapter as the look's paragraphs: language and book order, book and language order. The two verse layouts print the list of verses.
pub fn is_chapter_layout(strategy: Strategy) -> bool {
    matches!(strategy, Strategy::Lbo | Strategy::Blo)
}

/// The chapters of `model` whose text in the look (`contents`, the look's HTML of each chapter in the order of the model) is not the text of the source.
pub fn chapters_that_differ<'a>(model: &doc_canon::usfm::UsfmModel, contents: impl Iterator<Item = &'a str>) -> Vec<u32> {
    model.chapters.iter().zip(contents).filter(|(c, html)| doc_canon::chapter_text::differs(c, html)).map(|(c, _)| c.number).collect()
}

/// The finding for one book: `None` when no chapter differs.
pub fn finding(lang: &str, resource: &str, repo: &str, book: &str, chapters: &[u32]) -> Option<Value> {
    if chapters.is_empty() {
        return None;
    }
    let told: Vec<u32> = chapters.iter().copied().take(MAX_CHAPTERS_TOLD).collect();
    let mut list = told.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    if chapters.len() > told.len() {
        list = doc_l10n::fmt("finding_chapter_text_differs_more", &[("chapters", list.as_str().into()), ("count", (chapters.len() - told.len()).to_string().as_str().into())]);
    }
    let message = doc_l10n::fmt("finding_chapter_text_differs", &[("book", book.into()), ("lang", lang.into()), ("resource", resource.into()), ("chapters", list.as_str().into())]);
    Some(json!({
        "code": "chapter_text_differs", "severity": "info", "lang": lang, "resource": resource, "repo": repo, "book": book,
        "count": chapters.len(), "chapters": told, "message": message, "detail": message,
    }))
}

/// The findings of this module out of a findings list (the look's PDF reads them from the core's findings).
pub fn of(findings: &Value) -> Vec<Value> {
    findings.as_array().map(|list| list.iter().filter(|f| f["code"] == CODE).cloned().collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_with_no_chapter_that_differs_has_no_finding() {
        assert_eq!(finding("en", "ulb", "https://content.example.org/o/en_ulb", "jud", &[]), None);
    }

    #[test]
    fn one_finding_names_the_book_and_its_chapters() {
        let f = finding("en", "ulb", "https://content.example.org/o/en_ulb", "psa", &[3, 119]).unwrap();
        assert_eq!((f["code"].as_str(), f["severity"].as_str(), f["book"].as_str(), f["lang"].as_str(), f["resource"].as_str()), (Some("chapter_text_differs"), Some("info"), Some("psa"), Some("en"), Some("ulb")));
        assert_eq!((f["count"].as_u64(), &f["chapters"]), (Some(2), &json!([3, 119])));
        assert!(f.get("origin").is_none(), "about the document, not a defect of the source: {f}");
        let message = f["message"].as_str().unwrap();
        assert!(message.contains("psa") && message.contains("3, 119") && message.contains("may be missing from") && message.contains("added to"), "{message}");
        assert_eq!(f["message"], f["detail"]);
    }

    #[test]
    fn the_list_of_chapters_is_bounded() {
        let chapters: Vec<u32> = (1..=150).collect();
        let f = finding("en", "ulb", "", "psa", &chapters).unwrap();
        assert_eq!(f["chapters"].as_array().map(Vec::len), Some(MAX_CHAPTERS_TOLD));
        assert_eq!(f["count"].as_u64(), Some(150));
        let message = f["message"].as_str().unwrap();
        assert!(message.contains("1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 140 more"), "{message}");
        assert!(message.len() < 400, "{message}");
    }

    #[test]
    fn the_chapters_that_differ_are_found_by_number() {
        let model = doc_canon::usfm::parse_book("\\id JUD\n\\c 1\n\\p\n\\v 1 One.\n\\c 2\n\\p\n\\v 1 Two words.\n\\c 3\n\\p\n\\v 1 Three.\n");
        let opts = doc_canon::look::UlbOptions::default();
        let mut contents: Vec<String> = model.chapters.iter().map(|c| doc_canon::look::ulb_chapter_html(c, &opts)).collect();
        assert_eq!(chapters_that_differ(&model, contents.iter().map(String::as_str)), Vec::<u32>::new());
        contents[1] = contents[1].replace(" words", "");
        assert_eq!(chapters_that_differ(&model, contents.iter().map(String::as_str)), vec![2]);
    }

    #[test]
    fn only_the_chapter_layouts_are_checked() {
        assert!(is_chapter_layout(Strategy::Lbo) && is_chapter_layout(Strategy::Blo));
        assert!(!is_chapter_layout(Strategy::Lvo) && !is_chapter_layout(Strategy::Bvo) && !is_chapter_layout(Strategy::Stet));
    }

    #[test]
    fn the_findings_of_the_guard_are_read_out_of_a_list() {
        let own = finding("en", "ulb", "", "jud", &[1]).unwrap();
        let list = json!([{"code": "verse_missing"}, own.clone()]);
        assert_eq!(of(&list), vec![own]);
    }
}
