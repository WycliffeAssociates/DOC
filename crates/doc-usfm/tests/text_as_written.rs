#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The verse text of DOC's own HTML and of the verse rows is the text as the source writes it: a space next to a quote mark, a hyphen, a comma, a semicolon or a full stop
//! is not taken out and not put in. Only the layout of the source file is set aside (its line breaks, a run of spaces, the ends of a line).

use doc_usfm::notes::{chapter_html_doc, chapter_verses, NoteIds, Shape};
use doc_usfm::usfm::{chapter_html_plain, parse_book, verse_html, ChapterModel};

/// The text of a piece of verse markup: the verse number is left out, a caller is written `{n}`, every other tag is dropped. No white space is changed but the ends.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tag_end = rest[i..].find('>').map_or(rest.len(), |j| i + j + 1);
        let tag = &rest[i..tag_end];
        if tag.starts_with("<sup") {
            let close = rest[tag_end..].find("</sup>").map_or(rest.len(), |j| tag_end + j);
            if !tag.contains("versemarker") && !tag.contains("\"vn\"") {
                let inner: String = rest[tag_end..close].split('<').map(|p| p.split_once('>').map_or(p, |(_, t)| t)).collect();
                out.push_str(&format!("{{{inner}}}"));
            }
            rest = &rest[(close + "</sup>".len()).min(rest.len())..];
        } else {
            rest = &rest[tag_end..];
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").trim().to_string()
}

fn chapter(usfm: &str) -> ChapterModel {
    parse_book(usfm).chapters.into_iter().next().unwrap()
}

/// The verse texts of a chapter in DOC's own HTML: one per `span.verse`.
fn verses_of_chapter_html(html: &str) -> Vec<String> {
    html.split("<span class=\"verse\">").skip(1).map(|s| text_of(s.split("</span>").next().unwrap())).collect()
}

/// Every place a DOC document prints the verses of `c` from: the chapter of DOC's own HTML, the plain chapter, and the verse rows in both shapes.
fn every_shape(c: &ChapterModel) -> Vec<(String, Vec<String>)> {
    let ids = NoteIds::default();
    let mut out = vec![("chapter_html_doc".to_string(), verses_of_chapter_html(&chapter_html_doc(c, &ids)))];
    if c.verses.iter().all(|v| v.note_pieces.is_empty()) {
        out.push(("chapter_html_plain".to_string(), verses_of_chapter_html(&chapter_html_plain(c.number, &c.verses, c.has_p))));
    }
    for shape in [Shape::Doc, Shape::Look] {
        out.push((format!("chapter_verses {shape:?}"), chapter_verses(c, &ids, shape).iter().map(|r| text_of(&r.html)).collect()));
    }
    out
}

const PLAIN: &str = "\\id LUK\n\\c 3\n\\p\n\\v 8 Do not begin to say within yourselves, 'We have Abraham for our father,' for I tell you that God is able.\n\\v 9 He began to wash the disciples' feet and to dry them.\n\\v 10 Twenty - five men were there, as the scribe wrote.\n\\v 11 Un mot , un autre ; et la fin .\n\\v 12 one,two;three and 'four'\n\\v 13 He said, \"Come\" - and they came;\n  the rest   stayed  \n behind.\n";

const PLAIN_AS_WRITTEN: [&str; 6] = [
    "Do not begin to say within yourselves, 'We have Abraham for our father,' for I tell you that God is able.",
    "He began to wash the disciples' feet and to dry them.",
    "Twenty - five men were there, as the scribe wrote.",
    "Un mot , un autre ; et la fin .",
    "one,two;three and 'four'",
    // the line breaks of the file and a run of spaces are the file's layout: one space
    "He said, \"Come\" - and they came; the rest stayed behind.",
];

#[test]
fn a_closing_quote_mark_keeps_the_space_after_it() {
    assert_eq!(text_of(&verse_html("'We have Abraham for our father,' for I tell you")), "'We have Abraham for our father,' for I tell you");
    assert_eq!(text_of(&verse_html("to wash the disciples' feet")), "to wash the disciples' feet");
}

#[test]
fn a_spaced_hyphen_keeps_its_spaces() {
    assert_eq!(text_of(&verse_html("Twenty - five men")), "Twenty - five men");
    assert_eq!(text_of(&verse_html("twenty-five men")), "twenty-five men");
}

#[test]
fn a_space_before_a_comma_a_semicolon_or_a_full_stop_stays_and_none_is_put_in_after_one() {
    assert_eq!(text_of(&verse_html("Un mot , un autre ; et la fin .")), "Un mot , un autre ; et la fin .");
    assert_eq!(text_of(&verse_html("one,two;three")), "one,two;three");
}

#[test]
fn the_layout_of_the_source_file_is_not_text() {
    assert_eq!(text_of(&verse_html("  they came;\n  the rest   stayed  \n behind.\n")), "they came; the rest stayed behind.");
}

#[test]
fn every_shape_prints_the_verses_as_written() {
    let c = chapter(PLAIN);
    for (name, verses) in every_shape(&c) {
        assert_eq!(verses, PLAIN_AS_WRITTEN, "{name}");
    }
}

