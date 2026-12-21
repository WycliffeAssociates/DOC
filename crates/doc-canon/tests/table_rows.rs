#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A USFM table (`\tr`, `\tc1`, `\tcr2`) is text of the Bible: the verse numbers, the text and the notes written in its rows are in the look's chapter (the Word file and
//! the default PDF), one paragraph for each row, the cells of a row separated by a space (SF-12; the real case is Revelation 7:5-8 of the Indonesian `ayt`).

use doc_canon::look::{ulb_chapter_html, ulb_chapter_html_with, UlbOptions};
use doc_canon::notes::{chapter_html_doc, NoteIds};
use doc_canon::usfm::parse_book;

/// The text of an HTML fragment: the tags out, white space collapsed.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn verses_in_a_table_are_in_the_word_look() {
    let src = "\\id NUM\n\\c 7\n\\p\n\\v 11 Yahweh said to Moses,\n\\tr \\tc1 \\v 12 Nahshon son of Amminadab \\tc2 of the tribe of Judah\n\\tr \\tc1 \\v 18 Nethanel son of Zuar \\tc2 of the tribe of Issachar\n";
    let model = parse_book(src);
    let html = ulb_chapter_html(&model.chapters[0], &UlbOptions::default());
    assert!(html.contains("Yahweh said to Moses,"), "{html}");
    assert!(html.contains("<sup class=\"vn\">12</sup>Nahshon son of Amminadab of the tribe of Judah"), "{html}");
    assert!(html.contains("<sup class=\"vn\">18</sup>Nethanel son of Zuar of the tribe of Issachar"), "{html}");
}

/// Revelation 7:4-9 as the Indonesian `ayt` writes it (the words in English): a row with a verse number, a row with none, right-aligned cells, and prose on both sides.
#[test]
fn a_verse_in_a_table_row_is_in_the_chapter_text() {
    let src = "\\id REV\n\\c 7\n\\p\n\\v 4 I heard the number.\n\\tr \\tc1 \\v 5 from the tribe of Judah \\tcr2 12,000\n\\tr \\tc1 from the tribe of Reuben \\tcr2 12,000\n\\p\n\\v 9 After these things I looked.\n";
    let model = parse_book(src);
    let look = ulb_chapter_html(&model.chapters[0], &UlbOptions::default());
    let want = concat!(
        "<p class=\"ulb-chapter-num\">7</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">4</sup>I heard the number.</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">5</sup>from the tribe of Judah 12,000</p>\n",
        "<p class=\"ulb-text\">from the tribe of Reuben 12,000</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">9</sup>After these things I looked.</p>\n",
    );
    assert_eq!(look, want);
}

/// The look's chapter and DOC's own HTML have the same words in the same order (the HTML always had the table's text: it is made from the verse list).
#[test]
fn the_look_and_docs_own_html_have_the_same_words() {
    let src = "\\id REV\n\\c 7\n\\p\n\\v 4 I heard the number.\n\\tr \\tc1 \\v 5 from the tribe of Judah \\tcr2 12,000\n\\tr \\tc1 from the tribe of Reuben \\tcr2 12,000\n\\p\n\\v 9 After these things I looked.\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    let look = text_of(&ulb_chapter_html(c, &UlbOptions { chapter_number: false, ..UlbOptions::default() }));
    let own = text_of(&chapter_html_doc(c, &NoteIds::default()).replacen("<span class=\"chaptermarker\">7</span>", "", 1));
    assert_eq!(look, own);
}

/// A footnote in a table cell: its caller stands in the row and the note follows the chapter's text, as for a note in a paragraph.
#[test]
fn a_note_in_a_table_cell_is_printed() {
    let src = "\\id REV\n\\c 7\n\\p\n\\v 4 I heard the number.\n\\tr \\tc1 \\v 5 from the tribe of Judah\\f + \\fr 7:5 \\ft Or clan\\f* \\tcr2 12,000\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    let look = ulb_chapter_html_with(c, &UlbOptions::default(), &NoteIds::new(&["en", "ulb", "rev"]));
    assert!(look.contains("from the tribe of Judah<sup class=\"doc-note-caller\" id=\"footnote-caller-en-ulb-rev-7-1\">"), "{look}");
    assert!(look.contains("<b class=\"doc-note-ref\">7:5</b> Or clan</p>"), "{look}");
    assert!(look.contains("12,000"), "{look}");
    // the verse rows of a verse layout carry the note under its verse
    let rows = doc_canon::notes::chapter_verses(c, &NoteIds::default(), doc_canon::notes::Shape::Look);
    assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["4", "5"]);
    assert!(rows[1].notes.contains("Or clan"), "{:?}", rows[1]);
}

/// Revelation 7:6-8 as the Indonesian `ayt` has it: the markers each on a line, and a chunk marker (`\s5`) inside the row of verse 7. The row ends at the chunk marker, and
/// the verse, its text and the cell after them are still printed, in order.
#[test]
fn a_chunk_marker_inside_a_table_row_loses_no_cell() {
    let src = "\\id REV\n\\c 7\n\\p\n\\v 4 I heard.\n\\b\n\\tr\n\\tc1 from Manasseh \n\\tcr2 12,000\n\\tr\n\\tc1\n\\s5\n\\v 7 from Simeon\n\\tcr2 12,001\n\\tr\n\\tc1 from Levi \n\\tcr2 12,002\n\\s5\n\\p\n\\v 9 After.\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    let look = ulb_chapter_html(c, &UlbOptions::default());
    let want = concat!(
        "<p class=\"ulb-chapter-num\">7</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">4</sup>I heard.</p>\n",
        "<p class=\"ulb-text\">from Manasseh 12,000</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">7</sup>from Simeon 12,001</p>\n",
        "<p class=\"ulb-text\">from Levi 12,002</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">9</sup>After.</p>\n",
    );
    assert_eq!(look, want);
    let own = text_of(&chapter_html_doc(c, &NoteIds::default()).replacen("<span class=\"chaptermarker\">7</span>", "", 1));
    assert_eq!(text_of(&look.replacen("<p class=\"ulb-chapter-num\">7</p>", "", 1)), own);
}
