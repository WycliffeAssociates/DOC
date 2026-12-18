#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A DOC document prints the verse text as the source writes it, in every format and layout: DOC's own HTML (the HTML view, and the PDF made from it), the rows of the
//! verse layouts in both shapes (the HTML view; the Word file and the PDF), and the chapter layouts of the Word look. The same verse reads the same in all of them.
//!
//! `fixtures/en_ulb_luk_3.usfm` is real text: the front lines and chapter 3 of `43-LUK.usfm` of `WycliffeAssociates/en_ulb` at commit
//! `af23abeffb678d9e9454c9f537c09bc5cd7c6cfc` (the commit `fixtures/stet-passages/pins.json` pins), not changed. Its verse 8 has a closing quote mark followed by a space
//! (`for our father,' for I tell you`).

use doc_canon::look::{ulb_chapter_html, UlbOptions};
use doc_canon::notes::{chapter_html_doc, chapter_verses, NoteIds, Shape};
use doc_canon::usfm::{parse_book, ChapterModel};
use serde_json::{json, Value};

const LUKE_3: &str = include_str!("fixtures/en_ulb_luk_3.usfm");

/// Crafted: a closing quote mark followed by a space, an apostrophe at the end of a word, a hyphen with spaces, a space before `,` `;` `.`, no space after `,` `;`, and
/// a note with and without white space beside it.
const CRAFTED: &str = "\\id LUK\n\\c 3\n\\p\n\\v 8 Do not say, 'We have Abraham for our father,' for I tell you.\n\\v 9 He began to wash the disciples' feet.\n\\v 10 Twenty - five men were there.\n\\v 11 Un mot , un autre ; et la fin .\n\\v 12 one,two;three\n\\v 13 Pai\\f + \\ft A note.\\f*. He said \\f + \\ft Another.\\f* this.\n";

const CRAFTED_AS_WRITTEN: [&str; 6] = [
    "Do not say, 'We have Abraham for our father,' for I tell you.",
    "He began to wash the disciples' feet.",
    "Twenty - five men were there.",
    "Un mot , un autre ; et la fin .",
    "one,two;three",
    "Pai{1}. He said {2} this.",
];

fn chapter(usfm: &str) -> ChapterModel {
    parse_book(usfm).chapters.into_iter().next().unwrap()
}

/// The text of a piece of markup: a verse number (`sup.versemarker`, `sup.vn`) is written `[n]`, a caller `{n}`, an element that ends a block is a space, every other tag is
/// dropped. No white space inside the text is changed.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tag_end = rest[i..].find('>').map_or(rest.len(), |j| i + j + 1);
        let tag = &rest[i..tag_end];
        if tag.starts_with("<sup") {
            let close = rest[tag_end..].find("</sup>").map_or(rest.len(), |j| tag_end + j);
            let inner: String = rest[tag_end..close].split('<').map(|p| p.split_once('>').map_or(p, |(_, t)| t)).collect();
            out.push_str(&if tag.contains("versemarker") || tag.contains("\"vn\"") { format!("[{inner}]") } else { format!("{{{inner}}}") });
            rest = &rest[(close + "</sup>".len()).min(rest.len())..];
        } else {
            if tag.starts_with("</p") || tag.starts_with("</div") {
                out.push(' ');
            }
            rest = &rest[tag_end..];
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
}

