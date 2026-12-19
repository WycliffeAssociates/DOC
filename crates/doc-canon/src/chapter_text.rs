//! A guard on the chapter text of the Word look ([`crate::look`]): what the look prints for a chapter is compared with what the chapter's source text is.
//!
//! Two things are read. **Printed**: the HTML the look made for the chapter, as the Word file and the PDF get it, with the chapter number, the verse numbers, the note
//! callers and the notes set aside. **Expected**: the chapter's list of verses (what a verse layout, STET and Passages print), the text the source has before the
//! chapter's first verse, the headings of an acrostic (`\\qa`, lines that belong to no verse) and its heading lines. Of both only the letters and the digits are kept, in
//! order: white space and punctuation are not compared, so the guard does not speak about a space or a comma. The heading lines are compared apart from the text (a
//! heading can stand in the middle of a verse, where the list of verses has the whole verse first).
//!
//! The guard observes and reports. It changes nothing in the document: where the two differ the job says so in one quiet finding for the book
//! (`chapter_text_differs`, `doc-jobs`). One pass over the HTML and one over the chapter: linear in the size of the chapter.

use crate::usfm::{block_has_content, Block, ChapterModel, Run};

/// The letters and digits of a chapter, in order: of its text, and of its heading lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Letters {
    pub text: String,
    pub headings: String,
}

fn push_letters(out: &mut String, text: &str) {
    out.extend(text.chars().filter(|c| c.is_alphanumeric()));
}

/// What one paragraph of the look is to the guard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Heading,
    /// The chapter number and the notes: not the chapter's text.
    Aside,
}

fn kind_of(open_tag: &str) -> Kind {
    let class = open_tag.split_once("class=\"").and_then(|(_, rest)| rest.split_once('"')).map_or("", |(c, _)| c);
    match class {
        "ulb-heading" | "ulb-title" | "ulb-reference" => Kind::Heading,
        c if c == "ulb-text" || c.starts_with("ulb-poetry-") => Kind::Text,
        _ => Kind::Aside,
    }
}

/// The letters the look prints for a chapter, from its HTML ([`crate::look::ulb_chapter_html_with`]): the paragraphs of text and the heading lines. A `sup` (a verse
/// number or the caller of a note) is not text, and neither is the chapter number or a note's paragraph.
pub fn printed(look_html: &str) -> Letters {
    let mut out = Letters::default();
    let mut kind = Kind::Aside;
    let mut in_sup = 0usize;
    let mut rest = look_html;
    while !rest.is_empty() {
        let Some(at) = rest.find(['<', '&']) else {
            break;
        };
        let (text, tail) = rest.split_at(at);
        if in_sup == 0 {
            match kind {
                Kind::Text => push_letters(&mut out.text, text),
                Kind::Heading => push_letters(&mut out.headings, text),
                Kind::Aside => {}
            }
        }
        if tail.starts_with('&') {
            // a character reference (`&amp;`, `&lt;`, `&gt;`): a sign, not a letter
            rest = tail.find(';').map_or("", |end| &tail[end + 1..]);
            continue;
        }
        let Some(end) = tail.find('>') else {
            break;
        };
        let tag = &tail[1..end];
        if tag.starts_with("p ") || tag == "p" {
            kind = kind_of(tag);
        } else if tag == "/p" {
            kind = Kind::Aside;
        } else if tag.starts_with("sup") {
            in_sup += 1;
        } else if tag == "/sup" {
            in_sup = in_sup.saturating_sub(1);
        }
        rest = &tail[end + 1..];
    }
    out
}

/// The marker of a paragraph that is a line of its own and belongs to no verse: the heading of an acrostic (`\\qa`: `ALEPH`, `BETH` above the stanzas of Psalm 119 and of
/// Lamentations). The reader keeps its text out of the verses, and the look prints it as a line of poetry at its place.
fn is_own_line(marker: &str) -> bool {
    marker == "qa"
}

/// The letters the chapter's source text has. The text: what the source has before the chapter's first verse, then the verses of the list in the order of the list.
/// The heading of an acrostic is put in where it stands: after as many letters of the text as the paragraphs have before it (it can stand between two verses or
/// inside one, `\\v 1 ...` `\\qa Aleph` `\\q ...`). The heading lines: in the order of the source.
///
/// Every paragraph is read, also one the look does not print: its text is the source's.
pub fn expected(c: &ChapterModel) -> Letters {
    let mut out = Letters::default();
    // the text before the first verse; the acrostic headings, each with the number of letters the paragraphs have before it
    let mut list = String::new();
    let mut own_lines: Vec<(usize, String)> = Vec::new();
    let mut letters_so_far = 0usize;
    let mut seen_verse = false;
    for b in &c.blocks {
        let Block::Para { marker, runs } = b else { continue };
        let mut own = is_own_line(marker);
        for r in runs {
            match r {
                Run::Verse(_) => {
                    seen_verse = true;
                    own = false;
                }
                Run::Text(t) if own => {
                    let mut line = String::new();
                    push_letters(&mut line, t);
                    own_lines.push((letters_so_far, line));
                }
                Run::Text(t) => {
                    if !seen_verse {
                        push_letters(&mut list, t);
                    }
                    letters_so_far += t.chars().filter(|c| c.is_alphanumeric()).count();
                }
                Run::Note(_) => {}
            }
        }
    }
    for v in &c.verses {
        push_letters(&mut list, &v.text);
    }
    if own_lines.is_empty() {
        out.text = list;
    } else {
        let mut lines = own_lines.iter().peekable();
        for (at, ch) in list.chars().enumerate() {
            while let Some((_, line)) = lines.next_if(|(place, _)| *place <= at) {
                out.text.push_str(line);
            }
            out.text.push(ch);
        }
        for (_, line) in lines {
            out.text.push_str(line);
        }
    }
    for b in &c.blocks {
        if let Block::Heading { runs, .. } = b {
            if block_has_content(b) {
                for r in runs {
                    if let Run::Text(t) = r {
                        push_letters(&mut out.headings, t);
                    }
                }
            }
        }
    }
    out
}

/// The look's HTML of a chapter does not print the letters `want` has.
pub fn differs_from(want: &Letters, look_html: &str) -> bool {
    printed(look_html) != *want
}

/// The letters the look prints for the chapter are not the letters of its source text: text may be missing from or added to the Word and PDF document.
pub fn differs(c: &ChapterModel, look_html: &str) -> bool {
    differs_from(&expected(c), look_html)
}
