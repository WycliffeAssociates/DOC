//! A verse whose only text is the word glued to its number (`\v 7The` and nothing after it; decision of 2026-12-15): the number is `7` and the word is the text, not left out; the normal glued verse is as it was.

use doc_usfm::usfm::parse_book;
use doc_verse::{BookVerses, Compat};

const USFM: &str = "\\id JHN\n\\c 1\n\\p\n\\v 6 Verse six.\n\\v 7The\n\\v 8The eighth verse has text after the glued word.\n\\v 9a A segment letter and text.\n\\v 10b\n\\v 11 \n";

fn verses() -> doc_verse::ChapterVerses {
    BookVerses::from_usfm(&parse_book(USFM), &Compat::fixed()).chapters.remove(0)
}

#[test]
fn the_glued_word_that_is_the_only_text_stays_as_the_text_with_the_number_alone() {
    let ch = verses();
    let on = Compat::fixed();
    let v7 = ch.verses.iter().find(|v| v.first == 7).unwrap();
    assert!(v7.glued_word_only());
    assert_eq!((v7.shown_label(&on), v7.paragraphs(&on)), ("7", vec!["The".to_string()]));
    // flags off: as it was (the number and the word as text, as built)
    let off = on.with_overrides("-label_as_written").unwrap();
    assert_eq!((v7.shown_label(&off), v7.paragraphs(&off)), ("7", vec!["The".to_string()]));
}

#[test]
fn the_normal_glued_verse_the_segment_letter_and_the_empty_verses_are_as_before() {
    let ch = verses();
    let on = Compat::fixed();
    let v8 = ch.verses.iter().find(|v| v.first == 8).unwrap();
    assert!(!v8.glued_word_only());
    assert_eq!((v8.shown_label(&on), v8.paragraphs(&on)), ("8The", vec!["eighth verse has text after the glued word.".to_string()]), "the whole label is raised and the glued word is removed from the text, as before");
    // a lone segment letter is a designator, not a word: `10b` with no text is still a verse without text
    let v10 = ch.verses.iter().find(|v| v.first == 10).unwrap();
    assert!(!v10.glued_word_only());
    assert!(v10.paragraphs(&on).is_empty());
    let v11 = ch.verses.iter().find(|v| v.first == 11).unwrap();
    assert!(!v11.glued_word_only() && v11.paragraphs(&on).is_empty());
    let v9 = ch.verses.iter().find(|v| v.first == 9).unwrap();
    assert_eq!(v9.shown_label(&on), "9a");
}
