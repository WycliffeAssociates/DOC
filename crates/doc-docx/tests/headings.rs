#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The heading lines of a Bible chapter in Word (SF-1): a section heading (`p.ulb-heading`), a line that belongs to the text it opens such as the title of a psalm
//! (`p.ulb-title`) and a reference line (`p.ulb-reference`) are paragraphs in styles of their own, each kept with the paragraph after it; the chapter number keeps its
//! drop-cap frame and its own keep-with-next; a right-to-left part has `w:bidi` on them as on every paragraph, and a title is upright there (Arabic script has no italic).
//! Sample strings only; not opened in Word: how Word draws them is the hand test.

use doc_docx::{build_docx, Job};

fn build(parts: &[&str], rtl: &[bool]) -> (Vec<(String, String)>, Vec<String>) {
    let (zip, built) = build_docx(&Job { book: "Psalms", title1: "One", title2: "Two", year: 2026, parts, books: &[], page_footer: None, generated_half_points: None, generated_on: None, label_lang: None, rtl }).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let files = (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut f, &mut b).unwrap();
            (f.name().map(|n| n.to_string()).expect("name"), String::from_utf8_lossy(&b).to_string())
        })
        .collect();
    (files, built.warnings)
}

fn part<'a>(files: &'a [(String, String)], name: &str) -> &'a str {
    &files.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no {name}")).1
}

fn paragraph_of<'a>(doc: &'a str, needle: &str) -> &'a str {
    let at = doc.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    let from = doc[..at].rfind("<w:p>").unwrap();
    &doc[from..from + doc[from..].find("</w:p>").unwrap()]
}

fn style_of<'a>(styles: &'a str, id: &str) -> &'a str {
    let at = styles.find(&format!("w:styleId=\"{id}\"")).unwrap_or_else(|| panic!("no style {id}"));
    let from = styles[..at].rfind("<w:style ").unwrap();
    &styles[from..from + styles[from..].find("</w:style>").unwrap()]
}

/// A chapter as the look writes it: the title of a psalm above the chapter number, a section heading and its reference before verse 2.
const CHAPTER: &str = concat!(
    "<p class=\"ulb-title\">A psalm of David.</p>\n",
    "<p class=\"ulb-chapter-num\">3</p>\n",
    "<p class=\"ulb-poetry-1\"><sup class=\"vn\">1</sup>\tYahweh, how many are my enemies!</p>\n",
    "<p class=\"ulb-heading\">A cry for help</p>\n",
    "<p class=\"ulb-reference\">(Psalm 4)</p>\n",
    "<p class=\"ulb-poetry-1\"><sup class=\"vn\">2</sup>\tMany say about me,</p>\n",
);

