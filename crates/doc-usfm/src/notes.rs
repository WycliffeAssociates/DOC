//! Footnotes and cross references in a Bible (DOC) document.
//!
//! Python's DOC prints them in the layouts that use whole chapters: a caller in the verse, the note text in a block after the chapter (the .NET sidecar writes
//! `sup.caller` in the verse and `div.footnotes` after the chapter's `div`; DOC keeps that HTML as the chapter's content). In the verse layouts Python prints the
//! caller and loses the note (the block is outside every verse span). DOC on this platform prints both: the caller where the note stood and, in a chapter layout, the
//! notes after the chapter's text; in a verse layout, each verse's own notes under the verse (decision of 2026-12-08).
//!
//! **STET and Passages do not print notes** (settled): they read [`crate::usfm::VerseModel::text`], which has none; nothing here touches it.
//!
//! What this module decides:
//! * **The caller text** is Python's (the sidecar's): `+` is the note's number, which is its position (1, 2, 3, ...) among the chapter's notes of its kind (footnotes, and
//!   cross references on a count of their own; a `-` or a character written in the source still takes its place in the count: `+ - +` reads `1`, empty, `3`), `-` is empty,
//!   any other character is written as it is. The count starts again at each chapter. `\fe` and `\ef` count as footnotes and `\ex` as a cross reference; the sidecar renders
//!   none of the three (it breaks the chapter), so that is a named difference.
//! * **The ids are unique in the whole document**: Python's restart at 1 in each chapter (DOC calls the sidecar once per chapter), so a caller in chapter 2 jumped to the note of
//!   chapter 1 in Word. Here an id is `footnote-caller-` or `footnote-target-`, then the language, resource type and book, the chapter and the note's position in the chapter.
//! * **Two shapes**: [`Shape::Doc`] is the sidecar's markup (`sup.caller`, `div.footnotes`, `span.cross-ref`; DOC's own HTML and its stylesheet), [`Shape::Look`] the
//!   semantic classes of the proposed look (`sup.doc-note-caller`, `p.doc-note`; the style table gives each its Word style and its CSS rule). The links are `a.doc-xref`: the
//!   existing rule of the cross-reference links (no colour and no underline), so a caller is not blue in Word.
//! * **Cross references are not linked** (Python does not link them): their caller is text, and the note under the chapter begins with the same caller.

use crate::usfm::{block_has_content, escape, heading_html, heading_kind, text_as_written, Block, ChapterModel, HeadingKind, Note, NotePart, Run, VerseModel, VerseSpacing};

/// Which markup a note is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The sidecar's markup, for DOC's own HTML.
    Doc,
    /// The proposed look's classes, for the Word file and the PDF.
    Look,
}

/// What makes the ids of a document's notes unique: the language, resource type and book of the USFM they are in, and the chapter and position written by the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteIds {
    prefix: String,
}

