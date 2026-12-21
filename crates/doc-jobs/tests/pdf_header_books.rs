#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The running header of a PDF names the book of the page, as the Word file of the same request does (F1 of the second review): a document of two books, or of one book in
//! two languages, used to carry the first book's name on every page. Tested here on the HTML and the stylesheet the PDF engine is given: each book section sets the header's
//! `book` string and the page reads it. What only a rendered PDF shows (which page carries which name) is checked in CI (`ci/pdf_look_check.py`, both engines).
//!
//! Both PDF routes: the PDF in the Word look (`look_body`, `doc-look`), which had the defect, and the PDF made from DOC's own HTML, which did not (its header template
//! reads the `h1.book-name` that opens each book): a guard holds that.

use std::collections::HashMap;
use std::sync::Arc;

use doc_jobs::core_stage::run_core_with_readers;
use doc_jobs::pipeline::{document_book_name, label_sets, look_body, RepoInfo};
use doc_l10n::Labeler;
use doc_lookup::reader::{MemRepo, RepoReader};
use serde_json::{json, Value};

fn marker(name: &str) -> String {
    format!("<div class=\"book-set\" data-book=\"{name}\"></div>")
}

fn look_document(parts: &Value, rtl: bool) -> String {
    let body = look_body(parts, rtl);
    doc_look::html::pdf_document_sized(&body, &document_book_name(parts, "fallback"), "t1", "t2", 2026, None, None, doc_look::css::GENERATED_PT, None, rtl)
}

/// The reviewer's case: Matthew, then Mark. The second book's name reaches the HTML, in an element that sets the header's string, placed where Mark begins.
#[test]
fn the_pdf_header_names_each_book_in_turn() {
    let parts = json!([
        {"content": "<h1 class=\"resource-title\">Bible</h1><p class=\"ulb-text\">a</p>", "is_rtl": false, "book_name": "Matthew"},
        {"content": "<p class=\"ulb-text\">a2</p>", "is_rtl": false, "book_name": "Matthew"},
        {"content": "<p class=\"ulb-text\">b</p>", "is_rtl": false, "book_name": "Mark"},
        {"content": "<p class=\"ulb-text\">b2</p>", "is_rtl": false},
        {"content": "<p class=\"ulb-text\">c</p>", "is_rtl": false, "book_name": "Luke & \"Acts\" <2>"},
    ]);
    let body = look_body(&parts, false);
    let want = format!(
        "<h1 class=\"resource-title\">Bible</h1><p class=\"ulb-text\">a</p><p class=\"ulb-text\">a2</p>{}<p class=\"ulb-text\">b</p><p class=\"ulb-text\">b2</p>{}<p class=\"ulb-text\">c</p>",
        marker("Mark"),
        marker("Luke &amp; &quot;Acts&quot; &lt;2&gt;")
    );
    assert_eq!(body, want, "one marker where the book changes; a part with no name stays with the book before it");
    let html = look_document(&parts, false);
    // the first book is the value the first body page is entered with: set on the front pages, which show no header
    assert!(html.contains("div.front { string-set: book \"Matthew\"; }"), "{html}");
    // each later book section sets the string, and the page reads the value it starts with: the book of the section in force at the top of the page, as in Word
    assert!(html.contains("div.book-set { string-set: book attr(data-book); }"), "{html}");
    assert!(html.contains("@top-left { content: string(book, start);"), "{html}");
    // nothing sets one name for the whole document any more
    assert!(!html.contains("body { string-set: book"), "{html}");
    assert_eq!(html.matches("class=\"book-set\"").count(), 2, "{html}");
}

/// One book in two languages: the header carries the book's name in the language of the part (`book_name` is the name in the part's own language).
#[test]
fn the_pdf_header_names_the_book_in_the_language_of_each_part() {
    let parts = json!([
        {"content": "<p class=\"ulb-text\">en 1</p>", "is_rtl": false, "book_name": "Luke"},
        {"content": "<p class=\"ulb-text\">fr 1</p>", "is_rtl": false, "book_name": "Luc"},
        {"content": "<p class=\"ulb-text\">en 2</p>", "is_rtl": false, "book_name": "Luke"},
        {"content": "<p class=\"ulb-text\">ar 2</p>", "is_rtl": true, "lang": "ar", "book_name": "لوقا"},
    ]);
    let body = look_body(&parts, false);
    let at = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle} is not in {body}"));
    assert!(!body.starts_with("<div class=\"book-set\""), "the first book is the document's: {body}");
    assert!(at(&marker("Luc")) < at("fr 1") && at("en 1") < at(&marker("Luc")), "{body}");
    assert!(at("fr 1") < at(&marker("Luke")) && at(&marker("Luke")) < at("en 2"), "{body}");
    // the marker stands before the part's own direction wrapper, not inside the text
    assert!(body.contains(&format!("{}<div class=\"rtl\" dir=\"rtl\" lang=\"ar\">", marker("لوقا"))), "{body}");
    assert_eq!(body.matches("class=\"book-set\"").count(), 3, "{body}");
    // a right-to-left document reads the same string at its start edge
    let rtl = look_document(&parts, true);
    assert!(rtl.contains("@top-right { content: string(book, start);"), "{rtl}");
    assert!(rtl.contains("div.front { string-set: book \"Luke\"; }"), "{rtl}");
}

