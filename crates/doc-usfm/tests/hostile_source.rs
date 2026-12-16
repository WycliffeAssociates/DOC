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
