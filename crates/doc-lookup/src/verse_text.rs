//! Whether a USFM book has any verse with text: the check behind the offer list of resource types (`restypes::get_resource_types_checked`).
//!
//! It is the same question as `doc_verse::BookVerses::has_text` (a book that is only `\id`, `\c` and empty `\v` markers has none), answered by a plain scan,
//! because DOC's own path (this crate, `doc-app`) may not depend on the verse layer (`ci/check_deps.py`). `doc-verse`'s corpus test holds the two to the same
//! answer on every real book of the pinned repositories. The scan leans to "has text" on anything it is unsure of: the cost of a wrong "has text" is the offer DOC
//! already makes, the cost of a wrong "no text" is a type missing from the list.

/// Markers whose line is never verse text: identification, headings, running heads, references, descriptive titles, introductions.
fn is_non_verse_line_marker(name: &str) -> bool {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(
        base,
        "id" | "ide" | "usfm" | "h" | "toc" | "mt" | "mte" | "imt" | "is" | "ip" | "ipi" | "im" | "imi" | "ipq" | "imq" | "ipr" | "iq" | "ib" | "ili" | "iot" | "io" | "iex" | "imte" | "ie" | "s" | "ms" | "mr" | "r" | "d" | "sp" | "sr" | "qa" | "cl" | "cd" | "cp" | "sts" | "rem" | "lit" | "periph" | "restore" | "ca" | "va" | "vp"
    )
}

/// `\name` at the start of `s` (after an optional `+`): the name, the rest of the string. `None` when `s` does not start with a backslash and a letter.
fn marker_at(s: &str) -> Option<(&str, &str)> {
    let t = s.strip_prefix('\\')?;
    let t = t.strip_prefix('+').unwrap_or(t);
    let end = t.find(|c: char| !(c.is_ascii_alphanumeric())).unwrap_or(t.len());
    if end == 0 || !t.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    Some((&t[..end], &t[end..]))
}

/// Markers that start a paragraph of verse text (prose, poetry, lists): the list of the USFM model (`doc_usfm::usfm::starts_line`) without `qa`, which is a heading here.
fn is_paragraph_marker(name: &str) -> bool {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "p" | "m" | "po" | "pr" | "cls" | "pmo" | "pm" | "pmc" | "pmr" | "pi" | "mi" | "nb" | "pc" | "ph" | "q" | "qr" | "qc" | "qm" | "qd" | "lh" | "li" | "lf" | "lim" | "qs")
}

/// For a line that starts with a marker whose own words are not verse text (`\s1 Heading \p \v 1 Text`): the line from the first paragraph marker or `\v` after that
/// marker, which is where verse text can start again. `None` when the line has neither (the whole line is the marker's own).
fn after_own_words(line: &str) -> Option<&str> {
    line.match_indices('\\').skip(1).find_map(|(i, _)| {
        let (name, after) = marker_at(&line[i..])?;
        (!after.starts_with('*') && (name == "v" || is_paragraph_marker(name))).then_some(&line[i..])
    })
}

/// Whether `segment` (text and inline markers) holds a letter or digit once notes, markers and word attributes are taken out.
fn segment_has_text(segment: &str) -> bool {
    let mut rest = segment;
    let mut in_note = false;
    while !rest.is_empty() {
        if let Some(i) = rest.find('\\') {
            let (text, tail) = rest.split_at(i);
            if !in_note && text.split('|').next().unwrap_or(text).chars().any(char::is_alphanumeric) {
                return true;
            }
            let Some((name, after)) = marker_at(tail) else {
                // a lone backslash: skip it
                rest = &tail[1..];
                continue;
            };
            let closing = after.starts_with('*');
            let after = after.strip_prefix('*').unwrap_or(after);
            match name {
                "f" | "fe" | "ef" | "x" | "ex" => in_note = !closing,
                _ => {}
            }
            rest = after;
        } else {
            if !in_note {
                // a word's attributes (`word|lemma="x"`) are not text
                let visible = rest.split('|').next().unwrap_or(rest);
                if visible.chars().any(char::is_alphanumeric) {
                    return true;
                }
            }
            break;
        }
    }
    false
}