/// A caller stands where its note stood: a space is between it and the text only where the source has one.
const NOTES: &str = "\\id MAT\n\\c 6\n\\p\n\\v 9 Pai\\f + \\ft A note.\\f*. He said \\f + \\ft Another.\\f* this, and 'that'\\f + \\ft A third.\\f* too.\n\\v 10 The end\\f + \\ft Last.\\f*\n\\v 11 A word\\f + \\ft One.\\f*\\f + \\ft Two.\\f* , then \\f + \\ft Three.\\f* - more.\n\\q\n\\v 12 First line\\f + \\ft Four.\\f*\n\\q2 second line.\n";

const NOTES_AS_WRITTEN: [&str; 4] = [
    "Pai{1}. He said {2} this, and 'that'{3} too.",
    "The end{4}",
    "A word{5}{6} , then {7} - more.",
    // a paragraph break is a space in the verse's text
    "First line{8} second line.",
];

#[test]
fn a_caller_has_a_space_beside_it_only_where_the_source_has_one() {
    let c = chapter(NOTES);
    for (name, verses) in every_shape(&c) {
        assert_eq!(verses, NOTES_AS_WRITTEN, "{name}");
    }
}

/// A verse with a word written straight after its number (`\v 14Ɖeka`): the word is the start of the text, and the rest is as written.
#[test]
fn a_word_glued_to_the_verse_number_starts_the_text_as_written() {
    let c = chapter("\\id MAT\n\\c 1\n\\p\n\\v 14Then the disciples' feet - all , he said\\f + \\ft A note.\\f* .\n");
    for (name, verses) in every_shape(&c) {
        assert_eq!(verses, ["Then the disciples' feet - all , he said{1} ."], "{name}");
    }
}

/// The rule kept for the comparisons with DOC's Python (`VerseSpacing::AsBuilt`, only in a build with the feature `python-parity-oracle`) is still Python's text: the
/// same verses, with the spaces moved as `_normalize_verse_interior` moves them. No document is made with it.
#[test]
fn the_rule_kept_for_the_comparison_with_python_still_moves_the_spaces() {
    use doc_usfm::notes::{chapter_html_doc_with, chapter_verses_with};
    use doc_usfm::usfm::{chapter_html_plain_with, verse_html_with, VerseSpacing};
    let built = VerseSpacing::AsBuilt;
    assert_eq!(text_of(&verse_html_with("'We have Abraham for our father,' for I tell you", built)), "'We have Abraham for our father, 'for I tell you");
    assert_eq!(text_of(&verse_html_with("to wash the disciples' feet", built)), "to wash the disciples'feet");
    assert_eq!(text_of(&verse_html_with("Twenty - five men , he said ; no more .", built)), "Twenty-five men, he said; no more.");
    assert_eq!(text_of(&verse_html_with("one,two;three", built)), "one, two; three");
    let python = [
        "Do not begin to say within yourselves, 'We have Abraham for our father, 'for I tell you that God is able.",
        "He began to wash the disciples'feet and to dry them.",
        "Twenty-five men were there, as the scribe wrote.",
        "Un mot, un autre; et la fin.",
        "one, two; three and 'four'",
        "He said, \"Come\"-and they came; the rest stayed behind.",
    ];
    let c = chapter(PLAIN);
    let ids = NoteIds::default();
    assert_eq!(verses_of_chapter_html(&chapter_html_doc_with(&c, &ids, built)), python);
    assert_eq!(verses_of_chapter_html(&chapter_html_plain_with(c.number, &c.verses, c.has_p, built)), python);
    for shape in [Shape::Doc, Shape::Look] {
        assert_eq!(chapter_verses_with(&c, &ids, shape, built).iter().map(|r| text_of(&r.html)).collect::<Vec<_>>(), python, "{shape:?}");
    }
    // a caller has a line break before it wherever it stands, and the text after it is tidied on its own
    let c = chapter(NOTES);
    assert_eq!(verses_of_chapter_html(&chapter_html_doc_with(&c, &ids, built)), ["Pai\n{1}. He said\n{2} this, and 'that'\n{3} too.", "The end\n{4}", "A word\n{5}\n{6}, then\n{7}-more.", "First line\n{8} second line."]);
}

/// What STET and Passages read from the model is not touched by any of this: the verse text as the mask reads it.
#[test]
fn the_text_of_the_model_is_as_it_was() {
    let c = chapter(NOTES);
    assert_eq!(c.verses.iter().map(|v| v.text.as_str()).collect::<Vec<_>>(), ["Pai. He said this, and 'that' too.", "The end", "A word , then - more.", "First line second line."]);
    assert_eq!(c.verses[0].note_pieces, ["Pai", ". He said", "this, and 'that'", "too."]);
    assert_eq!(c.verses[0].note_spaces, [(false, false), (true, true), (false, true)]);
    assert_eq!(c.verses[3].note_spaces, [(false, true)]);
}
