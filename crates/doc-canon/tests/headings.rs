#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Section headings and the title of a psalm are text of the source, and a DOC document prints them in its chapter layouts (SF-1, F2): the Word look (and the PDF made
//! from it) and DOC's own HTML. The markers are the ones `is_heading_marker` names. A verse layout prints none of them, and the verse text that STET and Passages read has
//! none (`crates/doc-verse/tests/headings_apart.rs`).

use doc_canon::look::{ulb_chapter_html, ulb_chapter_html_with, UlbOptions};
use doc_canon::notes::{chapter_html_doc, chapter_verses, NoteIds, Shape};
use doc_canon::usfm::parse_book;

/// Psalm 3 as the English ULB opens it (`\m`, `\d`, `\q`), with a section heading and its reference line before verse 2.
const PSALM: &str = "\\id PSA\n\\c 3\n\\m\n\\d A psalm of David.\n\\q\n\\v 1 Yahweh, how many are my enemies!\n\\s1 A cry for help\n\\r (Psalm 4)\n\\q\n\\v 2 Many say about me.\n";

/// The reviewer's test (SF-1): both chapter shapes have the title and the heading.
#[test]
fn a_section_heading_and_a_psalm_title_are_in_the_chapter() {
    let src = "\\id PSA\n\\c 3\n\\d A psalm of David.\n\\q\n\\v 1 Yahweh, how many are my enemies!\n\\s1 A cry for help\n\\q\n\\v 2 Many say about me,\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    for html in [chapter_html_doc(c, &NoteIds::default()), ulb_chapter_html(c, &UlbOptions::default())] {
        assert!(html.contains("A psalm of David."), "{html}");
        assert!(html.contains("A cry for help"), "{html}");
    }
}

/// The Word look: each kind has its class, at its place. What stands between `\c` and the chapter's first text is above the chapter number, because the number is a drop cap
/// of the first paragraph of text (a heading between the two would be wrapped round the number).
#[test]
fn the_word_look_prints_a_title_a_heading_and_a_reference_each_in_its_class() {
    let model = parse_book(PSALM);
    let look = ulb_chapter_html(&model.chapters[0], &UlbOptions::default());
    let want = concat!(
        "<p class=\"ulb-title\">A psalm of David.</p>\n",
        "<p class=\"ulb-chapter-num\">3</p>\n",
        "<p class=\"ulb-poetry-1\"><sup class=\"vn\">1</sup>\tYahweh, how many are my enemies!</p>\n",
        "<p class=\"ulb-heading\">A cry for help</p>\n",
        "<p class=\"ulb-reference\">(Psalm 4)</p>\n",
        "<p class=\"ulb-poetry-1\"><sup class=\"vn\">2</sup>\tMany say about me.</p>\n",
    );
    assert_eq!(look, want);
}

/// DOC's own HTML: the same lines, each a `div` between the verses (not inside a verse's span).
#[test]
fn docs_own_html_prints_them_between_the_verses() {
    let model = parse_book(PSALM);
    let own = chapter_html_doc(&model.chapters[0], &NoteIds::default());
    let want = concat!(
        "<div class=\"chapter\">\n",
        "<div class=\"doc-heading-title\">A psalm of David.</div>\n",
        "<span class=\"chaptermarker\">3</span>\n",
        "<span class=\"verse\">\n<sup class=\"versemarker\">1</sup>Yahweh, how many are my enemies!\n</span>\n",
        "<div class=\"doc-heading\">A cry for help</div>\n",
        "<div class=\"doc-heading-reference\">(Psalm 4)</div>\n",
        "<span class=\"verse\">\n<sup class=\"versemarker\">2</sup>Many say about me.\n</span>\n",
        "</div>\n",
    );
    assert_eq!(own, want);
}