/// A document of one book has no marker: its body is the parts, as it always was.
#[test]
fn a_document_of_one_book_has_the_body_it_had() {
    let parts = json!([
        {"content": "<h1 class=\"resource-title\">Bible</h1>", "is_rtl": false, "book_name": "Jude"},
        {"content": "<p class=\"ulb-text\">a</p>", "is_rtl": false, "book_name": "Jude"},
        {"content": "<p class=\"tw-text\">w</p>", "is_rtl": false},
    ]);
    assert_eq!(look_body(&parts, false), "<h1 class=\"resource-title\">Bible</h1><p class=\"ulb-text\">a</p><p class=\"tw-text\">w</p>");
}

fn usfm(code: &str, name: &str, text: &str) -> String {
    format!("\\id {code}\n\\h {name}\n\\toc1 {name}\n\\toc2 {name}\n\\mt {name}\n\\c 1\n\\p\n\\v 1 {text}\n")
}

/// The parts of a request for the English Bible text of Philemon and Jude, in the Word look (`look`) or in DOC's own HTML.
fn two_books(look: bool) -> Value {
    let mut infos: Vec<RepoInfo> = vec![];
    let mut readers: HashMap<String, Arc<dyn RepoReader>> = HashMap::new();
    let repo = MemRepo::new().with("58-PHM.usfm", &usfm("PHM", "Philemon", "Paul, a prisoner.")).with("66-JUD.usfm", &usfm("JUD", "Jude", "Jude, a servant."));
    // one entry for each requested resource (the two books are in one repository)
    for index in 0..2 {
        infos.push(RepoInfo { index, url: "https://example.invalid/en_ulb".into(), segment: "en_ulb".into(), resource_type: "ulb".into(), lang_name: "English".into(), localized_lang_name: "English".into(), direction: "ltr".into() });
    }
    readers.insert("en_ulb".into(), Arc::new(repo));
    let raw = json!({"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": [
        {"lang_code": "en", "resource_type": "ulb", "book_code": "phm"}, {"lang_code": "en", "resource_type": "ulb", "book_code": "jud"}]});
    let valid = doc_request::request::validate(&raw).unwrap();
    let labels = label_sets(&Labeler::shipped(), &valid);
    let out = if look { run_core_with_readers(&raw, &infos, &[], &readers, "proposed_look", true, false, &labels, None, true) } else { run_core_with_readers(&raw, &infos, &[], &readers, "as_built", false, true, &labels, None, true) };
    out.expect("the core runs").parts
}

/// The whole way for the Word look: the core's parts of a two-book request carry each book's name, and the PDF's HTML sets the second book's where its text begins.
#[test]
fn a_two_book_request_sets_the_second_books_name_before_its_text() {
    let parts = two_books(true);
    assert_eq!(document_book_name(&parts, "fallback"), "Philemon");
    let html = look_document(&parts, false);
    let at = |needle: &str| html.find(needle).unwrap_or_else(|| panic!("{needle} is not in {html}"));
    assert!(html.contains("div.front { string-set: book \"Philemon\"; }"), "{html}");
    assert_eq!(html.matches("class=\"book-set\"").count(), 1, "{html}");
    assert!(at("Paul, a prisoner.") < at(&marker("Jude")) && at(&marker("Jude")) < at("Jude, a servant."), "{html}");
}

/// The other route (`DOC_PDF_LOOK=doc`): the PDF made from DOC's own HTML. Its header is DOC's own design, the heading in force: the template takes the string from every
/// `.book-name` element, and each book opens with one that carries its name, followed by one for each resource. So a page of the second book does not carry the first book's
/// name (the defect of the Word look's PDF was never in this route); after a book's first page the header names the resource. Guard: so it was before this change.
#[test]
fn docs_own_html_names_each_book_for_the_header_of_its_pdf() {
    let template = std::fs::read_to_string(format!("{}/../../data/templates/html/header_enclosing.html", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let squeezed: String = template.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(squeezed.contains(".book-name { string-set: bookstring content(); }"), "the template no longer sets the header's book from .book-name");
    assert!(squeezed.contains("@top-center { content: string(bookstring);"), "the template no longer prints the header's book");
    let html = doc_jobs::html::compose_document(&two_books(false));
    let at = |needle: &str| html.find(needle).unwrap_or_else(|| panic!("{needle} is not in {html}"));
    assert!(at("<h1 class='book-name'>Philemon</h1>") < at("Paul, a prisoner."), "{html}");
    assert!(at("Paul, a prisoner.") < at("<h1 class='book-name'>Jude</h1>") && at("<h1 class='book-name'>Jude</h1>") < at("Jude, a servant."), "{html}");
}
