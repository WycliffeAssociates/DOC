#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A Word file must open: no part of it may hold a character XML 1.0 does not allow (#x9, #xA, #xD, #x20-#xD7FF, #xE000-#xFFFD, #x10000-#x10FFFF). A Russian Translation Notes file with a
//! form feed in it made a Luke document Word refused ("illegal XML character", data/doc-rs-docx-illegal-xml-char/report.md). The writer leaves such a character out (it does not
//! replace it: a control character has no glyph, and a replacement character would print a mark inside the translation) and says so in its warnings; a text with none is written byte for byte as before.

use doc_docx::package::{is_xml_char, read_parts, without_non_xml_chars};
use doc_docx::{build_docx, Built, Job};

fn build(book: &str, title1: &str, parts: &[&str]) -> (Vec<(String, Vec<u8>)>, Built) {
    let (zip, built) = build_docx(&Job { book, title1, title2: "Two", year: 2026, parts, books: &[], page_footer: None, generated_half_points: None, generated_on: None, label_lang: None, rtl: &[] }).unwrap();
    (read_parts(&zip).unwrap(), built)
}

fn xml_parts(parts: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
    parts.iter().filter(|(n, _)| n.ends_with(".xml") || n.ends_with(".rels")).map(|(n, d)| (n.as_str(), d.as_slice())).collect()
}

fn assert_only_xml_chars(parts: &[(String, Vec<u8>)]) {
    let xml = xml_parts(parts);
    assert!(xml.len() > 5, "the package has its XML parts");
    for (name, data) in xml {
        let text = std::str::from_utf8(data).unwrap_or_else(|e| panic!("{name} is not UTF-8: {e}"));
        if let Some((at, c)) = text.char_indices().find(|(_, c)| !is_xml_char(*c)) {
            panic!("{name} holds U+{:04X} at byte {at}: {:?}", c as u32, &text[at.saturating_sub(40)..at]);
        }
    }
}

const CONTROLS: &str = "a\u{0}b\u{1}c\u{8}d\u{b}e\u{c}f\u{e}g\u{1f}h\u{fffe}i\u{ffff}j";

#[test]
fn a_form_feed_between_two_lines_of_a_note_is_left_out_and_the_file_has_only_xml_characters() {
    // the shape of the real note (ru Translation Notes, Luke 1:3): a line, a line feed, a form feed, then a heading line
    let part = "<h2 class=\"tn-verse-ref\" id=\"ru-042-ch-001-v-003\">Luke 1:3</h2><h4 class=\"tn-note\">x</h4><p class=\"indented\">for you.\n\u{c}# After the research\nOr \"after the detailed research\".</p>";
    let (parts, built) = build("Luke", "One", &[part]);
    assert_only_xml_chars(&parts);
    let doc = String::from_utf8(parts.iter().find(|(n, _)| n == "word/document.xml").unwrap().1.clone()).unwrap();
    assert!(doc.contains("for you.") && doc.contains("# After the research"), "the words around the form feed are all there");
    // the text the file has is the text of the same note without the form feed, and nothing else changed
    let clean = part.replace('\u{c}', "");
    let (again, _) = build("Luke", "One", &[clean.as_str()]);
    assert_eq!(parts, again, "the file is the one the note without the character gives, part by part");
    assert!(built.warnings.iter().any(|w| w.starts_with("word/document.xml:") && w.contains("U+000C x1")), "said once: {:?}", built.warnings);
}

#[test]
fn every_character_xml_does_not_allow_is_left_out_of_text_names_links_and_titles() {
    let body = format!("<h1 class=\"resource-title\">T{CONTROLS}</h1><p>text {CONTROLS} end</p><p><a href=\"https://example.org/a{CONTROLS}b\">link {CONTROLS}</a></p>");
    let (parts, built) = build(&format!("Luk{CONTROLS}e"), &format!("Title{CONTROLS}"), &[body.as_str()]);
    assert_only_xml_chars(&parts);
    let doc = String::from_utf8(parts.iter().find(|(n, _)| n == "word/document.xml").unwrap().1.clone()).unwrap();
    assert!(doc.contains("text abcdefghij end"), "each of them is gone and nothing else of the text is");
    let rels = String::from_utf8(parts.iter().find(|(n, _)| n == "word/_rels/document.xml.rels").unwrap().1.clone()).unwrap();
    assert!(rels.contains("https://example.org/aabcdefghijb"), "the link target is clean: {rels}");
    assert!(built.warnings.iter().any(|w| w.contains("U+FFFE") && w.contains("U+FFFF") && w.contains("U+0000")), "{:?}", built.warnings);
}

#[test]
fn a_character_reference_to_a_character_xml_does_not_allow_does_not_get_into_the_file() {
    // read as Python's html.unescape reads them: `&#xFFFE;` and `&#1;` are dropped, `&#0;` and `&#xD800;` (a lone surrogate) are the replacement character (which XML allows); `&#12;` (a form feed)
    // is not in that list, so it is the text's own character and the package writer leaves it out
    let part = "<p>a&#12;b&#xFFFE;c&#0;d&#xD800;e&#1;f&#x1F600;g</p>";
    let (parts, built) = build("Luke", "One", &[part]);
    assert_only_xml_chars(&parts);
    let doc = String::from_utf8(parts.iter().find(|(n, _)| n == "word/document.xml").unwrap().1.clone()).unwrap();
    assert!(doc.contains("abc\u{fffd}d\u{fffd}ef\u{1f600}g"), "{doc}");
    assert!(built.warnings.iter().any(|w| w.contains("U+000C x1")), "{:?}", built.warnings);
}

#[test]
fn a_text_with_no_such_character_is_written_exactly_as_before() {
    let part = "<h1 class=\"resource-title\">Luke</h1><p>Plain text, with tab\there, and \u{a0}nbsp, \u{85} next line, \u{fdd0}, \u{10ffff}, 😀, и हिन्दी. &amp; &lt;</p>";
    let (parts, built) = build("Luke", "One", &[part]);
    assert_only_xml_chars(&parts);
    assert!(built.warnings.iter().all(|w| !w.contains("XML 1.0")), "{:?}", built.warnings);
    let (borrowed, left_out) = without_non_xml_chars(part);
    assert!(matches!(borrowed, std::borrow::Cow::Borrowed(_)) && left_out.is_empty());
}

#[test]
fn the_set_is_the_one_xml_one_point_zero_gives() {
    for cp in 0u32..=0x10ffff {
        let Some(c) = char::from_u32(cp) else { continue };
        let allowed = matches!(cp, 0x9 | 0xa | 0xd | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff);
        assert_eq!(is_xml_char(c), allowed, "U+{cp:04X}");
    }
}