/// A book with `\s1` and `\r` in prose (the Indonesian `ayt` opens Matthew this way), with a `\p` in the chapter: in DOC's own HTML the verses are in a `p`, and a
/// heading is not inside one; in the look the heading ends the paragraph before it.
#[test]
fn a_heading_in_prose_ends_the_paragraph_before_it() {
    let src = "\\id MAT\n\\c 1\n\\s1 The genealogy of Jesus Christ\n\\r (Luke 3:23-38)\n\\p\n\\v 1 The book of the genealogy.\n\\v 17 So all the generations.\n\\s1 The birth of Jesus Christ\n\\r (Luke 2:1-7)\n\\p\n\\v 18 Now the birth of Jesus Christ was as follows.\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    let look = ulb_chapter_html(c, &UlbOptions::default());
    let want = concat!(
        "<p class=\"ulb-heading\">The genealogy of Jesus Christ</p>\n",
        "<p class=\"ulb-reference\">(Luke 3:23-38)</p>\n",
        "<p class=\"ulb-chapter-num\">1</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">1</sup>The book of the genealogy. <sup class=\"vn\">17</sup>So all the generations.</p>\n",
        "<p class=\"ulb-heading\">The birth of Jesus Christ</p>\n",
        "<p class=\"ulb-reference\">(Luke 2:1-7)</p>\n",
        "<p class=\"ulb-text\"><sup class=\"vn\">18</sup>Now the birth of Jesus Christ was as follows.</p>\n",
    );
    assert_eq!(look, want);
    let own = chapter_html_doc(c, &NoteIds::default());
    let want = concat!(
        "<div class=\"chapter\">\n",
        "<div class=\"doc-heading\">The genealogy of Jesus Christ</div>\n",
        "<div class=\"doc-heading-reference\">(Luke 3:23-38)</div>\n",
        "<span class=\"chaptermarker\">1</span>\n",
        "<p>\n",
        "<span class=\"verse\">\n<sup class=\"versemarker\">1</sup>The book of the genealogy.\n</span>\n",
        "<span class=\"verse\">\n<sup class=\"versemarker\">17</sup>So all the generations.\n</span>\n",
        "</p>\n",
        "<div class=\"doc-heading\">The birth of Jesus Christ</div>\n",
        "<div class=\"doc-heading-reference\">(Luke 2:1-7)</div>\n",
        "<p>\n",
        "<span class=\"verse\">\n<sup class=\"versemarker\">18</sup>Now the birth of Jesus Christ was as follows.\n</span>\n",
        "</p>\n",
        "</div>\n",
    );
    assert_eq!(own, want);
}

/// Every marker `is_heading_marker` names is printed, with its numbered forms: section headings (`\s`, `\ms`), titles (`\d`, `\sp`, `\cd`), references (`\r`, `\mr`, `\sr`).
#[test]
fn every_heading_marker_is_printed() {
    let lines = [("s", "ulb-heading"), ("s2", "ulb-heading"), ("ms", "ulb-heading"), ("ms1", "ulb-heading"), ("mr", "ulb-reference"), ("r", "ulb-reference"), ("sr", "ulb-reference"), ("sp", "ulb-title"), ("d", "ulb-title"), ("cd", "ulb-title")];
    for (marker, class) in lines {
        let src = format!("\\id SNG\n\\c 1\n\\p\n\\v 1 The song of songs.\n\\{marker} Words of the line\n\\p\n\\v 2 Oh, that he would kiss me.\n");
        let model = parse_book(&src);
        let c = &model.chapters[0];
        let look = ulb_chapter_html(c, &UlbOptions::default());
        assert!(look.contains(&format!("</p>\n<p class=\"{class}\">Words of the line</p>\n<p class=\"ulb-text\"><sup class=\"vn\">2</sup>")), "\\{marker}: {look}");
        let own = chapter_html_doc(c, &NoteIds::default());
        assert!(own.contains(">Words of the line</div>\n"), "\\{marker}: {own}");
    }
}