impl NoteIds {
    /// `NoteIds::new(&["en", "ulb", "mrk"])`: each part lower-cased, every character outside `a-z0-9` made a `-`.
    pub fn new(parts: &[&str]) -> NoteIds {
        let clean = |s: &str| -> String { s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect() };
        NoteIds { prefix: parts.iter().map(|p| clean(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-") }
    }
    fn id(&self, kind: &str, chapter: u32, index: usize) -> String {
        if self.prefix.is_empty() {
            format!("footnote-{kind}-{chapter}-{index}")
        } else {
            format!("footnote-{kind}-{}-{chapter}-{index}", self.prefix)
        }
    }
    /// The id of the caller in the text.
    pub fn caller(&self, chapter: u32, index: usize) -> String {
        self.id("caller", chapter, index)
    }
    /// The id of the note under the text.
    pub fn target(&self, chapter: u32, index: usize) -> String {
        self.id("target", chapter, index)
    }
}

/// A note of a chapter with what the renderers need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteEntry<'a> {
    /// Where it stands: the block of the chapter and the run in it.
    pub block: usize,
    pub run: usize,
    /// 1-based position among all the chapter's notes (the id's number).
    pub index: usize,
    /// 1-based position among the chapter's notes of its kind (footnotes, or cross references).
    pub ordinal: usize,
    /// The index in the chapter's verses of the verse the note stands in (a note before the first verse belongs to it); `None` in a chapter with no verse.
    pub verse: Option<usize>,
    /// The note stands in a heading line, not in a verse's text.
    pub in_heading: bool,
    /// What the caller shows: the number, nothing or the character written.
    pub shown: String,
    pub note: &'a Note,
}

/// The caller text: `+` the note's position among the chapter's notes of its kind, `-` nothing, any other character as written.
pub fn caller_text(caller: &str, ordinal: usize) -> String {
    match caller.trim() {
        "+" => ordinal.to_string(),
        "-" => String::new(),
        other => other.to_string(),
    }
}

/// The verse index for a `Run::Verse(label)`: the next verse in order when its label is the one read, else the first with that label, else the next.
fn locate(verses: &[VerseModel], next: &mut usize, label: &str) -> usize {
    let at = if verses.get(*next).is_some_and(|v| v.label == label) { *next } else { verses.iter().position(|v| v.label == label).unwrap_or(*next) };
    *next = at + 1;
    at
}

/// The notes of a chapter in source order, for a chapter layout: the notes of its text and of its heading lines (a heading is printed there, so its note is too).
pub fn entries(c: &ChapterModel) -> Vec<NoteEntry<'_>> {
    entries_of(c, true)
}

/// The notes of a chapter's verses in source order, for a verse layout: a heading is not printed there, so its notes are not counted and not listed.
pub fn verse_entries(c: &ChapterModel) -> Vec<NoteEntry<'_>> {
    entries_of(c, false)
}

fn entries_of(c: &ChapterModel, headings: bool) -> Vec<NoteEntry<'_>> {
    let (mut out, mut foot, mut xref) = (Vec::new(), 0usize, 0usize);
    let (mut next, mut cur): (usize, Option<usize>) = (0, None);
    let mut pre: Vec<usize> = Vec::new(); // entries before the first verse
    for (bi, b) in c.blocks.iter().enumerate() {
        let runs = match b {
            Block::Para { runs, .. } => runs,
            Block::Heading { runs, .. } if headings => runs,
            Block::Heading { .. } => continue,
        };
        for (ri, r) in runs.iter().enumerate() {
            match r {
                Run::Verse(l) => cur = Some(locate(&c.verses, &mut next, l)),
                Run::Note(n) => {
                    let ordinal = if n.is_cross_reference() {
                        xref += 1;
                        xref
                    } else {
                        foot += 1;
                        foot
                    };
                    if cur.is_none() {
                        pre.push(out.len());
                    }
                    out.push(NoteEntry { block: bi, run: ri, index: out.len() + 1, ordinal, verse: cur, in_heading: matches!(b, Block::Heading { .. }), shown: caller_text(&n.caller, ordinal), note: n });
                }
                Run::Text(_) => {}
            }
        }
    }
    if !c.verses.is_empty() {
        for i in pre {
            out[i].verse = Some(0);
        }
    }
    out
}

fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The pieces of a verse's text between its notes, and for each note whether white space stands before it and after it.
pub(crate) type VerseCut = (Vec<String>, Vec<(bool, bool)>);

