#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! What the Word writer does with an `<img>` that a note's markdown made (`![concept](ADDRESS)`): it is not embedded, not linked and not read as text; the words around it are
//! written as they are. (The Python platform's `html4docx` fetched the picture and embedded it; the Rust writer has no picture support beyond its own two logos.) This pins that
//! so a change shows.

use doc_docx::{build_docx, Job};
use std::io::Read;

fn build(parts: &[&str]) -> (String, Vec<String>, Vec<String>) {
    let job = Job { book: "Jude", title1: "One", title2: "Two", year: 2026, parts, books: &[], page_footer: None, generated_half_points: None, generated_on: None, label_lang: None, rtl: &[] };
    let (zip, built) = build_docx(&job).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let names = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
    (xml, built.warnings, names)
}

#[test]
fn a_note_image_is_not_embedded_linked_or_written_as_text() {
    let base = build(&["<p>before after</p>"]);
    let (xml, warnings, names) = build(&["<p>before <img src=\"https://h.example/concept.png\" alt=\"concept\" /> after</p>", "<p><img src=\"/etc/hostname\" alt=\"local\" /></p>"]);
    assert!(xml.contains("before") && xml.contains("after"), "{xml}");
    for gone in ["h.example", "concept.png", "/etc/hostname", "alt="] {
        assert!(!xml.contains(gone), "{gone} is in the Word body");
    }
    // the same media and relationship parts as a document with no image: the two logos only
    assert_eq!(names, base.2, "{names:?}");
    assert_eq!(xml.matches("<w:drawing>").count(), base.0.matches("<w:drawing>").count());
    let _ = warnings;
}