/// Whether any verse of the book has text.
pub fn has_verse_text(source: &str) -> bool {
    let mut in_verse = false;
    for line in source.lines() {
        let t = line.trim_start_matches(['\u{feff}', ' ', '\t']);
        let Some((first, _)) = marker_at(t) else {
            if in_verse && segment_has_text(t) {
                return true;
            }
            continue;
        };
        // USFM allows several markers on one line, so the first marker does not speak for the whole line (`\c 1 \p \v 1 Text`, `\s1 Heading \p \v 1 Text`)
        let t = match first {
            // a new chapter: what follows on the line is read below, where only the text after a `\v` is verse text
            "c" => {
                in_verse = false;
                t
            }
            // the marker's own words (a heading, a label) are not verse text; a paragraph or a verse that starts later on the line is read
            m if m != "v" && is_non_verse_line_marker(m) => match after_own_words(t) {
                Some(rest) => rest,
                None => continue,
            },
            _ => t,
        };
        // split the line at each `\v `: what follows a verse number is verse text, what precedes the first `\v` is the previous verse's
        let mut parts = t.split("\\v ");
        let head = parts.next().unwrap_or("");
        if in_verse && segment_has_text(head) {
            return true;
        }
        for part in parts {
            in_verse = true;
            // the verse number (or bridge) is the first word
            let body = part.trim_start().split_once(char::is_whitespace).map(|(_, b)| b).unwrap_or("");
            if segment_has_text(body) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_markers_have_no_text() {
        let src = "\\id GEN\n\\h Genesis\n\\mt1 Genesis\n\\c 1\n\\s1 A heading\n\\p\n\\v 1\n\\v 2\n\\v 3-4\n\\q1\n\\v 5\n\\c 2\n\\p\n\\v 1 \n";
        assert!(!has_verse_text(src));
    }

    #[test]
    fn text_after_a_verse_number_is_text() {
        assert!(has_verse_text("\\id GEN\n\\c 1\n\\p\n\\v 1 In the beginning\n"));
        assert!(has_verse_text("\\c 1\n\\p\n\\v 1\nIn the beginning\n"));
        assert!(has_verse_text("\\c 1\n\\q1\n\\v 1\n\\q2 poetry\n"));
        assert!(has_verse_text("\\c 1\n\\p \\v 1 one \\v 2 two\n"));
        assert!(has_verse_text("\\c 1\n\\p\n\\v 1 \\w word|lemma=\"w\"\\w*\n"));
        assert!(has_verse_text("\u{feff}\\c 1\n\\p\n\\v 1 \u{0a95}\u{0aa1}\n"));
    }

    #[test]
    fn headings_notes_and_attributes_are_not_verse_text() {
        assert!(!has_verse_text("\\c 1\n\\p\n\\v 1\n\\s1 Heading under an empty verse\n\\v 2\n"));
        assert!(!has_verse_text("\\c 1\n\\p\n\\v 1 \\f + \\ft only a note\\f*\n\\v 2\n"));
        assert!(!has_verse_text("\\c 1\n\\p\n\\v 1 \\w |lemma=\"x\"\\w*\n"));
        // text before the first verse of a chapter belongs to no verse
        assert!(!has_verse_text("\\c 1\n\\p\nintro words\n\\v 1\n\\c 2\n\\p\nmore words\n"));
    }

    /// SF-9: a `\c` or a heading marker at the start of a line does not hide the verses written after it on the same line.
    #[test]
    fn verses_on_the_chapter_line_or_after_a_heading_on_its_line_are_text() {
        assert!(has_verse_text("\\id JUD\n\\c 1 \\p \\v 1 Jude, a servant of Jesus Christ. \\v 2 May mercy be multiplied to you.\n"));
        assert!(has_verse_text("\\c 1\n\\s1 Greeting \\p \\v 1 Jude, a servant.\n"));
        assert!(has_verse_text("\\c 1\n\\cl Chapter 1 \\p \\v 1 Jude, a servant.\n"));
        // a paragraph that continues the verse, after a heading on the same line
        assert!(has_verse_text("\\c 1\n\\p\n\\v 1\n\\s1 Heading \\p words of verse one\n"));
        // the text of a verse that begins on the chapter line and goes on below it
        assert!(has_verse_text("\\c 1 \\p \\v 1\nJude, a servant.\n"));
    }

    #[test]
    fn a_chapter_line_or_heading_line_with_no_verse_text_has_none() {
        assert!(!has_verse_text("\\c 1 \\p \\v 1 \\v 2\n"));
        // the chapter's number, a label or words before the first verse of the chapter are in no verse
        assert!(!has_verse_text("\\c 1 words on the chapter line\n\\v 1\n"));
        assert!(!has_verse_text("\\c 1\n\\v 1\n\\c 2 \\p words before the first verse\n\\v 1\n"));
        // a heading's own words, and a second heading on its line, are not verse text
        assert!(!has_verse_text("\\c 1\n\\p\n\\v 1\n\\s1 Heading \\r (Mark 1:1) \\p \\v 2\n"));
    }
}
