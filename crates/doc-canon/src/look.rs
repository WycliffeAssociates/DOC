//! The look of a Bible chapter (the ULB side): the model's chapter blocks rendered as semantic HTML classes that the
//! shared style table styles. The document pipeline (`doc-jobs`) uses it for every chapter that is not in DOC's own HTML shape.
//!
//! Classes (chosen from the look's sample document, chapters 1 and 2):
//! * `p.ulb-chapter-num`: the chapter number, a 2-line drop cap in the sample (`w:framePr dropCap`);
//! * `p.ulb-text`: running prose; verse numbers are `sup.vn`;
//! * `p.ulb-poetry-1`, `p.ulb-poetry-2`: poetry lines (`\q`/`\q1` and `\q2`), first line indent 0.5 in for level 2.
//! * `p.ulb-text` also for each row of a USFM table (`\tr`), a paragraph of its own with its cells separated by a space (the sample has no table; the text of one is
//!   not left out).
//! * `p.ulb-heading`, `p.ulb-title`, `p.ulb-reference`: the heading lines of the source, each a paragraph of its own at its place and kept with the paragraph after it: a
//!   section heading (`\s`, `\ms`), a line that belongs to the text it opens (the title of a psalm `\d`, a speaker `\sp`, a chapter description `\cd`) and a reference line
//!   (`\r`, `\mr`, `\sr`). The sample has none (its source has only the empty chunk marker `\s5`, which prints nothing); the text of one is not left out. What stands between
//!   `\c` and the chapter's first text is written above the chapter number: the number is a drop cap of the first paragraph of text, and a heading between the two would be
//!   wrapped round it.
//!
//! The sample collapses all `\p` of a run of prose into one paragraph and breaks paragraphs only at poetry;
//! that is what `UlbOptions::collapse_paragraphs` (default on) reproduces. Turning it off honours each `\p`/`\m`.

use crate::notes::{self, NoteEntry, NoteIds, Shape};
use crate::usfm::{block_has_content, heading_html, heading_kind, Block, ChapterModel, HeadingKind, Run};

#[derive(Clone, Copy, Debug)]
pub struct UlbOptions {
    /// One `p.ulb-text` per run of prose between poetry blocks (the sample), not one per `\p`.
    pub collapse_paragraphs: bool,
    /// Emit the chapter number as its own `p.ulb-chapter-num` (a drop cap in the sample).
    pub chapter_number: bool,
}

impl Default for UlbOptions {
    fn default() -> Self {
        UlbOptions { collapse_paragraphs: true, chapter_number: true }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn poetry_level(marker: &str) -> Option<u32> {
    let base = marker.trim_end_matches(|c: char| c.is_ascii_digit());
    if matches!(base, "q" | "qm" | "qr" | "qc" | "qa" | "qd") {
        let n: u32 = marker[base.len()..].parse().unwrap_or(1);
        Some(n.clamp(1, 2))
    } else {
        None
    }
}

/// A block's runs as HTML. `callers` are the markup of the block's notes in order (each stands where its note was).
fn runs_html(runs: &[Run], tab_after_first_verse: bool, callers: &[String]) -> String {
    let mut out = String::new();
    let mut first = true;
    let mut note_at = 0;
    // the previous run was a note: a space that opens the text after it is a space of the verse and is kept (the text pieces on both sides of a note were joined without one)
    let mut after_note = false;
    for r in runs {
        match r {
            Run::Verse(l) => {
                out.push_str(&format!("<sup class=\"vn\">{}</sup>", esc(&doc_look::verse_number::text(l, None))));
                if first && tab_after_first_verse {
                    out.push('\t');
                }
                after_note = false;
            }
            Run::Text(t) => {
                let collapsed: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
                if !collapsed.is_empty() {
                    if after_note && t.starts_with(char::is_whitespace) && !out.ends_with(' ') && !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&esc(&collapsed));
                }
                // keep the single space USFM puts between a text run and the next verse number
                if matches!(r, Run::Text(raw) if raw.ends_with(char::is_whitespace)) {
                    out.push(' ');
                }
                after_note = false;
            }
            Run::Note(_) => {
                out.push_str(callers.get(note_at).map_or("", String::as_str));
                note_at += 1;
                after_note = true;
            }
        }
        first = false;
    }
    out
}

/// The pieces of one printed paragraph of prose, each the text of a paragraph of the source (or of the verses after an empty chunk marker `\s5`). The source has a line
/// break where two of them meet, and the reader gives the text on both sides without it: one space stands there, as it does between a verse and the next verse number
/// inside a paragraph. No space is put in where either side already has white space.
fn join_prose(pieces: &[String]) -> String {
    let mut out = String::new();
    for p in pieces {
        if !out.is_empty() && !out.ends_with(char::is_whitespace) && !p.starts_with(char::is_whitespace) {
            out.push(' ');
        }
        out.push_str(p);
    }
    out
}

/// The class of a heading line's paragraph.
fn heading_class(marker: &str) -> &'static str {
    match heading_kind(marker) {
        HeadingKind::Section => "ulb-heading",
        HeadingKind::Title => "ulb-title",
        HeadingKind::Reference => "ulb-reference",
    }
}

