#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A book written to be slow is read in time that grows with its size, not with its square (LKP-11, LKP-12). The limit of each test is a multiple of what the linear reading takes
//! and a fraction of what the quadratic one took on the same input, so a loaded machine does not make them fail.

use std::time::{Duration, Instant};

use doc_usfm::source_findings::hits;
use doc_usfm::usfm::parse_book;

fn within(limit: Duration, what: &str, f: impl FnOnce()) {
    let started = Instant::now();
    f();
    let took = started.elapsed();
    eprintln!("{what}: {took:?}");
    assert!(took < limit, "{what} took {took:?}, limit {limit:?}");
}

#[test]
fn a_book_of_many_verses_and_paragraph_markers_is_parsed_in_linear_time() {
    // 40 000 verses, each after its own paragraph marker: 40 000 verses against 40 000 line markers
    let mut s = String::from("\\id JUD\n\\c 1\n");
    for n in 1..=40_000 {
        s.push_str(&format!("\\p\n\\v {n} text {n}\n"));
    }
    within(Duration::from_secs(30), "parse_book of 40 000 verses", || {
        let m = parse_book(&s);
        assert_eq!(m.chapters.iter().map(|c| c.verses.len()).sum::<usize>(), 40_000);
    });
}

#[test]
fn a_single_line_of_numbers_after_sentences_is_checked_in_linear_time() {
    // 300 000 numbers on one line, each after a sentence end; the old check looked back for the line start from every one of them
    let s = format!("\\id JUD\n\\c 1\n\\p\n\\v 1 {}\n", "a. 7 ".repeat(300_000));
    let parsed = Instant::now();
    let m = parse_book(&s);
    eprintln!("parse_book of one long line: {:?}", parsed.elapsed());
    within(Duration::from_secs(20), "source check of one long line", || {
        let _ = hits(&s, &m);
    });
}

#[test]
fn many_unclosed_notes_are_checked_in_linear_time() {
    // 100 000 footnote openers that are never closed: the old check searched the rest of the chapter for each
    let s = format!("\\id JUD\n\\c 1\n\\p\n\\v 1 {}\n", "a \\f + b ".repeat(100_000));
    let m = parse_book(&s);
    within(Duration::from_secs(20), "source check of unclosed notes", || {
        let _ = hits(&s, &m);
    });
}

#[test]
fn a_closed_note_is_still_blanked_and_what_follows_an_unclosed_one_is_read_as_it_is() {
    // the numbers inside a closed note are not verse numbers: the bare numbers reported are the three after it, and not the four of the note
    let s = "\\id JUD\n\\c 1\n\\p\n\\v 1 One.\\f + \\ft 2 3 4 5\\f* Two. 2 Three. 3 Four. 4 Five.\n";
    let m = parse_book(s);
    let bare: Vec<(u32, String)> = hits(s, &m).into_iter().filter(|h| h.code == "verse-number-bare").map(|h| (h.first, h.message)).collect();
    assert_eq!(bare.iter().map(|b| b.0).collect::<Vec<_>>(), vec![2, 3, 4], "{bare:?}");
    // a note that is not closed is not blanked: the same numbers, after an opener with no closer, are read
    let open = "\\id JUD\n\\c 1\n\\p\n\\v 1 One.\\f + \\ft see\n\\p Two. 2 Three. 3 Four. 4 Five.\n";
    let m = parse_book(open);
    let bare: Vec<u32> = hits(open, &m).into_iter().filter(|h| h.code == "verse-number-bare").map(|h| h.first).collect();
    assert_eq!(bare, vec![2, 3, 4]);
}

// ---- a designator longer than one token (SF-6): the parser's token is at most 65,535 bytes, so a longer designator is cut at a byte count, and the cut can fall inside a character ----

/// A designator of `12` and 32,767 two-byte letters: the token is cut after 65,535 bytes, in the middle of the last letter but one.
fn long_designator() -> String {
    format!("12{}", "\u{e9}".repeat(32_767))
}

#[test]
fn a_verse_designator_longer_than_a_token_does_not_panic() {
    for source in [format!("\\id GEN\n\\c 1\n\\v {} text\n", long_designator()), format!("\\id GEN\n\\c 1\n\\p\n\\v {} text\n", long_designator())] {
        let model = parse_book(&source);
        assert_eq!(model.chapters.len(), 1);
        // the verse is there, its label is whole characters of the source, and the findings are made without a panic too
        assert_eq!(model.chapters[0].verses.len(), 1);
        let label = &model.chapters[0].verses[0].label;
        assert!(label.starts_with("12\u{e9}") && source.contains(label.as_str()), "{} bytes", label.len());
        let _ = hits(&source, &model);
        let ctx = doc_usfm::source_findings::Context { lang: "xx", resource: "reg", repo: None, book: "gen" };
        let _ = doc_usfm::source_findings::findings_json(&source, &model, &ctx);
    }
}

#[test]
fn a_chapter_designator_longer_than_a_token_does_not_panic() {
    let source = format!("\\id GEN\n\\c {}\n\\p\n\\v 1 text\n", long_designator());
    let model = parse_book(&source);
    assert_eq!(model.chapters.len(), 1);
    let label = &model.chapters[0].label;
    assert!(label.starts_with("12\u{e9}") && source.contains(label.as_str()), "{} bytes", label.len());
    let _ = hits(&source, &model);
}

#[test]
fn a_text_longer_than_a_token_is_read_whole() {
    // 80,000 bytes of text after `\v 1`: the token is cut inside a letter, and the verse text (read from the mask, not from one token) has every letter
    let source = format!("\\id GEN\n\\c 1\n\\p\n\\v 1 {}\n", "\u{e9}".repeat(40_000));
    let model = parse_book(&source);
    assert_eq!(model.chapters[0].verses[0].text.chars().count(), 40_000);
    let _ = hits(&source, &model);
}

#[test]
fn a_span_that_ends_or_starts_inside_a_character_is_moved_to_the_nearest_boundary() {
    use doc_usfm::usfm::span;
    let s = "a\u{e9}b\u{4e2d}c"; // a(1) é(2) b(1) 中(3) c(1): 8 bytes
    assert_eq!(span(s, 0, 8), s);
    assert_eq!(span(s, 0, 2), "a", "the end moves back");
    assert_eq!(span(s, 2, 4), "b", "the start moves forward");
    assert_eq!(span(s, 5, 6), "", "a span inside one character holds no whole character");
    assert_eq!(span(s, 3, 6), "b");
    assert_eq!(span(s, 4, 99), "\u{4e2d}c", "an end past the source is the end of the source");
    assert_eq!(span(s, 99, 100), "");
    assert_eq!(span(s, 6, 2), "", "a span that ends before it starts is empty");
    assert_eq!(span("", 0, 0), "");
}
