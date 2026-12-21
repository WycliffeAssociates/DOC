#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A block that is not closed is written with its text (DOCX-7 of the review): `<p>Hello` at the end of a part, `<h2>Title</h3><p>x</p>` (the end tag is for another block),
//! a `<p>` inside a `<p>`, an unclosed `<li>`. The text is the source's; the writer used to drop the open block's text without a word. A well-formed part is written as before.

use doc_docx::{build_docx, Job};
use std::io::Read;

fn document_xml(parts: &[&str]) -> String {
    let job = Job { book: "Jude", title1: "One", title2: "Two", year: 2026, parts, books: &[], page_footer: None, generated_half_points: None, generated_on: None, label_lang: None, rtl: &[] };
    let (zip, _) = build_docx(&job).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn has_text(xml: &str, text: &str) -> bool {
    xml.contains(&format!(">{text}</w:t>"))
}

#[test]
fn a_paragraph_the_part_ends_inside_keeps_its_text() {
    let xml = document_xml(&["<p>First</p>", "<p>Hello"]);
    assert!(has_text(&xml, "First") && has_text(&xml, "Hello"), "{xml}");
}

#[test]
fn a_heading_closed_by_the_wrong_end_tag_keeps_its_text() {
    let xml = document_xml(&["<h2>Title</h3><p>x</p>"]);
    assert!(has_text(&xml, "Title") && has_text(&xml, "x"), "{xml}");
    assert_eq!(xml.matches("w:pStyle w:val=\"Heading2\"").count(), 1, "{xml}");
}

#[test]
fn a_paragraph_inside_a_paragraph_and_an_unclosed_list_item_keep_their_text() {
    let xml = document_xml(&["<p>one<p>two</p><ul><li>a<li>b</li></ul>"]);
    for t in ["one", "two", "a", "b"] {
        assert!(has_text(&xml, t), "{t}: {xml}");
    }
}

#[test]
fn a_well_formed_part_is_written_as_before() {
    let xml = document_xml(&["<h2>Title</h2><p>x</p><ul><li>a</li></ul>"]);
    assert_eq!(xml.matches("w:pStyle w:val=\"Heading2\"").count(), 1);
    for t in ["Title", "x", "a"] {
        assert!(has_text(&xml, t), "{t}: {xml}");
    }
}
