//! Text on the line of a `\b` marker (a blank line), and a verse that follows the marker, are text of the chapter, and the Word look prints them. USFM gives `\b` no
//! text, and real Bibles write some there (the English and the Tok Pisin ULB, the Indonesian AYT); the reader keeps it in the verse, so the look prints it as well.
//! The paragraph takes the style of the text around it: a line of poetry (first level, the line that opens a stanza) where the paragraph with text before it is
//! poetry, else what a `\p` with the same text is. A `\b` with nothing on it prints nothing.

use doc_canon::chapter_text::differs;
use doc_canon::look::{ulb_chapter_html, UlbOptions};
use doc_canon::usfm::parse_book;

fn look(usfm: &str) -> String {
    let c = parse_book(usfm).chapters.remove(0);
    let html = ulb_chapter_html(&c, &UlbOptions::default());
    assert!(!differs(&c, &html), "the look prints the letters of the chapter: {html}");
    html
}

/// The paragraph of the look that holds `words`.
fn paragraph<'a>(html: &'a str, words: &str) -> &'a str {
    html.lines().find(|l| l.contains(words)).unwrap_or_else(|| panic!("no paragraph of the look holds {words:?}: {html}"))
}

/// Micah 7:8, Matthew 10:36 and Revelation 7:15 of the English ULB as the source writes them: the text after the `\b` is a line of the poetry it stands in.
#[test]
fn text_after_a_blank_line_marker_in_poetry_is_a_first_level_line_of_poetry() {
    let micah = look("\\id MIC\n\\c 7\n\\q\n\\v 7 But as for me,\n\\q2 my God will hear me.\n\\q\n\\b\n\\v 8 Do not rejoice over me, my enemy.\n\\q2 After I fall, I will rise.\n");
    assert_eq!(paragraph(&micah, "Do not rejoice"), "<p class=\"ulb-poetry-1\"><sup class=\"vn\">8</sup>\tDo not rejoice over me, my enemy.</p>");
    let matthew = look("\\id MAT\n\\c 10\n\\p\n\\v 35 For I came to set \n\\b\n\\q a man against his father, \n\\q and a daughter-in-law against her mother-in-law.\n\\b\n\\v 36 The enemies of a man will be those of his own household.\n\n\\s5\n\\v 37 He who loves father.\n");
    assert_eq!(paragraph(&matthew, "The enemies"), "<p class=\"ulb-poetry-1\"><sup class=\"vn\">36</sup>\tThe enemies of a man will be those of his own household.</p>");
    // the verse after the chunk marker is prose again, as it was
    assert_eq!(paragraph(&matthew, "He who loves"), "<p class=\"ulb-text\"><sup class=\"vn\">37</sup>He who loves father.</p>");
    let revelation = look("\\id REV\n\\c 7\n\\q\n\\v 15 For this reason, \n\\b they are before the throne of God,\n\\q2 and they worship him.\n");
    assert_eq!(paragraph(&revelation, "they are before"), "<p class=\"ulb-poetry-1\">they are before the throne of God,</p>");
}

/// Deuteronomy 4:5-6 of the Indonesian AYT (the words in English): the end of a verse and the next verse stand on the line of the `\b`, in prose. The line after the
/// table of Revelation 7 of the same Bible. Each is what a `\p` with the same text is: the blank line is the break between two paragraphs.
#[test]
fn text_after_a_blank_line_marker_in_prose_is_what_a_paragraph_with_that_text_is() {
    let source = |marker: &str| format!("\\id DEU\n\\c 4\n\\s A heading\n\\p\n\\v 5 I have taught you the statutes,\n\\{marker} so that you obey them in the land.\n\\v 6 Obey them with care. \n\\s5\n\\p\n\\v 7 For what great nation is there?\n");
    let got = look(&source("b"));
    assert_eq!(got, look(&source("p")));
    assert_eq!(paragraph(&got, "so that you obey"), "<p class=\"ulb-text\">so that you obey them in the land. <sup class=\"vn\">6</sup>Obey them with care. <sup class=\"vn\">7</sup>For what great nation is there?</p>");
    assert!(got.contains("I have taught you the statutes,</p>\n<p class=\"ulb-text\">so that you obey"), "the text on the line of the marker starts a paragraph: {got}");
    let table = |marker: &str| format!("\\id REV\n\\c 7\n\\p\n\\v 4 I heard the number:\n\\b\n\\tr\n\\tc1\n\\v 5 of the tribe of Judah \n\\tcr2 12,000\n\\{marker} who were sealed.\n\\s A great crowd\n\\p\n\\v 9 After these things I looked.\n");
    let got = look(&table("b"));
    assert_eq!(got, look(&table("p")));
    assert_eq!(paragraph(&got, "who were sealed"), "<p class=\"ulb-text\">who were sealed.</p>");
    // a chapter whose first text stands on the line of a `\b`: the headings above it stand above the chapter number, as above any first paragraph
    let first = |marker: &str| format!("\\id PSA\n\\c 3\n\\s A title\n\\{marker}\n\\v 1 Lord, how many are my foes.\n");
    assert_eq!(look(&first("b")), look(&first("p")));
}

#[test]
fn a_blank_line_marker_with_nothing_on_it_prints_nothing() {
    let with = look("\\id PSA\n\\c 1\n\\q\n\\v 1 Blessed is the man\n\\q2 who does not walk.\n\\b\n\\q\n\\v 2 But his delight\n\\b\n\\p\n\\v 3 He is like a tree.\n\\b\n");
    let without = look("\\id PSA\n\\c 1\n\\q\n\\v 1 Blessed is the man\n\\q2 who does not walk.\n\\q\n\\v 2 But his delight\n\\p\n\\v 3 He is like a tree.\n");
    assert_eq!(with, without);
    assert!(!with.contains("<p class=\"ulb-poetry-1\"></p>") && !with.contains("<p class=\"ulb-text\"></p>"), "{with}");
}
