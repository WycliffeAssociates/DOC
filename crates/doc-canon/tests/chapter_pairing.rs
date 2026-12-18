#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The paragraphs of a book are given to its chapters only when the two ways of reading the book agree on how many chapters it has (LKP-9, second half): the table of
//! chapters has one row for each `\c`, and the book's structure has one group of paragraphs for each chapter it opens at its top level. A `\c` inside a sidebar opens no
//! group, and a `\+c` opens a group and has no row; pairing the two by position then gives a chapter another chapter's paragraphs. When the counts differ the structure is
//! treated as not read: the finding `book-structure-not-read` says so, no chapter gets paragraphs, and the Word look prints each chapter's list of verses, so the text
//! the finding says is shown is shown in Word and PDF too.

use doc_canon::look::{ulb_chapter_html, UlbOptions};
use doc_canon::source_findings::{findings_json, Context};
use doc_canon::usfm::{parse_book, UsfmModel};

const CTX: Context<'static> = Context { lang: "xx", resource: "reg", repo: None, book: "gen" };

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

/// The look of each chapter as text (chapter number, verse numbers and words).
fn looks(model: &UsfmModel) -> Vec<String> {
    model.chapters.iter().map(|c| text_of(&ulb_chapter_html(c, &UlbOptions::default()))).collect()
}

fn not_read(source: &str, model: &UsfmModel) -> Option<String> {
    findings_json(source, model, &CTX).iter().find(|f| f["code"] == "book-structure-not-read").map(|f| f["message"].as_str().unwrap().to_string())
}

const SIDEBAR_CLOSED: &str = "\\id GEN\n\\c 1\n\\p\n\\v 1 a\n\\esb\n\\p in\n\\c 2\n\\p\n\\v 1 b\n\\esbe\n\\c 3\n\\p\n\\v 1 c\n";
const SIDEBAR_UNCLOSED: &str = "\\id GEN\n\\c 1\n\\p\n\\v 1 a\n\\esb\n\\p in\n\\c 2\n\\p\n\\v 1 b\n\\c 3\n\\p\n\\v 1 c\n";
const PLUS_C: &str = "\\id GEN\n\\c 1\n\\p\n\\v 1 a\n\\+c 2\n\\p\n\\v 1 b\n";

#[test]
fn a_chapter_marker_inside_a_closed_sidebar_does_not_give_a_chapter_another_chapters_paragraphs() {
    let model = parse_book(SIDEBAR_CLOSED);
    assert_eq!(model.chapters.iter().map(|c| c.number).collect::<Vec<_>>(), vec![1, 2, 3]);
    // three chapter markers, two chapters in the structure: nothing is paired
    assert!(model.chapters.iter().all(|c| c.blocks.is_empty()), "{:?}", model.chapters.iter().map(|c| &c.blocks).collect::<Vec<_>>());
    let message = not_read(SIDEBAR_CLOSED, &model).expect("book-structure-not-read");
    assert_eq!(
        message,
        "book-structure-not-read \u{b7} GEN \u{b7} this book has 3 chapter markers (\\c) and its paragraphs fall into 2 chapters, so the paragraphs could not be given to their chapters: each chapter is printed as its verses, without notes, headings and paragraph breaks; check for a chapter marker inside a sidebar (\\esb with no \\esbe after it) or one written as \\+c"
    );
    // each chapter's look is its own verses: chapter 2 does not print chapter 3's text, and chapter 3 prints its own
    assert_eq!(looks(&model), vec!["1 1 a", "2 1", "3 1 c"]);
}

#[test]
fn a_sidebar_that_is_not_closed_leaves_every_chapter_with_its_own_verses() {
    let model = parse_book(SIDEBAR_UNCLOSED);
    assert!(not_read(SIDEBAR_UNCLOSED, &model).is_some_and(|m| m.contains("3 chapter markers (\\c) and its paragraphs fall into 1 chapter,")), "{:?}", not_read(SIDEBAR_UNCLOSED, &model));
    assert!(model.chapters.iter().all(|c| c.blocks.is_empty()));
    assert_eq!(looks(&model), vec!["1 1 a", "2 1", "3 1"]);
}

#[test]
fn a_chapter_marker_written_with_a_plus_sign_does_not_shift_the_paragraphs() {
    let model = parse_book(PLUS_C);
    assert!(not_read(PLUS_C, &model).is_some_and(|m| m.contains("1 chapter marker (\\c) and its paragraphs fall into 2 chapters,")), "{:?}", not_read(PLUS_C, &model));
    // the text after `\+c 2` is in chapter 1 in the table of chapters; the look prints the verse list, so both verses are there
    assert_eq!(looks(&model), vec!["1 1 a 1 b"]);
}

#[test]
fn a_book_whose_counts_agree_is_paired_as_before() {
    // an empty `\cp` before the next `\c`: the structure's second chapter has no number, and the counts agree, so the pairing by position holds
    for source in ["\\id GEN\n\\c 1\n\\cp\n\\c 2\n\\p\n\\v 1 a\n", "\\id GEN\n\\c 1\n\\p\n\\v 1 a\n\\esb\n\\ms Title\n\\p in the box\n\\esbe\n\\p\n\\v 2 c\n\\c 2\n\\q\n\\v 1 d\n"] {
        let model = parse_book(source);
        assert_eq!(not_read(source, &model), None, "{source:?}");
        let last = model.chapters.last().unwrap();
        assert!(!last.blocks.is_empty(), "{source:?}");
    }
}

/// A book whose structure is not read for the older reason (markers nested deeper than the reader takes): the finding says the verse text is shown, and the Word look
/// shows it.
#[test]
fn a_chapter_with_verses_and_no_paragraphs_prints_its_verse_list_in_the_word_look() {
    let mut source = String::from("\\id JUD Jude\n\\c 1\n\\p\n\\v 1 Before \\w one ");
    source.push_str(&"\\+w deep ".repeat(200));
    source.push_str(&"\\+w*".repeat(200));
    source.push_str("\\w* and after.\n\\v 2a Second <verse> & more.\n\\c 2\n\\p\n\\v 1-2 Third.\n");
    let model = parse_book(&source);
    assert!(not_read(&source, &model).is_some_and(|m| m.contains("could not be read")));
    assert!(model.chapters.iter().all(|c| c.blocks.is_empty()));
    let html = ulb_chapter_html(&model.chapters[0], &UlbOptions::default());
    // the chapter number, then one paragraph of text: each verse's label as written in a raised number, then its text
    assert!(html.starts_with("<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1</sup>Before one "), "{html}");
    assert!(html.ends_with("and after. <sup class=\"vn\">2a</sup>Second &lt;verse&gt; &amp; more.</p>\n"), "{html}");
    assert_eq!(ulb_chapter_html(&model.chapters[1], &UlbOptions::default()), "<p class=\"ulb-chapter-num\">2</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1-2</sup>Third.</p>\n");
    // a chapter with paragraphs is printed from them, as before: no second copy of its verses
    let read = parse_book("\\id JUD\n\\c 1\n\\p\n\\v 1 One.\n\\v 2 Two.\n");
    assert_eq!(ulb_chapter_html(&read.chapters[0], &UlbOptions::default()), "<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-text\"><sup class=\"vn\">1</sup>One. <sup class=\"vn\">2</sup>Two.</p>\n");
}
