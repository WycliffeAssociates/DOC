//! Filling the verse model from the USFM model (the kitchen's onion): the chapter's paragraph blocks, cut at verse numbers.

use doc_usfm::usfm::{doc_interior, text_as_written, ChapterModel, UsfmModel};

use crate::compat::Compat;
use crate::source::NOTE_GAP;
use crate::model::{BookVerses, ChapterVerses, Line, LineKind, VerseText};

/// `q`, `q1`, `qm2`, `qr`, ... are poetry; `li`, `li1`, `lim` are list items; every other paragraph marker is prose.
fn kind_and_level(marker: &str) -> (LineKind, u8) {
    let base = marker.trim_end_matches(|c: char| c.is_ascii_digit());
    let level = marker[base.len()..].parse::<u8>().unwrap_or(1);
    match base {
        "q" | "qm" | "qr" | "qc" | "qa" | "qd" => (LineKind::Poetry, level),
        "li" | "lim" | "lh" | "lf" => (LineKind::List, level),
        _ => (LineKind::Prose, 0),
    }
}

fn new_line(marker: &str) -> Line {
    let (kind, level) = kind_and_level(marker);
    Line { kind, marker: marker.to_string(), level, text: String::new() }
}

/// The text of one piece of a verse. The product prints it as the source writes it (`tight_word_markup` on: [`text_as_written`], the rule a DOC document follows: only the
/// layout of the source file is set aside, a line break is a space and a run of spaces is one space). As built it is DOC's `_normalize_verse_interior` ([`doc_interior`]: no
/// space around a hyphen, none before `,` `;` `.`, one after `,` `;`, none after an apostrophe), which the comparisons with DOC's Python read.
fn piece_text(text: &str, compat: &Compat) -> String {
    if compat.tight_word_markup {
        text_as_written(text)
    } else {
        doc_interior(text).trim().to_string()
    }
}

/// The lines of one verse, `rest` (the designator's remainder, empty for none) at the start of the first.
///
/// What the sidecar's cleaning does to the text is done only as built: the verse is cut at the note gaps (`source::NOTE_GAP`, which the source pre-pass puts in only
/// when `tight_notes` is off, so a U+E000 the source itself has is text and stays) and the spaces are moved ([`piece_text`], `tight_word_markup` off).
fn lines_of(v: &doc_usfm::usfm::VerseModel, rest: &str, compat: &Compat) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for (i, seg) in v.segments.iter().filter(|s| s.marker != "qa").enumerate() {
        let mut line = new_line(&seg.marker);
        if i == 0 && !rest.is_empty() {
            line.text.push_str(rest);
            line.text.push(' ');
        }
        line.text.push_str(&seg.text);
        // DOC's cleaning cuts the verse where a note caller was and normalises each piece alone (`source::NOTE_GAP`)
        line.text = if compat.tight_notes {
            piece_text(&line.text, compat)
        } else {
            line.text.split(NOTE_GAP).map(|p| piece_text(p, compat)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
        };
        if !line.text.is_empty() {
            lines.push(line);
        }
    }
    if lines.is_empty() && !rest.is_empty() {
        let mut line = new_line("");
        line.text = rest.to_string();
        lines.push(line);
    }
    lines
}

/// One chapter's verses as lines: the pieces the USFM model cut each verse into at its paragraph markers (`VerseModel::segments`, the
/// text as the mask reads it, so the spaces between character-styled words stay), each as the source writes it ([`piece_text`]; as built, normalised the way DOC's
/// `_normalize_verse_interior` does). `\qa` pieces (the acrostic headings of Psalm 119, `ALEPH`) are not part of the verse. The headings
/// the model attached to a verse stay apart as `headings`.
pub fn chapter_from_usfm(ch: &ChapterModel, compat: &Compat) -> ChapterVerses {
    let verses = ch
        .verses
        .iter()
        .map(|v| {
            // A bridge written with an en dash or an em dash (`3–4`): the parser read no verse numbers for it, and DOC's path keys it by its first number with `–4` in
            // front of the text. It is the bridge 3 to 4: its label is the one written, its numbers are the two of the label, and its text has no remainder, so a
            // reference to either number finds it as it finds a bridge written with a hyphen. This needs both the bridge rule and the label as written (the product has
            // both): with either off the verse stays what it was.
            if compat.bridge_aware_lookup && compat.label_as_written {
                if let Some((first, last)) = doc_usfm::usfm::dash_bridge(&v.label) {
                    return VerseText { label: v.label.clone(), written: v.label.clone(), first, last, glued: false, lines: lines_of(v, "", compat), bare_lines: None, headings: v.headings_after.clone() };
                }
            }
            // the designator's remainder (`14Ɖeka`) goes in front of the verse text, as DOC's path has it
            let rest = v.text_doc.strip_suffix(v.text.as_str()).unwrap_or("").trim();
            // the lines with the designator's remainder in front (DOC's path) and, for a verse that has one, without it (the label is then printed as written)
            let lines = lines_of(v, rest, compat);
            let bare_lines = (!rest.is_empty()).then(|| lines_of(v, "", compat));
            VerseText { label: v.label_doc.clone(), written: v.label.clone(), first: v.first, last: v.last, glued: v.glued, lines, bare_lines, headings: v.headings_after.clone() }
        })
        .collect();
    ChapterVerses { number: ch.number, verses }
}

impl BookVerses {
    /// The verses of a whole book from its USFM model, read under the `compat` the source was prepared with (`source::for_compat`).
    pub fn from_usfm(model: &UsfmModel, compat: &Compat) -> BookVerses {
        BookVerses { book: model.book.clone(), chapters: model.chapters.iter().map(|c| chapter_from_usfm(c, compat)).collect() }
    }
}