/// The chapter as semantic HTML: the chapter number, the paragraphs of the text and the heading lines (section headings, the title of a psalm, reference lines), each
/// at its place in the source. Headings are objects of their own in the model: they are printed here and are in no verse's text. The notes print as [`ulb_chapter_html_with`] has them, under ids that are not unique to a
/// document (for a caller that has no document: a test, a comparison of the text).
pub fn ulb_chapter_html(c: &ChapterModel, o: &UlbOptions) -> String {
    ulb_chapter_html_with(c, o, &NoteIds::default())
}

/// [`ulb_chapter_html`] for a document: the callers stand where the notes were (`sup.doc-note-caller`, a link to the note) and the notes follow the chapter's text, one
/// `p.doc-note` each, footnotes first and then cross references ([`notes`]). `ids` make the links unique in the whole document.
pub fn ulb_chapter_html_with(c: &ChapterModel, o: &UlbOptions, ids: &NoteIds) -> String {
    let entries: Vec<NoteEntry<'_>> = notes::entries(c);
    let mut callers: Vec<Vec<String>> = vec![Vec::new(); c.blocks.len()];
    for e in &entries {
        callers[e.block].push(notes::caller_html(e, c.number, ids, Shape::Look));
    }
    let mut out = String::new();
    let heading = |bi: usize, marker: &str, runs: &[Run], out: &mut String| {
        // a heading with no text and no note (the chunk marker `\s5`) prints nothing
        let html = heading_html(runs, &callers[bi]);
        if !html.is_empty() {
            out.push_str(&format!("<p class=\"{}\">{html}</p>\n", heading_class(marker)));
        }
    };
    // the headings between `\c` and the chapter's first text stand above the chapter number (a drop cap of that text); in a chapter with no text they follow the number
    let lead = c.blocks.iter().position(|b| matches!(b, Block::Para { .. }) && block_has_content(b)).unwrap_or(0);
    for (bi, b) in c.blocks.iter().enumerate().take(lead) {
        if let Block::Heading { marker, runs, .. } = b {
            heading(bi, marker, runs, &mut out);
        }
    }
    if o.chapter_number {
        out.push_str(&format!("<p class=\"ulb-chapter-num\">{}</p>\n", c.number));
    }
    // A chapter that has verses and no paragraphs is a chapter of a book whose structure was not read (`book-structure-not-read`): its text is its list of verses, each
    // under its label as written, in one paragraph. This is the text DOC's own HTML and the verse layouts print for it; without it the chapter is its number alone.
    if c.blocks.is_empty() && !c.verses.is_empty() {
        let verses: Vec<String> = c.verses.iter().map(|v| format!("<sup class=\"vn\">{}</sup>{}", esc(&doc_look::verse_number::text(&v.label, None)), esc(v.text.trim()))).collect();
        out.push_str(&format!("<p class=\"ulb-text\">{}</p>\n", verses.join(" ")));
        return out;
    }
    let mut prose: Vec<String> = Vec::new();
    let flush = |prose: &mut Vec<String>, out: &mut String| {
        if !prose.is_empty() {
            out.push_str(&format!("<p class=\"ulb-text\">{}</p>\n", join_prose(prose).trim()));
            prose.clear();
        }
    };
    for (bi, b) in c.blocks.iter().enumerate() {
        let (marker, runs) = match b {
            Block::Para { marker, runs } => (marker, runs),
            Block::Heading { marker, runs, .. } => {
                // a heading is a line of its own: it ends the paragraph before it, and the text after it starts a new one (those above the chapter number are written)
                if bi >= lead && block_has_content(b) {
                    flush(&mut prose, &mut out);
                    heading(bi, marker, runs, &mut out);
                }
                continue;
            }
        };
        // `\b` is a blank line and USFM gives it no text. Real Bibles write text on its line, or a verse after it (Micah 7:8, Matthew 10:36 and Revelation 7:15 of the
        // English ULB, Deuteronomy 4:5-6 of the Indonesian AYT): the reader keeps that text in the verse, so it is text of the chapter and is printed. The paragraph takes
        // the style of the text it stands in: where the paragraph with text before it is poetry it is a line of poetry, of the first level (the line that opens a
        // stanza); else it is what a `\p` with the same text is, and the break between the two paragraphs is the blank line. The look has no style for a blank line,
        // so a `\b` with nothing on it prints nothing, as before.
        let marker: &str = if marker == "b" {
            if !block_has_content(b) {
                continue;
            }
            let before = c.blocks[..bi].iter().rev().find_map(|x| match x {
                Block::Para { marker, .. } if marker != "b" && block_has_content(x) => Some(marker.as_str()),
                _ => None,
            });
            if before.is_some_and(|m| poetry_level(m).is_some()) {
                "q1"
            } else {
                "p"
            }
        } else {
            marker
        };
        if let Some(level) = poetry_level(marker) {
            flush(&mut prose, &mut out);
            out.push_str(&format!("<p class=\"ulb-poetry-{level}\">{}</p>\n", runs_html(runs, true, &callers[bi]).trim_end()));
            continue;
        }
        let html = runs_html(runs, false, &callers[bi]);
        if html.trim().is_empty() {
            continue;
        }
        // a row of a table is a line of its own: it is not run into the prose before it, and the prose after it starts a new paragraph
        if marker == crate::usfm::TABLE_ROW {
            flush(&mut prose, &mut out);
            out.push_str(&format!("<p class=\"ulb-text\">{}</p>\n", html.trim()));
            continue;
        }
        // The sample (and DOC's sidecar) break a paragraph only where a `\p` starts text that continues the
        // previous verse (`\p` + text, no verse number): `\p` followed by a verse number merges into the
        // running paragraph (measured: chapter 1, verse 6, and chapter 2's seven `\p`)
        let starts_with_verse = runs.iter().find(|r| !matches!(r, Run::Text(t) if t.trim().is_empty())).is_some_and(|r| matches!(r, Run::Verse(_)));
        if marker.is_empty() || (o.collapse_paragraphs && (starts_with_verse || prose.is_empty())) {
            prose.push(html);
        } else {
            flush(&mut prose, &mut out);
            prose.push(html);
            if !o.collapse_paragraphs {
                flush(&mut prose, &mut out);
            }
        }
    }
    flush(&mut prose, &mut out);
    out.push_str(&notes::chapter_notes_html(c, ids, Shape::Look));
    out
}
