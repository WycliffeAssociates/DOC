#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A bridge written with an en dash or an em dash (`\v 3–4`). The parser reads no verse numbers from such a designator (it reports `designator-malformed` and reinterprets
//! nothing), so the verse layer reads the label itself: two numbers joined by one of the two dashes are a bridge, found by each of its numbers, printed under the label as
//! the source writes it, with the second number out of the text. Only where both the bridge rule (`bridge_aware_lookup`) and the label as written (`label_as_written`) are
//! on, as they are in the product; with either off the verse is what it was.

use doc_usfm::usfm::parse_book;
use doc_verse::{BookVerses, Compat};

fn source(designator: &str) -> String {
    format!("\\id GEN\n\\c 1\n\\p\n\\v 1 one\n\\v 2 two\n\\v {designator} three and four\n\\v 5 five\n")
}

#[test]
fn two_numbers_joined_by_an_en_dash_or_an_em_dash_are_a_bridge() {
    let compat = Compat::fixed();
    for dash in ['\u{2013}', '\u{2014}'] {
        let label = format!("3{dash}4");
        let book = BookVerses::from_usfm(&parse_book(&source(&label)), &compat);
        let v = &book.chapters[0].verses[2];
        assert_eq!((v.label.as_str(), v.written.as_str(), v.first, v.last, v.glued), (label.as_str(), label.as_str(), 3, 4, false));
        assert_eq!(v.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["three and four"], "the second number is not text");
        assert!(v.bare_lines.is_none());
        assert_eq!(v.shown_label(&compat), label, "the label is printed as the source writes it");
        // each number of the bridge finds it, and so does the label; a number outside it does not
        for asked in ["3", "4", label.as_str()] {
            assert_eq!(book.lookup(1, asked, &compat).map(|f| f.written.as_str()), Some(label.as_str()), "{asked}");
            assert_eq!(book.chapters[0].lookup_all(asked, &compat).len(), 1, "{asked}");
        }
        assert!(book.lookup(1, "6", &compat).is_none());
        // the same verse as the bridge written with a hyphen, but for the label
        let hyphen = BookVerses::from_usfm(&parse_book(&source("3-4")), &compat);
        let h = &hyphen.chapters[0].verses[2];
        assert_eq!((v.first, v.last, v.glued, &v.lines, &v.bare_lines, &v.headings), (h.first, h.last, h.glued, &h.lines, &h.bare_lines, &h.headings));
    }
}

#[test]
fn a_label_that_is_not_two_rising_numbers_joined_by_a_dash_is_read_as_before() {
    let compat = Compat::fixed();
    // backwards, the same number twice, a segment letter, three numbers, a word: none is taken for a bridge
    for label in ["4\u{2013}3", "3\u{2013}3", "3\u{2013}4a", "3\u{2013}4\u{2013}5", "3\u{2013}four", "3\u{2013}", "3\u{2013}4,6"] {
        let model = parse_book(&source(label));
        let book = BookVerses::from_usfm(&model, &compat);
        let (v, m) = (&book.chapters[0].verses[2], &model.chapters[0].verses[2]);
        // the key is the leading number, the rest of the designator is not part of it, and the verse numbers are the parser's (none, or the leading number): what it was before
        let key = &label[..1];
        assert_eq!((v.label.as_str(), v.written.as_str(), v.first, v.last, v.glued), (key, label, m.first, m.last, true), "{label}");
        assert_eq!(v.first, v.last, "{label}: not a bridge");
        assert_eq!(book.lookup(1, if key == "3" { "4" } else { "3" }, &compat), None, "{label}");
    }
}

#[test]
fn with_the_bridge_rule_and_without_the_label_as_written_the_verse_is_what_it_was() {
    // the set Passages runs as built: the bridge rule is on there, the label as written is not
    let compat = Compat::as_built().with_overrides("bridge_aware_lookup").unwrap();
    let book = BookVerses::from_usfm(&parse_book(&source("3\u{2013}4")), &compat);
    let v = &book.chapters[0].verses[2];
    assert_eq!((v.label.as_str(), v.written.as_str(), v.first, v.last, v.glued), ("3", "3\u{2013}4", 0, 0, true));
    assert_eq!(v.lines[0].text, "\u{2013}4 three and four");
    assert!(book.lookup(1, "4", &compat).is_none());
}

#[test]
fn as_built_the_verse_is_what_it_was() {
    let compat = Compat::as_built();
    let book = BookVerses::from_usfm(&parse_book(&source("3\u{2013}4")), &compat);
    let v = &book.chapters[0].verses[2];
    assert_eq!((v.label.as_str(), v.written.as_str(), v.first, v.last, v.glued), ("3", "3\u{2013}4", 0, 0, true));
    assert_eq!(v.lines[0].text, "\u{2013}4 three and four");
    assert!(book.lookup(1, "4", &compat).is_none());
}
