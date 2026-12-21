#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The Word look runs the paragraphs of a stretch of prose into one paragraph. Where two of them meet (a `\p` that opens with a verse number, or the verses that follow
//! an empty chunk marker `\s5`), the end of one verse and the number of the next are separated by one space, as they are inside a paragraph of the source. The source has
//! a line break there, which is white space; no space is put in where the layout has none (after the tab of a poetry line, at the ends of a paragraph).

use doc_canon::look::{ulb_chapter_html, UlbOptions};
use doc_canon::usfm::parse_book;

fn look(src: &str, collapse: bool) -> String {
    let m = parse_book(src);
    ulb_chapter_html(&m.chapters[0], &UlbOptions { collapse_paragraphs: collapse, chapter_number: true })
}

/// Inside one paragraph of the source: the layout this file holds the seams to.
#[test]
fn inside_a_paragraph_one_space_stands_before_the_next_verse_number() {
    let html = look("\\id PHM\n\\c 1\n\\p\n\\v 1 Paul, a servant.\n\\v 2 Next verse.\n", true);
    assert_eq!(html, "<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1</sup>Paul, a servant. <sup class=\"vn\">2</sup>Next verse.</p>\n");
}

/// The case seen in Philemon and Jude of the English ULB: an empty `\s5` between two verses.
#[test]
fn an_empty_chunk_marker_between_two_verses_leaves_one_space() {
    let want = "<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1</sup>Paul, a servant. <sup class=\"vn\">2</sup>Next verse. <sup class=\"vn\">3</sup>Third.</p>\n";
    assert_eq!(look("\\id PHM\n\\c 1\n\\p\n\\v 1 Paul, a servant.\n\\s5\n\\v 2 Next verse.\n\\v 3 Third.\n", true), want);
    // several markers in a row, and a marker followed by `\p`
    assert_eq!(look("\\id PHM\n\\c 1\n\\p\n\\v 1 Paul, a servant.\n\\s5\n\\s5\n\\v 2 Next verse.\n\\s5\n\\p\n\\v 3 Third.\n", true), want);
}

/// A `\p` that opens with a verse number is run into the paragraph before it: the verse that ended that paragraph is separated from the number.
#[test]
fn a_verse_that_ends_a_paragraph_is_separated_from_the_next_verse_number() {
    let html = look("\\id PHM\n\\c 1\n\\p\n\\v 1 One.\n\\p\n\\v 2 Two.\n\\m\n\\v 3 Three.\n", true);
    assert_eq!(html, "<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1</sup>One. <sup class=\"vn\">2</sup>Two. <sup class=\"vn\">3</sup>Three.</p>\n");
}

/// A note caller that ends a verse stays against its word; the space comes after the caller.
#[test]
fn a_caller_at_the_seam_stays_against_its_word() {
    let html = look("\\id PHM\n\\c 1\n\\p\n\\v 1 One.\\f + \\ft note\\f*\n\\s5\n\\v 2 Two.\n", true);
    assert!(html.contains("One.<sup class=\"doc-note-caller\""), "{html}");
    assert!(html.contains("</a></sup> <sup class=\"vn\">2</sup>Two."), "{html}");
}

/// With each `\p` honoured, the verses after a chunk marker still share a paragraph with nothing before them: one space between them, none at the paragraph's ends.
#[test]
fn with_each_paragraph_honoured_the_seam_after_a_chunk_marker_has_one_space() {
    let html = look("\\id PHM\n\\c 1\n\\p\n\\v 1 One.\n\\p\n\\v 2 Two.\n\\s5\n\\v 3 Three.\n", false);
    assert_eq!(html, "<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1</sup>One.</p>\n<p class=\"ulb-text\"><sup class=\"vn\">2</sup>Two.</p>\n<p class=\"ulb-text\"><sup class=\"vn\">3</sup>Three.</p>\n");
}

/// No space is put in where the layout has none: a poetry line keeps its tab and nothing else, a heading with text still cuts the paragraph, and a paragraph that
/// continues a verse (`\p` and text, no number) is still a paragraph of its own.
#[test]
fn nothing_is_added_where_the_layout_has_no_space() {
    let html = look("\\id PHM\n\\c 1\n\\p\n\\v 1 One\n\\s5\n\\v 2 Two\n\\p and more\n\\q\n\\v 3 poem\n\\q2 line\n\\v 4 four\n\\s1 Head\n\\m\n\\v 5 five\n", true);
    let want = concat!(
        "<p class=\"ulb-chapter-num\">1</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">1</sup>One <sup class=\"vn\">2</sup>Two</p>\n",
        "<p class=\"ulb-text\">and more</p>\n",
        "<p class=\"ulb-poetry-1\"><sup class=\"vn\">3</sup>\tpoem</p>\n",
        "<p class=\"ulb-poetry-2\">line <sup class=\"vn\">4</sup>four</p>\n",
        "<p class=\"ulb-heading\">Head</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">5</sup>five</p>\n",
    );
    assert_eq!(html, want);
}