/// The chunk marker `\s5` has no text and prints nothing: the chapter has the words it has without the marker, in the paragraphs it has without it. So does a `\d`
/// whose words are on the verse line (the Indonesian `ayt` writes a psalm's title as verse 1).
#[test]
fn an_empty_heading_prints_nothing() {
    let with = "\\id JUD\n\\c 1\n\\p\n\\v 1 Jude, a servant.\n\\s5\n\\v 2 May mercy be multiplied.\n\\s5\n\\p\n\\v 3 Beloved.\n";
    let without = "\\id JUD\n\\c 1\n\\p\n\\v 1 Jude, a servant.\n\\v 2 May mercy be multiplied.\n\\p\n\\v 3 Beloved.\n";
    let (a, b) = (parse_book(with), parse_book(without));
    // (the white space between two verses that a chunk marker stands between is the look's own matter and is not compared here)
    let squeezed = |html: String| html.replace(' ', "");
    let look = ulb_chapter_html(&a.chapters[0], &UlbOptions::default());
    assert_eq!(squeezed(look.clone()), squeezed(ulb_chapter_html(&b.chapters[0], &UlbOptions::default())));
    assert_eq!(look.matches("<p ").count(), 2, "the chapter number and one paragraph: {look}");
    assert!(!look.contains("ulb-heading"), "{look}");
    let own = chapter_html_doc(&a.chapters[0], &NoteIds::default());
    assert_eq!(own, chapter_html_doc(&b.chapters[0], &NoteIds::default()));
    assert!(!own.contains("doc-heading"), "{own}");

    let psalm = parse_book("\\id PSA\n\\c 3\n\\d\n\\p\n\\v 1 A song of David.\n\\q1\n\\v 2 Lord, how many are my foes.\n");
    for html in [ulb_chapter_html(&psalm.chapters[0], &UlbOptions::default()), chapter_html_doc(&psalm.chapters[0], &NoteIds::default())] {
        assert!(!html.contains("ulb-title") && !html.contains("doc-heading"), "{html}");
        assert!(html.contains("A song of David."), "{html}");
    }
}

/// A verse layout prints no heading: its rows are the verses and nothing else, in both shapes, and each row is what it is without the headings in the source.
#[test]
fn a_verse_layout_prints_no_heading() {
    let bare = "\\id PSA\n\\c 3\n\\m\n\\q\n\\v 1 Yahweh, how many are my enemies!\n\\q\n\\v 2 Many say about me.\n";
    let (with, without) = (parse_book(PSALM), parse_book(bare));
    for shape in [Shape::Doc, Shape::Look] {
        let rows = chapter_verses(&with.chapters[0], &NoteIds::default(), shape);
        assert_eq!(rows, chapter_verses(&without.chapters[0], &NoteIds::default(), shape), "{shape:?}");
        assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        for r in &rows {
            for words in ["psalm of David", "cry for help", "Psalm 4"] {
                assert!(!r.html.contains(words) && !r.notes.contains(words), "{shape:?}: {r:?}");
            }
        }
    }
}

/// The verse text of the model has no heading in it (STET and Passages read these fields), and the headings that follow a verse are still kept beside it.
#[test]
fn the_models_verse_text_has_no_heading() {
    let model = parse_book(PSALM);
    let c = &model.chapters[0];
    assert_eq!(c.verses.iter().map(|v| (v.label.as_str(), v.text.as_str(), v.text_doc.as_str())).collect::<Vec<_>>(), [("1", "Yahweh, how many are my enemies!", "Yahweh, how many are my enemies!"), ("2", "Many say about me.", "Many say about me.")]);
    assert_eq!(c.verses[0].headings_after, ["A cry for help"]);
    assert!(c.verses[1].headings_after.is_empty());
}

/// A heading between the last text of a chapter and the next `\c` (the English ULB writes `\ms Book Two` before `\c 42`), and one before the first `\c` (`\ms Book One`),
/// opens the chapter that follows it: it is printed there, above the chapter number, and not at the foot of the chapter before.
#[test]
fn a_heading_before_a_chapter_marker_opens_that_chapter() {
    let src = "\\id PSA\n\\h Psalms\n\\mt Psalms\n\n\\s5\n\\ms Book One\n\\mr (Psalms 1-41)\n\\c 1\n\\q\n\\v 1 Blessed is the man.\n\n\\s5\n\\ms Book Two\n\\mr (Psalms 42-72)\n\\c 2\n\\q\n\\v 1 As the deer pants.\n";
    let model = parse_book(src);
    let one = ulb_chapter_html(&model.chapters[0], &UlbOptions::default());
    assert_eq!(one, "<p class=\"ulb-heading\">Book One</p>\n<p class=\"ulb-reference\">(Psalms 1-41)</p>\n<p class=\"ulb-chapter-num\">1</p>\n<p class=\"ulb-poetry-1\"><sup class=\"vn\">1</sup>\tBlessed is the man.</p>\n");
    let two = ulb_chapter_html(&model.chapters[1], &UlbOptions::default());
    assert_eq!(two, "<p class=\"ulb-heading\">Book Two</p>\n<p class=\"ulb-reference\">(Psalms 42-72)</p>\n<p class=\"ulb-chapter-num\">2</p>\n<p class=\"ulb-poetry-1\"><sup class=\"vn\">1</sup>\tAs the deer pants.</p>\n");
    let own = chapter_html_doc(&model.chapters[1], &NoteIds::default());
    assert!(own.starts_with("<div class=\"chapter\">\n<div class=\"doc-heading\">Book Two</div>\n<div class=\"doc-heading-reference\">(Psalms 42-72)</div>\n<span class=\"chaptermarker\">2</span>\n"), "{own}");
    assert!(!chapter_html_doc(&model.chapters[0], &NoteIds::default()).contains("Book Two"));
    // the title of the book (`\mt`) and its other front matter are not headings of chapter 1
    assert!(!one.contains("Psalms</p>\n<p class=\"ulb-heading\">"), "{one}");
    assert_eq!(one.matches("Psalms").count(), 1, "{one}");
}