#[test]
fn each_heading_line_is_a_paragraph_in_its_own_style() {
    let (files, warnings) = build(&[CHAPTER], &[false]);
    assert!(warnings.is_empty(), "every class has a style: {warnings:?}");
    let doc = part(&files, "word/document.xml");
    assert_eq!(paragraph_of(doc, "A psalm of David."), r#"<w:p><w:pPr><w:pStyle w:val="UlbTitle"/></w:pPr><w:r><w:t xml:space="preserve">A psalm of David.</w:t></w:r>"#);
    assert_eq!(paragraph_of(doc, "A cry for help"), r#"<w:p><w:pPr><w:pStyle w:val="UlbHeading"/></w:pPr><w:r><w:t xml:space="preserve">A cry for help</w:t></w:r>"#);
    assert_eq!(paragraph_of(doc, "(Psalm 4)"), r#"<w:p><w:pPr><w:pStyle w:val="UlbReference"/></w:pPr><w:r><w:t xml:space="preserve">(Psalm 4)</w:t></w:r>"#);
    // the order of the paragraphs is the order of the part
    let at = |needle: &str| doc.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    assert!(at("A psalm of David.") < at(r#"<w:pStyle w:val="UlbChapterNumber"/>"#) && at(r#"<w:pStyle w:val="UlbChapterNumber"/>"#) < at("Yahweh") && at("Yahweh") < at("A cry for help") && at("A cry for help") < at("(Psalm 4)") && at("(Psalm 4)") < at("Many say"));
}

/// Keep with next: the three styles have it (a heading is not left at the foot of a page), and the chapter number's own rule is what it was (`w:keepNext` and the drop-cap
/// frame on the paragraph), so a title above the number, the number and the first line of the text stay together.
#[test]
fn a_heading_stays_with_the_paragraph_after_it_and_the_chapter_number_keeps_its_rule() {
    let (files, _) = build(&[CHAPTER], &[false]);
    let styles = part(&files, "word/styles.xml");
    for id in ["UlbHeading", "UlbTitle", "UlbReference"] {
        let s = style_of(styles, id);
        assert!(s.contains("<w:pPr><w:keepNext/><w:keepLines/>"), "{id}: {s}");
        assert!(s.contains(r#"w:customStyle="1""#) && s.contains(r#"<w:basedOn w:val="Normal"/>"#) && s.contains(r#"<w:next w:val="UlbText"/>"#), "{id}: {s}");
    }
    assert!(style_of(styles, "UlbHeading").contains(r#"<w:rPr><w:b/><w:bCs/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr>"#), "a small bold paragraph: {}", style_of(styles, "UlbHeading"));
    assert!(style_of(styles, "UlbTitle").contains("<w:rPr><w:i/><w:iCs/></w:rPr>"), "italic at the text's size: {}", style_of(styles, "UlbTitle"));
    assert!(style_of(styles, "UlbReference").contains(r#"<w:rPr><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr>"#), "smaller: {}", style_of(styles, "UlbReference"));
    let doc = part(&files, "word/document.xml");
    let number = paragraph_of(doc, r#"<w:t xml:space="preserve">3</w:t>"#);
    assert!(number.starts_with(r#"<w:p><w:pPr><w:pStyle w:val="UlbChapterNumber"/><w:keepNext/><w:framePr w:dropCap="drop""#), "{number}");
}

/// A note's caller in a heading is the caller it is in a verse: the `NoteCaller` style and a link to the note.
#[test]
fn a_caller_in_a_heading_is_a_note_caller() {
    let part_html = concat!(
        r##"<p class="ulb-heading">The Sermon on the Mount<sup class="doc-note-caller" id="footnote-caller-en-ulb-mat-5-1"><a class="doc-xref" href="#footnote-target-en-ulb-mat-5-1">1</a></sup></p>"##,
        "<p class=\"ulb-chapter-num\">5</p><p class=\"ulb-text\"><sup class=\"vn\">1</sup>When Jesus saw the crowds.</p>",
        r##"<p class="doc-note"><sup class="doc-note-caller" id="footnote-target-en-ulb-mat-5-1"><a class="doc-xref" href="#footnote-caller-en-ulb-mat-5-1">1</a></sup> <b class="doc-note-ref">5:1</b> Or, on the hill.</p>"##,
    );
    let (files, warnings) = build(&[part_html], &[false]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let doc = part(&files, "word/document.xml");
    let heading = paragraph_of(doc, "The Sermon on the Mount");
    assert!(heading.contains(r#"<w:pStyle w:val="UlbHeading"/>"#) && heading.contains(r#"<w:hyperlink w:anchor="#) && heading.contains(r#"<w:rStyle w:val="NoteCaller"/>"#) && heading.contains("<w:bookmarkStart "), "{heading}");
}

/// A right-to-left part: the heading lines are `w:bidi` like every paragraph of the part (the direction already used), and a title's runs are upright.
#[test]
fn in_a_right_to_left_part_the_headings_follow_the_parts_direction_and_a_title_is_upright() {
    let rtl = concat!(
        "<p class=\"ulb-title\">مزمور لداود</p>",
        "<p class=\"ulb-chapter-num\">3</p>",
        "<p class=\"ulb-text\"><sup class=\"vn\">1</sup>يا رب ما أكثر مضايقي</p>",
        "<p class=\"ulb-heading\">صرخة استغاثة</p>",
        "<p class=\"ulb-reference\">(مزمور 4)</p>",
    );
    let (files, warnings) = build(&[rtl, CHAPTER], &[true, false]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let doc = part(&files, "word/document.xml");
    for (needle, style) in [("مزمور لداود", "UlbTitle"), ("صرخة استغاثة", "UlbHeading"), ("(مزمور 4)", "UlbReference")] {
        let p = paragraph_of(doc, needle);
        assert!(p.starts_with(&format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:bidi/></w:pPr>"#)), "{style}: {p}");
    }
    let title = paragraph_of(doc, "مزمور لداود");
    assert!(title.contains(r#"<w:i w:val="0"/><w:iCs w:val="0"/>"#), "upright in a right-to-left part: {title}");
    assert!(!paragraph_of(doc, "صرخة استغاثة").contains("<w:i "), "only a title is italic by its style");
    // the left-to-right part of the same document is what it is alone
    let (alone, _) = build(&[CHAPTER], &[false]);
    let ltr = paragraph_of(doc, "A psalm of David.");
    assert_eq!(ltr, paragraph_of(part(&alone, "word/document.xml"), "A psalm of David."));
    assert!(!ltr.contains("<w:bidi/>") && !ltr.contains("<w:i "));
}