/// For each verse of the chapter, its text cut at its notes ([`VerseModel::note_pieces`]) and the white space beside each note ([`VerseModel::note_spaces`]): both empty
/// for a verse with no note.
pub(crate) fn verse_pieces(blocks: &[Block], verses: &[VerseModel]) -> Vec<VerseCut> {
    struct Acc {
        pieces: Vec<String>,
        buf: String,
    }
    let mut out: Vec<VerseCut> = vec![(Vec::new(), Vec::new()); verses.len()];
    let finish = |acc: Acc, at: usize, out: &mut Vec<VerseCut>| {
        let Acc { mut pieces, buf } = acc;
        if pieces.is_empty() {
            return;
        }
        pieces.push(buf);
        // the white space the source has beside each note, read before the pieces are trimmed
        let mut spaces: Vec<(bool, bool)> = pieces.windows(2).map(|w| (w[0].ends_with(char::is_whitespace), w[1].starts_with(char::is_whitespace))).collect();
        let mut pieces: Vec<String> = pieces.iter().map(|p| collapse(p)).collect();
        // the pieces must be the verse's text as the mask reads it; if not, the whole text is the first piece and the notes follow it
        if let Some(v) = verses.get(at) {
            if squeeze(&pieces.concat()) != squeeze(&v.text) {
                let n = pieces.len();
                pieces = std::iter::once(v.text.clone()).chain(std::iter::repeat_n(String::new(), n - 1)).collect();
                spaces = Vec::new();
            }
            out[at] = (pieces, spaces);
        }
    };
    let mut next = 0usize;
    let mut pre_notes = 0usize;
    let mut cur: Option<(usize, Acc)> = None;
    for b in blocks {
        let Block::Para { runs, .. } = b else { continue };
        // a paragraph break is a space in the verse's text
        if let Some((_, acc)) = cur.as_mut() {
            // (also straight after a note, where the piece is still empty: the break is then the white space after that note)
            if (!acc.buf.is_empty() || !acc.pieces.is_empty()) && !acc.buf.ends_with(char::is_whitespace) {
                acc.buf.push(' ');
            }
        }
        for r in runs {
            match r {
                Run::Verse(l) => {
                    if let Some((at, acc)) = cur.take() {
                        finish(acc, at, &mut out);
                    }
                    let at = locate(verses, &mut next, l);
                    cur = Some((at, Acc { pieces: vec![String::new(); std::mem::take(&mut pre_notes)], buf: String::new() }));
                }
                Run::Text(t) => {
                    if let Some((_, acc)) = cur.as_mut() {
                        acc.buf.push_str(t);
                    }
                }
                Run::Note(_) => match cur.as_mut() {
                    Some((_, acc)) => acc.pieces.push(std::mem::take(&mut acc.buf)),
                    None => pre_notes += 1,
                },
            }
        }
    }
    if let Some((at, acc)) = cur.take() {
        finish(acc, at, &mut out);
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
// Markup
// ---------------------------------------------------------------------------------------------------------------------

/// The class of the bold reference at the head of a note (`<b class="doc-note-ref">1:2</b>`): digits and a colon, which a right-to-left part fences like a verse number.
pub const NOTE_REF_CLASS: &str = "doc-note-ref";

fn caller_class(shape: Shape) -> &'static str {
    match shape {
        Shape::Doc => "caller",
        Shape::Look => "doc-note-caller",
    }
}

/// The caller as it stands in the text. A footnote's caller is a link to its note; a cross reference's is text. In the look an empty caller (`\f -`) writes nothing.
pub fn caller_html(e: &NoteEntry<'_>, chapter: u32, ids: &NoteIds, shape: Shape) -> String {
    let class = caller_class(shape);
    if e.shown.is_empty() && shape == Shape::Look {
        return String::new();
    }
    if e.note.is_cross_reference() {
        return format!("<sup class=\"{class}\">{}</sup>", escape(&e.shown));
    }
    format!("<sup class=\"{class}\" id=\"{}\"><a class=\"doc-xref\" href=\"#{}\">{}</a></sup>", ids.caller(chapter, e.index), ids.target(chapter, e.index), escape(&e.shown))
}

/// The caller at the head of the note under the text: for a footnote a link back to the caller in the text.
fn target_html(e: &NoteEntry<'_>, chapter: u32, ids: &NoteIds, shape: Shape) -> String {
    let class = caller_class(shape);
    if e.shown.is_empty() && shape == Shape::Look {
        return String::new();
    }
    if e.note.is_cross_reference() {
        return format!("<sup class=\"{class}\">{}</sup>", escape(&e.shown));
    }
    format!("<sup class=\"{class}\" id=\"{}\"><a class=\"doc-xref\" href=\"#{}\">{}</a></sup>", ids.target(chapter, e.index), ids.caller(chapter, e.index), escape(&e.shown))
}

/// What a part of a note is written as: the reference (`\fr`, `\xo`) in bold, a quotation or alternate translation (`\fq`, `\fqa`, `\xq`) in italic, every other part as plain text.
fn part_html(p: &NotePart, shape: Shape) -> Option<String> {
    let t = collapse(&p.text);
    if t.is_empty() {
        return None;
    }
    let t = escape(&t);
    Some(match (p.marker.as_str(), shape) {
        ("fr" | "xo", Shape::Doc) => format!("<b> {t} </b>"),
        ("fr" | "xo", Shape::Look) => format!("<b class=\"{NOTE_REF_CLASS}\">{t}</b>"),
        ("fq" | "fqa", Shape::Doc) => format!("<span class=\"footnote-alternate-translation\">{t}</span>"),
        ("xq", Shape::Doc) => format!("<span class=\"cross-ref-quote\">{t}</span>"),
        ("fq" | "fqa" | "xq", Shape::Look) => format!("<i>{t}</i>"),
        _ => t,
    })
}

fn body_html(n: &Note, shape: Shape) -> String {
    n.parts.iter().filter_map(|p| part_html(p, shape)).collect::<Vec<_>>().join(" ")
}

/// One note under the text.
fn note_html(e: &NoteEntry<'_>, chapter: u32, ids: &NoteIds, shape: Shape) -> String {
    let head = target_html(e, chapter, ids, shape);
    let body = body_html(e.note, shape);
    match shape {
        Shape::Look => {
            let sep = if head.is_empty() || body.is_empty() { "" } else { " " };
            format!("<p class=\"doc-note\">{head}{sep}{body}</p>\n")
        }
        Shape::Doc if e.note.is_cross_reference() => format!("<span class=\"cross-ref\">\n{head}\n{body}\n </span>\n"),
        Shape::Doc => format!("<div class=\"footnotes\">\n{head}{body}\n</div>\n"),
    }
}

/// The notes of some entries under the text: footnotes first, then cross references, as Python's block is. `rules` adds the sidecar's `hr` before and after the
/// footnotes and before the cross references ([`Shape::Doc`] only: the look has no rule).
fn block_html(list: &[&NoteEntry<'_>], chapter: u32, ids: &NoteIds, shape: Shape, rules: bool) -> String {
    let mut out = String::new();
    let (xrefs, foots): (Vec<&NoteEntry<'_>>, Vec<&NoteEntry<'_>>) = list.iter().copied().partition(|e| e.note.is_cross_reference());
    let hr = |out: &mut String| {
        if rules && shape == Shape::Doc {
            out.push_str("<hr/>\n");
        }
    };
    if !foots.is_empty() {
        hr(&mut out);
        for e in foots {
            out.push_str(&note_html(e, chapter, ids, shape));
        }
        hr(&mut out);
    }
    if !xrefs.is_empty() {
        hr(&mut out);
        for e in xrefs {
            out.push_str(&note_html(e, chapter, ids, shape));
        }
    }
    out
}

/// The block of notes that follows a chapter's text in a chapter layout; empty when the chapter has no note.
pub fn chapter_notes_html(c: &ChapterModel, ids: &NoteIds, shape: Shape) -> String {
    let es = entries(c);
    let list: Vec<&NoteEntry<'_>> = es.iter().collect();
    block_html(&list, c.number, ids, shape, true)
}

/// A piece of a verse's text after a caller, tidied the way Python tidies it (`_normalize_verse_interior`, [`crate::usfm::doc_interior`], which is for one caller-free
/// run): the caller stands where `\u{1}` is while the text is tidied, so a full stop that follows it loses the space before it, as it does in Python's markup.
#[cfg(feature = "python-parity-oracle")]
fn after_caller(caller: &str, piece: &str) -> String {
    escape(&crate::usfm::doc_interior(&format!("\u{1}\n{piece}"))).replace('\u{1}', caller)
}

/// The inside of a verse span: the text with a caller where each note stood.
///
/// As written (every document): the pieces and the callers follow each other with a space only where the source has white space beside the note
/// ([`VerseModel::note_spaces`]): `Pai\f + ...\f*.` is `Pai`, the caller, `.`. As built (the comparison with Python, which cuts the verse at each caller, tidies each
/// piece and joins the pieces with a line break): the same, piece by piece, so a caller has a line break before it wherever it stands.
fn verse_inner(v: &VerseModel, es: &[&NoteEntry<'_>], chapter: u32, ids: &NoteIds, shape: Shape, marker: bool, spacing: VerseSpacing) -> String {
    // what of the designator is text and not label (`Ɖeka ` of `\v 14Ɖeka`; nothing for a label such as `5a`)
    let printed = v.printed_text();
    let lead = &printed[..printed.len() - v.text.len()];
    // the cut of the text at the notes; when it does not fit the notes (it always does for a chapter the reader made) the whole text comes first and the callers follow it
    let fits = v.note_pieces.len() == es.len() + 1;
    let pieces: Vec<&str> = if fits { v.note_pieces.iter().map(String::as_str).collect() } else { std::iter::once(v.text.as_str()).chain(std::iter::repeat_n("", es.len())).collect() };
    let number = if marker { format!("<sup class=\"versemarker\">{}</sup>", escape(v.printed_label())) } else { String::new() };
    #[cfg(feature = "python-parity-oracle")]
    if spacing == VerseSpacing::AsBuilt {
        let first = escape(&crate::usfm::doc_interior(&format!("{lead}{}", pieces[0])));
        let mut parts: Vec<String> = vec![format!("{number}{first}")];
        for (i, e) in es.iter().enumerate() {
            parts.push(after_caller(&caller_html(e, chapter, ids, shape), pieces[i + 1]));
        }
        return parts.join("\n");
    }
    let _ = spacing;
    let spaces: &[(bool, bool)] = if fits && v.note_spaces.len() == es.len() { &v.note_spaces } else { &[] };
    // the text and the callers of the verse, without its number: a space is written once, and not at either end
    let mut inner = escape(&text_as_written(&format!("{lead}{}", pieces[0])));
    let space = |inner: &mut String| {
        if !inner.is_empty() && !inner.ends_with(' ') {
            inner.push(' ');
        }
    };
    for (i, e) in es.iter().enumerate() {
        let (before, after) = spaces.get(i).copied().unwrap_or((false, false));
        if before {
            space(&mut inner);
        }
        inner.push_str(&caller_html(e, chapter, ids, shape));
        if after {
            space(&mut inner);
        }
        inner.push_str(&escape(&text_as_written(pieces[i + 1])));
    }
    format!("{number}{}", inner.trim_end_matches(' '))
}

/// One verse for a verse layout: its label as the document prints it ([`VerseModel::printed_label`]: `5a` as written; the notes of verse 5 still find the row, because a
/// label is keyed by its number, `doc_model::model::VerseLabel`), its HTML (a verse span as ever; the callers where the notes stood) and the HTML of its notes (empty when it has none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerseRow {
    pub label: String,
    pub html: String,
    pub notes: String,
}

/// The verses of a chapter as rows for the verse layouts, the text as written. A verse with no note is exactly [`crate::usfm::verse_html`] of its text.
pub fn chapter_verses(c: &ChapterModel, ids: &NoteIds, shape: Shape) -> Vec<VerseRow> {
    chapter_verses_with(c, ids, shape, VerseSpacing::AsWritten)
}

/// [`chapter_verses`] under a spacing rule.
pub fn chapter_verses_with(c: &ChapterModel, ids: &NoteIds, shape: Shape, spacing: VerseSpacing) -> Vec<VerseRow> {
    let es = verse_entries(c);
    c.verses
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let mine: Vec<&NoteEntry<'_>> = es.iter().filter(|e| e.verse == Some(i)).collect();
            if mine.is_empty() {
                return VerseRow { label: v.printed_label().to_string(), html: crate::usfm::verse_html_with(v.printed_text(), spacing), notes: String::new() };
            }
            VerseRow {
                label: v.printed_label().to_string(),
                html: format!("<span class=\"verse\">\n{}\n</span>", verse_inner(v, &mine, c.number, ids, shape, false, spacing)),
                notes: block_html(&mine, c.number, ids, shape, false),
            }
        })
        .collect()
}