/// A footnote in a heading is printed in a chapter layout: its caller in the heading, its text with the chapter's notes, numbered in the order of the source. A verse layout
/// has no heading, so it has neither that caller nor that note, and its own notes are numbered from 1.
#[test]
fn a_footnote_in_a_heading_is_printed_with_the_chapters_notes() {
    let src = "\\id MAT\n\\c 5\n\\s1 The Sermon on the Mount\\f + \\fr 5:1 \\ft Or, on the hill.\\f*\n\\p\n\\v 1 When Jesus saw the crowds\\f + \\fr 5:1 \\ft Some copies say, the people.\\f*, he went up.\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    let ids = NoteIds::new(&["en", "ulb", "mat"]);
    let look = ulb_chapter_html_with(c, &UlbOptions::default(), &ids);
    assert!(look.starts_with("<p class=\"ulb-heading\">The Sermon on the Mount<sup class=\"doc-note-caller\" id=\"footnote-caller-en-ulb-mat-5-1\"><a class=\"doc-xref\" href=\"#footnote-target-en-ulb-mat-5-1\">1</a></sup></p>\n<p class=\"ulb-chapter-num\">5</p>\n"), "{look}");
    assert!(look.contains("When Jesus saw the crowds<sup class=\"doc-note-caller\" id=\"footnote-caller-en-ulb-mat-5-2\">"), "{look}");
    assert!(look.contains("<b class=\"doc-note-ref\">5:1</b> Or, on the hill.</p>\n"), "{look}");
    assert!(look.contains("<b class=\"doc-note-ref\">5:1</b> Some copies say, the people.</p>\n"), "{look}");
    let own = chapter_html_doc(c, &ids);
    assert!(own.contains("<div class=\"doc-heading\">The Sermon on the Mount<sup class=\"caller\" id=\"footnote-caller-en-ulb-mat-5-1\">"), "{own}");
    assert!(own.contains("Or, on the hill.") && own.contains("Some copies say, the people."), "{own}");
    for shape in [Shape::Doc, Shape::Look] {
        let rows = chapter_verses(c, &ids, shape);
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].html.contains("Sermon") && !rows[0].notes.contains("on the hill"), "{shape:?}: {:?}", rows[0]);
        assert!(rows[0].notes.contains("Some copies say, the people."), "{shape:?}: {:?}", rows[0]);
        assert!(rows[0].html.contains(">1</a></sup>"), "{shape:?}: the verse's own note is the first of the layout: {:?}", rows[0]);
    }
}

/// The words of a heading are printed as the source wrote them: no letter case is changed, nothing is added, and markup characters are escaped.
#[test]
fn a_heading_is_printed_as_written() {
    let src = "\\id GEN\n\\c 1\n\\s1 the  beginning & <the> end\n\\p\n\\v 1 In the beginning.\n";
    let model = parse_book(src);
    let c = &model.chapters[0];
    assert!(ulb_chapter_html(c, &UlbOptions::default()).starts_with("<p class=\"ulb-heading\">the beginning &amp; &lt;the&gt; end</p>\n"));
    assert!(chapter_html_doc(c, &NoteIds::default()).contains("<div class=\"doc-heading\">the beginning &amp; &lt;the&gt; end</div>\n"));
}
