#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Every numbered list starts at 1 (U1 of the second review). Each `<ol>` has its own `w:num`; Word 2013 carries the count on from one `w:num` to the next when they
//! share a `w:abstractNum`, unless the `w:num` says where it starts (`w:lvlOverride` with `w:startOverride`). Seen in Word 2013 before this: the outline of Philemon was
//! numbered 1 to 3 and the outline of Jude, the next book of the document, 4 to 8. The test reads the numbering part that is written.

use doc_docx::{build_docx, Job};
use std::io::Read;

fn part(zip: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut xml = String::new();
    z.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn package(parts: &[&str]) -> (String, String) {
    let job = Job { book: "Philemon", title1: "One", title2: "Two", year: 2026, parts, books: &[], page_footer: None, generated_half_points: None, generated_on: None, label_lang: None, rtl: &[] };
    let (zip, _) = build_docx(&job).unwrap();
    (part(&zip, "word/document.xml"), part(&zip, "word/numbering.xml"))
}

/// The `w:numId` and `w:ilvl` of each numbered paragraph of the body, in order (the bullet lists use the ids of the base, below 20).
fn numbered_paragraphs(document: &str) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for p in document.split("<w:numPr>").skip(1) {
        let attr = |tag: &str| -> i64 {
            let at = p.find(&format!("<w:{tag} w:val=\"")).unwrap() + tag.len() + 11;
            p[at..at + p[at..].find('"').unwrap()].parse().unwrap()
        };
        let (ilvl, num) = (attr("ilvl"), attr("numId"));
        if num >= 20 {
            out.push((num, ilvl));
        }
    }
    out
}

/// The `w:num` element of an id, whole.
fn num_element(numbering: &str, id: i64) -> String {
    let open = format!("<w:num w:numId=\"{id}\">");
    let at = numbering.find(&open).unwrap_or_else(|| panic!("no w:num {id} in {numbering}"));
    let end = at + numbering[at..].find("</w:num>").unwrap() + "</w:num>".len();
    numbering[at..end].to_string()
}

/// Every numbered paragraph points at a `w:num` that says its level starts at 1, and each of the document's `lists` (`<ol>`) has such a `w:num` of its own (20, 21, ...).
fn assert_each_list_starts_at_one(document: &str, numbering: &str, lists: i64) {
    let paragraphs = numbered_paragraphs(document);
    let over = |ilvl: i64| format!("<w:lvlOverride w:ilvl=\"{ilvl}\"><w:startOverride w:val=\"1\"/></w:lvlOverride>");
    for (id, ilvl) in &paragraphs {
        assert!((20..20 + lists).contains(id), "a numbered paragraph points at w:num {id}, which is no list of the document: {paragraphs:?}");
        let num = num_element(numbering, *id);
        assert!(num.contains(&over(*ilvl)), "w:num {id} does not say that level {ilvl} starts at 1: {num}");
    }
    for id in 20..20 + lists {
        let num = num_element(numbering, id);
        assert!(num.contains(&over(0)), "w:num {id} does not say that its level starts at 1: {num}");
        // the schema's order: the abstract definition, then the overrides
        assert!(num.find("<w:abstractNumId").unwrap() < num.find("<w:lvlOverride").unwrap(), "{num}");
        assert_eq!(numbering.matches(&format!("<w:num w:numId=\"{id}\">")).count(), 1, "{numbering}");
    }
    assert!(!numbering.contains(&format!("<w:num w:numId=\"{}\">", 20 + lists)), "a w:num no list asked for: {numbering}");
}

/// The case seen in Word: the outline of one book, then the outline of the next.
#[test]
fn the_second_numbered_list_of_a_document_starts_at_one() {
    let philemon = "<h2>Outline of Philemon</h2><ol><li>Paul greets Philemon</li><li>Paul makes requests</li><li>Conclusion</li></ol>";
    let jude = "<h2>Outline of Jude</h2><ol><li>Introduction</li><li>Warning</li><li>Old Testament examples</li><li>Proper response</li><li>Praises to God</li></ol>";
    let (document, numbering) = package(&[philemon, jude]);
    // three paragraphs under the first list's `w:num`, five under the second's
    assert_eq!(numbered_paragraphs(&document), vec![(20, 0), (20, 0), (20, 0), (21, 0), (21, 0), (21, 0), (21, 0), (21, 0)], "{document}");
    assert_each_list_starts_at_one(&document, &numbering, 2);
}

/// Two lists in one part, and a list inside a list: each `<ol>` has a `w:num` of its own that starts at 1 at the level its paragraphs are written at (every list
/// paragraph is written at level 0). Which `w:num` the paragraphs of a list inside a list point at is not this test's subject.
#[test]
fn a_list_in_the_same_part_and_a_list_inside_a_list_start_at_one() {
    let (document, numbering) = package(&["<ol><li>a</li><li>b</li></ol><p>between</p><ol><li>c</li></ol><ol><li>outer<ol><li>inner one</li><li>inner two</li></ol></li></ol>"]);
    assert_each_list_starts_at_one(&document, &numbering, 4);
}

/// A document with no numbered list has no `w:num` added, and the bullet lists are what they were.
#[test]
fn a_document_without_a_numbered_list_adds_no_list_instance() {
    let (document, numbering) = package(&["<ul><li>a</li><li>b</li></ul>"]);
    assert!(numbered_paragraphs(&document).is_empty(), "{document}");
    assert!(!numbering.contains("w:startOverride"), "{numbering}");
    assert!(!numbering.contains("<w:num w:numId=\"20\">"), "{numbering}");
}
