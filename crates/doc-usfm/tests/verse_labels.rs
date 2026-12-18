#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The label of a verse in DOC's documents is the label as the source wrote it (LKP-8): a segment letter (`\v 5a`), a bridge with one (`\v 6-7a`) and a list (`\v 8,9`) are
//! designators, and none of their characters is text of the verse. A word written straight after the number with no space (`\v 14Deka`) is not a designator: it is the first
//! word of the verse and stays in the text, as before (the finding `verse-number-glued` says so). STET and Passages read the verse by its number (`label_doc`) and print
//! `label`; those fields do not change.

use doc_usfm::notes::{chapter_html_doc, chapter_verses, NoteIds, Shape};
use doc_usfm::usfm::{chapter_html_plain, parse_book};

const SRC: &str = "\\id GEN\n\\c 1\n\\p\n\\v 5a In the beginning\n\\v 5b God created\n\\v 6-7a a bridge\n\\v 8,9 a list\n\\v 10 plain\n\\v 14Deka glued\n";

#[test]
fn a_segment_letter_is_printed_in_the_label_and_not_in_the_text() {
    let model = parse_book(SRC);
    let c = &model.chapters[0];
    for shape in [Shape::Doc, Shape::Look] {
        let rows = chapter_verses(c, &NoteIds::default(), shape);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["5a", "5b", "6-7a", "8,9", "10", "14"], "{shape:?}");
        let texts: Vec<&str> = rows.iter().map(|r| r.html.trim_start_matches("<span class=\"verse\">\n").trim_end_matches("\n</span>")).collect();
        assert_eq!(texts, ["In the beginning", "God created", "a bridge", "a list", "plain", "Deka glued"], "{shape:?}");
    }
}

#[test]
fn docs_own_html_has_the_label_as_written() {
    let model = parse_book(SRC);
    let c = &model.chapters[0];
    for html in [chapter_html_doc(c, &NoteIds::default()), chapter_html_plain(c.number, &c.verses, c.has_p)] {
        assert!(html.contains("<sup class=\"versemarker\">5a</sup>In the beginning\n"), "{html}");
        assert!(html.contains("<sup class=\"versemarker\">5b</sup>God created\n"), "{html}");
        assert!(html.contains("<sup class=\"versemarker\">6-7a</sup>a bridge\n"), "{html}");
        assert!(html.contains("<sup class=\"versemarker\">8,9</sup>a list\n"), "{html}");
        // a word glued to the number is text, as it was
        assert!(html.contains("<sup class=\"versemarker\">14</sup>Deka glued\n"), "{html}");
    }
}

/// The same for a verse with a footnote (the verse is then cut at its caller, another code path).
#[test]
fn a_segment_letter_of_a_verse_with_a_note_is_in_the_label() {
    let model = parse_book("\\id GEN\n\\c 1\n\\p\n\\v 5a In the beginning\\f + \\fr 1:5 \\ft Or at first\\f* God created\n\\v 5b the heavens\n");
    let c = &model.chapters[0];
    let rows = chapter_verses(c, &NoteIds::default(), Shape::Look);
    assert_eq!(rows[0].label, "5a");
    // the caller stands where the note stood, with no space before it: the source has none
    assert!(rows[0].html.starts_with("<span class=\"verse\">\nIn the beginning<sup class=\"doc-note-caller\""), "{}", rows[0].html);
    let html = chapter_html_doc(c, &NoteIds::default());
    assert!(html.contains("<sup class=\"versemarker\">5a</sup>In the beginning<sup class=\"caller\""), "{html}");
}

/// What STET and Passages read is as it was: the verse is found by its number, the label as written is kept beside it, and the designator's remainder leads `text_doc`.
#[test]
fn the_fields_stet_and_passages_read_do_not_change() {
    let model = parse_book(SRC);
    let v: Vec<(&str, &str, &str, &str, bool)> = model.chapters[0].verses.iter().map(|v| (v.label.as_str(), v.label_doc.as_str(), v.text.as_str(), v.text_doc.as_str(), v.glued)).collect();
    assert_eq!(v[0], ("5a", "5", "In the beginning", "a In the beginning", true));
    assert_eq!(v[2], ("6-7a", "6-7", "a bridge", "a a bridge", true));
    assert_eq!(v[3], ("8,9", "8", "a list", ",9 a list", true));
    assert_eq!(v[4], ("10", "10", "plain", "plain", false));
    assert_eq!(v[5], ("14Deka", "14", "glued", "Deka glued", true));
}

/// A bridge written with an en dash or an em dash (`\v 3–4`): the label is printed as written and the second number is not text of the verse, in DOC's own HTML and in the
/// rows of a verse layout, in both shapes.
#[test]
fn a_bridge_written_with_a_dash_is_printed_as_its_label_and_its_text() {
    for dash in ['\u{2013}', '\u{2014}'] {
        let source = format!("\\id GEN\n\\c 1\n\\p\n\\v 1 one\n\\v 2 two\n\\v 3{dash}4 three and four\n\\v 5 five\n");
        let model = doc_usfm::usfm::parse_book(&source);
        let c = &model.chapters[0];
        let label = format!("3{dash}4");
        let html = doc_usfm::notes::chapter_html_doc(c, &doc_usfm::notes::NoteIds::default());
        assert!(html.contains(&format!("<sup class=\"versemarker\">{label}</sup>three and four\n")), "{html}");
        for shape in [doc_usfm::notes::Shape::Doc, doc_usfm::notes::Shape::Look] {
            let rows = doc_usfm::notes::chapter_verses(c, &doc_usfm::notes::NoteIds::default(), shape);
            assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), vec!["1", "2", label.as_str(), "5"]);
            assert!(rows[2].html.contains("three and four") && !rows[2].html.contains(dash), "{}", rows[2].html);
        }
        // the source is not changed: the label is the designator as written
        assert_eq!(c.verses[2].label, label);
        assert_eq!(doc_usfm::usfm::dash_bridge(&label), Some((3, 4)));
        // the parser's own finding about the designator stays shown, and the label is not taken for a number with a word glued to it
        let ctx = doc_usfm::source_findings::Context { lang: "xx", resource: "reg", repo: None, book: "gen" };
        let codes: Vec<String> = doc_usfm::source_findings::findings_json(&source, &model, &ctx).iter().map(|f| f["code"].as_str().unwrap_or("").to_string()).collect();
        assert_eq!(codes, vec!["designator-malformed"], "{label}");
    }
    // two rising numbers and one dash, nothing else
    for not_a_bridge in ["3-4", "4\u{2013}3", "3\u{2013}3", "3\u{2013}4a", "3\u{2013}4\u{2013}5", "3\u{2013}", "\u{2013}4", "3\u{2013}four", "3\u{2013}4,6", "3 \u{2013} 4", "99999\u{2013}100000"] {
        assert_eq!(doc_usfm::usfm::dash_bridge(not_a_bridge), None, "{not_a_bridge}");
    }
}
