//! The note for a document that read a language's Bible from another resource than the one first chosen for it: the finding `resource_fell_back` (one function for STET and
//! Passages, the two products that choose a Bible resource by themselves; DOC's own generator reads the type the person picked and never swaps it, so it has no use for it).
//!
//! Passages and STET start with DOC's choice for a language (the language's preferred type, else the first ULB-like type, else the first USFM type: `doc_lookup::usfm_candidates`).
//! When that type has no verse text at all for the books the document needs (Gujarati's Unlocked Literal Bible exists for Exodus and Nehemiah only), they read the next type
//! the language offers that has text (Regular). The text is then right, but the person got a different resource than the first choice, and nothing said so but the finding
//! `resource_type_chosen` ("verse text is read from the reg resource: the next type ..."), which does not name what was passed over. This finding does, in plain words:
//! which resource was asked for, which was used, for which language and which books (a few books, then how many more).
//!
//! * Info, no `origin` (a plain finding, not about the source text). One per language, only when the type really changed; a language read from its first choice raises nothing.
//! * `asked` and `used` are resource type codes; the names in the sentence come from the resource-type name catalog (`doc_l10n::resource_type_name`), never from the message text.
//! * **File only.** The findings file carries it; the page does not show it (decision of 2026-12-14): STET and Passages offer no resource type to choose, so "a different Bible
//!   text was used" answers nothing the person asked. The page leaves it out through the kit's `HIDDEN_CODES` (`frontend-kit/src/findings.ts`), so it is not counted, listed or
//!   badged, and a document with only this finding looks clean; the summary the API serves still carries it. The document does not either: Passages and STET write a line into
//!   the document only for a language with no verse text at all (`no_verse_text_notice`), and the other Bible-text findings (`resource_type_chosen`, the verse numbering) are in
//!   the file only. See `docs/RESOURCE-FALLBACK.md`.

use serde_json::{json, Value};

/// How many books the sentence names; the rest are counted.
pub const MAX_BOOKS_NAMED: usize = 3;

/// The English name of a book code (`luk` is `Luke`), the code itself when it is not one of the 66.
fn book_name(code: &str) -> String {
    doc_model::model::BookCode::parse(code).map_or_else(|| code.to_string(), |b| b.english_name().to_string())
}

fn resource_name(code: &str) -> String {
    doc_l10n::resource_type_name(code).map_or_else(|| code.to_string(), str::to_string)
}

/// `Luke, Exodus, Nehemiah and 2 more`: the first [`MAX_BOOKS_NAMED`] distinct books in the order given, then how many more there are.
pub fn books_phrase(books: &[String]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for b in books {
        if !seen.contains(&b.as_str()) {
            seen.push(b);
        }
    }
    let named: Vec<String> = seen.iter().take(MAX_BOOKS_NAMED).map(|b| book_name(b)).collect();
    let examples = named.join(", ");
    if seen.len() > MAX_BOOKS_NAMED {
        doc_l10n::fmt("finding_resource_fell_back_more", &[("examples", examples.as_str().into()), ("count", (seen.len() - MAX_BOOKS_NAMED).to_string().as_str().into())])
    } else {
        examples
    }
}

/// The finding for `lang` that read `books` from the `used` resource type because the `asked` one has no verse text for them (type codes). `None` when the two are the same type
/// (nothing fell back) or when either is empty (no Bible type at all: another finding says so).
pub fn finding(lang: &str, asked: &str, used: &str, books: &[String]) -> Option<Value> {
    if asked.is_empty() || used.is_empty() || asked == used {
        return None;
    }
    let message = doc_l10n::fmt(
        "finding_resource_fell_back",
        &[("lang", lang.into()), ("asked", resource_name(asked).as_str().into()), ("used", resource_name(used).as_str().into()), ("books", books_phrase(books).as_str().into())],
    );
    Some(json!({"code": "resource_fell_back", "severity": "info", "lang": lang, "resource": used, "asked": asked, "used": used, "message": message}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn the_sentence_names_both_resources_the_language_and_a_few_books_then_a_count() {
        let f = finding("gu", "ulb", "reg", &s(&["luk", "exo", "neh", "mat", "jhn"])).unwrap();
        assert_eq!((f["code"].as_str(), f["severity"].as_str(), f["lang"].as_str(), f["asked"].as_str(), f["used"].as_str()), (Some("resource_fell_back"), Some("info"), Some("gu"), Some("ulb"), Some("reg")));
        assert!(f.get("origin").is_none(), "a plain finding, not one about the source text");
        let m = f["message"].as_str().unwrap();
        assert!(m.contains("gu") && m.contains("Unlocked Literal Bible") && m.contains("Regular"), "{m}");
        assert!(m.contains("Luke, Exodus, Nehemiah and 2 more"), "{m}");
    }

    #[test]
    fn few_books_have_no_count_and_a_repeated_book_is_named_once() {
        assert_eq!(books_phrase(&s(&["luk"])), "Luke");
        assert_eq!(books_phrase(&s(&["luk", "exo", "luk", "exo"])), "Luke, Exodus");
        assert_eq!(books_phrase(&s(&["luk", "exo", "neh"])), "Luke, Exodus, Nehemiah");
        assert_eq!(books_phrase(&s(&["gen", "exo", "lev", "num"])), "Genesis, Exodus, Leviticus and 1 more");
    }

    #[test]
    fn a_language_read_from_its_first_choice_raises_nothing() {
        assert!(finding("hi", "ulb", "ulb", &s(&["luk"])).is_none());
        assert!(finding("zh", "", "", &s(&["luk"])).is_none());
        assert!(finding("zh", "ulb", "", &s(&["luk"])).is_none());
    }

    #[test]
    fn the_names_come_from_the_resource_type_catalog() {
        let f = finding("fr", "f10", "ulb", &s(&["mat"])).unwrap();
        let m = f["message"].as_str().unwrap();
        assert!(m.contains(doc_l10n::resource_type_name("f10").unwrap()) && m.contains(doc_l10n::resource_type_name("ulb").unwrap()), "{m}");
        // a code the catalog has no name for is shown as the code
        assert!(finding("xx", "udb", "reg", &s(&["mat"])).unwrap()["message"].as_str().unwrap().contains("udb"));
    }
}