/// The class of a heading line's `div` in DOC's own HTML (`data/templates/html/header_enclosing.html` styles the three).
fn heading_class_doc(marker: &str) -> &'static str {
    match heading_kind(marker) {
        HeadingKind::Section => "doc-heading",
        HeadingKind::Title => "doc-heading-title",
        HeadingKind::Reference => "doc-heading-reference",
    }
}

/// The heading lines of a chapter that print something, for DOC's own HTML, in source order: for each, the index of the verse it follows (`None`: it stands before the
/// chapter's first verse) and its `div`. This shape is made from the verse list, so a heading has its place between two verses; one written inside a verse follows that verse.
fn heading_divs(c: &ChapterModel, es: &[NoteEntry<'_>], ids: &NoteIds) -> Vec<(Option<usize>, String)> {
    let mut out = Vec::new();
    let (mut next, mut cur): (usize, Option<usize>) = (0, None);
    for (bi, b) in c.blocks.iter().enumerate() {
        match b {
            Block::Para { runs, .. } => {
                for r in runs {
                    if let Run::Verse(l) = r {
                        cur = Some(locate(&c.verses, &mut next, l));
                    }
                }
            }
            Block::Heading { marker, runs, .. } if block_has_content(b) => {
                let callers: Vec<String> = es.iter().filter(|e| e.block == bi).map(|e| caller_html(e, c.number, ids, Shape::Doc)).collect();
                out.push((cur, format!("<div class=\"{}\">{}</div>\n", heading_class_doc(marker), heading_html(runs, &callers))));
            }
            Block::Heading { .. } => {}
        }
    }
    out
}

/// `USFMChapter.content` for DOC's own HTML: [`crate::usfm::chapter_html_plain`] with the callers in the verses, the block of notes after the chapter's `div`
/// (the sidecar's shape) and the heading lines of the source (section headings, the title of a psalm, reference lines), each a `div` of its own between the verses:
/// what stands before the first verse is above the chapter number (the number is floated beside the first verse), and a heading is not inside the `p` that holds the
/// verses of a chapter with a `\p`. A chapter with no note and no heading is exactly `chapter_html_plain`. The verse text is as written.
pub fn chapter_html_doc(c: &ChapterModel, ids: &NoteIds) -> String {
    chapter_html_doc_with(c, ids, VerseSpacing::AsWritten)
}

/// [`chapter_html_doc`] under a spacing rule.
pub fn chapter_html_doc_with(c: &ChapterModel, ids: &NoteIds, spacing: VerseSpacing) -> String {
    let es = entries(c);
    let heads = heading_divs(c, &es, ids);
    if es.is_empty() && heads.is_empty() {
        return crate::usfm::chapter_html_plain_with(c.number, &c.verses, c.has_p, spacing);
    }
    let mut out = String::from("<div class=\"chapter\">\n");
    for (_, div) in heads.iter().filter(|(after, _)| after.is_none()) {
        out.push_str(div);
    }
    out.push_str(&format!("<span class=\"chaptermarker\">{}</span>\n{}", c.number, if c.has_p { "<p>\n" } else { "" }));
    // the `p` of a chapter with a `\p` is closed before a heading and opened again for the verses after it
    let mut p_open = c.has_p;
    for (i, v) in c.verses.iter().enumerate() {
        if c.has_p && !p_open {
            out.push_str("<p>\n");
            p_open = true;
        }
        let mine: Vec<&NoteEntry<'_>> = es.iter().filter(|e| e.verse == Some(i) && !e.in_heading).collect();
        if mine.is_empty() {
            out.push_str(&format!("<span class=\"verse\">\n<sup class=\"versemarker\">{}</sup>{}\n</span>\n", escape(v.printed_label()), escape(&spacing.text(v.printed_text()))));
        } else {
            out.push_str(&format!("<span class=\"verse\">\n{}\n</span>\n", verse_inner(v, &mine, c.number, ids, Shape::Doc, true, spacing)));
        }
        for (_, div) in heads.iter().filter(|(after, _)| *after == Some(i)) {
            if p_open {
                out.push_str("</p>\n");
                p_open = false;
            }
            out.push_str(div);
        }
    }
    out.push_str(if p_open { "</p>\n</div>\n" } else { "</div>\n" });
    let all: Vec<&NoteEntry<'_>> = es.iter().collect();
    out.push_str(&block_html(&all, c.number, ids, Shape::Doc, true));
    out
}