/// The verses of a text that has its verse numbers as `[n]`: label and text. The white space at the ends of a verse, the line breaks of the markup and the tab the look
/// writes after the verse number of a line of poetry are layout; a space inside the text is compared as it is.
fn verses_of(text: &str) -> Vec<(String, String)> {
    text.split('[')
        .skip(1)
        .map(|v| {
            let (label, body) = v.split_once(']').unwrap();
            (label.to_string(), body.replace(['\n', '\t'], " ").split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
        })
        .collect()
}

/// The HTML view's chapter: `(label, text)` of each verse.
fn html_view(c: &ChapterModel) -> Vec<(String, String)> {
    let html = chapter_html_doc(c, &NoteIds::default());
    // the notes after the chapter's `div` and the chapter number are not verse text
    let text = html.split("</div>\n<hr/>").next().unwrap().replacen(&format!("<span class=\"chaptermarker\">{}</span>", c.number), "", 1);
    verses_of(&text_of(&text))
}

/// The Word look's chapter (the chapter layouts of the Word file and the PDF): `(label, text)` of each verse.
fn word_look(c: &ChapterModel) -> Vec<(String, String)> {
    let html = ulb_chapter_html(c, &UlbOptions { chapter_number: false, ..UlbOptions::default() });
    let text: String = html.lines().filter(|l| !l.starts_with("<p class=\"doc-note\"") && !l.starts_with("<p class=\"ulb-heading\"")).collect::<Vec<_>>().join("\n");
    verses_of(&text_of(&text))
}

/// The rows of a verse layout: `(label, text)`.
fn rows(c: &ChapterModel, shape: Shape) -> Vec<(String, String)> {
    chapter_verses(c, &NoteIds::default(), shape).iter().map(|r| (r.label.clone(), text_of(&r.html).replace('\n', " ").trim().to_string())).collect()
}

#[test]
fn the_html_view_prints_the_crafted_verses_as_written() {
    let got: Vec<String> = html_view(&chapter(CRAFTED)).into_iter().map(|(_, t)| t).collect();
    assert_eq!(got, CRAFTED_AS_WRITTEN);
}

#[test]
fn the_rows_of_a_verse_layout_print_the_crafted_verses_as_written_in_both_shapes() {
    for shape in [Shape::Doc, Shape::Look] {
        let got: Vec<String> = rows(&chapter(CRAFTED), shape).into_iter().map(|(_, t)| t).collect();
        assert_eq!(got, CRAFTED_AS_WRITTEN, "{shape:?}");
    }
}

/// Guard: a chapter layout of the Word look printed the text as written before this change, and still does.
#[test]
fn a_chapter_layout_of_the_word_look_prints_the_crafted_verses_as_written_as_it_did() {
    let got: Vec<String> = word_look(&chapter(CRAFTED)).into_iter().map(|(_, t)| t).collect();
    assert_eq!(got, CRAFTED_AS_WRITTEN);
    let html = ulb_chapter_html(&chapter(CRAFTED), &UlbOptions::default());
    assert!(html.starts_with("<p class=\"ulb-chapter-num\">3</p>\n<p class=\"ulb-text\"><sup class=\"vn\">8</sup>Do not say, 'We have Abraham for our father,' for I tell you. <sup class=\"vn\">9</sup>He began to wash the disciples' feet. <sup class=\"vn\">10</sup>Twenty - five men were there. <sup class=\"vn\">11</sup>Un mot , un autre ; et la fin . <sup class=\"vn\">12</sup>one,two;three <sup class=\"vn\">13</sup>Pai<sup class=\"doc-note-caller\""), "{html}");
}

/// A whole verse layout: the rows the pipeline makes go through the interleaver, and the document's parts have the text as written.
#[test]
fn a_verse_layout_document_has_the_verses_as_written() {
    let c = chapter(CRAFTED);
    for (shape, structure) in [(Shape::Doc, "as_built"), (Shape::Look, "proposed_look")] {
        let verses: Vec<Value> = chapter_verses(&c, &NoteIds::default(), shape).iter().map(|r| if r.notes.is_empty() { json!([r.label, r.html]) } else { json!([r.label, r.html, r.notes]) }).collect();
        for strategy in ["lvo", "bvo"] {
            let input = json!({
                "request": {"assembly_strategy_kind": strategy, "document_request_source": "ui", "resource_requests": [{"lang_code": "en", "resource_type": "ulb", "book_code": "luk"}]},
                "books": {"usfm": [{"lang_code": "en", "lang_name": "English", "book_code": "luk", "national_book_name": "Luke", "resource_type_name": "Bible", "resource_type": "ulb",
                                    "chapters": [[3, {"content": "<p>chapter</p>", "verses": verses}]]}]},
                "bug_compat": "fixed", "structure": structure,
            });
            let out: Value = serde_json::from_str(&doc_interleave::run_json(&input.to_string())).unwrap();
            assert_eq!(out["ok"], json!(true), "{strategy} {structure}: {out}");
            let all: String = out["parts"].as_array().unwrap().iter().map(|p| text_of(p["content"].as_str().unwrap())).collect::<Vec<_>>().join("\n");
            for want in CRAFTED_AS_WRITTEN {
                assert!(all.contains(want), "{strategy} {structure}: `{want}` is not in the document:\n{all}");
            }
            for moved in ["father, 'for", "disciples'feet", "Twenty-five", "mot,", "one, two", "said\n"] {
                assert!(!all.contains(moved), "{strategy} {structure}: `{moved}` is in the document:\n{all}");
            }
        }
    }
}

/// Real text, one chapter: the HTML view, the Word look's chapter and the rows of a verse layout in both shapes have the same verses, each with the same letters and the
/// same spaces.
#[test]
fn luke_3_of_the_english_ulb_reads_the_same_in_the_html_view_the_word_look_and_the_verse_rows() {
    let c = chapter(LUKE_3);
    assert_eq!(c.number, 3);
    let view = html_view(&c);
    assert_eq!(view.len(), 38);
    assert_eq!(view[7], ("8".to_string(), "Therefore, produce fruits that are worthy of repentance, and do not begin to say within yourselves, 'We have Abraham for our father,' for I tell you that God is able to raise up children for Abraham from these stones.".to_string()));
    let look = word_look(&c);
    assert_eq!(view.len(), look.len());
    for (a, b) in view.iter().zip(&look) {
        assert_eq!(a, b, "the HTML view and the Word look");
    }
    for shape in [Shape::Doc, Shape::Look] {
        let rows = rows(&c, shape);
        assert_eq!(view.len(), rows.len(), "{shape:?}");
        for (a, b) in view.iter().zip(&rows) {
            assert_eq!(a, b, "the HTML view and the rows, {shape:?}");
        }
    }
    // and each is the source's line (this chapter has no note, and no verse of it is written on two lines in a way that changes a word)
    for (label, text) in &view {
        let prefix = format!("\\v {label} ");
        let at = LUKE_3.find(&prefix).unwrap_or_else(|| panic!("no \\v {label}"));
        let end = LUKE_3[at + 1..].find("\\v ").map_or(LUKE_3.len(), |e| at + 1 + e);
        let source: String = LUKE_3[at + prefix.len()..end].lines().filter(|l| l.trim() != "\\s5").map(|l| ["\\q1 ", "\\q2 ", "\\p", "\\q1", "\\q2", "\\q "].iter().fold(l.to_string(), |s, m| s.strip_prefix(m).map_or(s.clone(), str::to_string))).collect::<Vec<_>>().join(" ");
        let source = source.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        assert_eq!(text, &source, "verse {label} against the source file");
    }
}
