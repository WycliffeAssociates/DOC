//! The verse text is the source's text (LKP-2, LKP-3 of the review): a space after an apostrophe and a private-use character U+E000 the source itself has are not changed in the
//! product's reading (`tight_word_markup`, `tight_notes` on); the reading as built (Cargo feature `python-parity`, what the comparison with DOC's Python uses) still drops the space and cuts at U+E000.

use doc_usfm::usfm::parse_book;
use doc_verse::{BookVerses, Compat};

const USFM: &str = "\\id JHN\n\\c 1\n\\p\n\\v 1 He said 'hello' to me and 'goodbye' now\n\\v 2 a\u{E000}b\n\\v 3 \u{E000}edge\u{E000}\n";

fn texts(compat: &Compat) -> Vec<String> {
    let source = doc_verse::source::for_compat(USFM, compat).into_owned();
    let ch = BookVerses::from_usfm(&parse_book(&source), compat).chapters.remove(0);
    ch.verses.iter().map(|v| v.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("|")).collect()
}

#[test]
fn the_product_shows_the_space_after_an_apostrophe_and_a_private_use_character_as_written() {
    assert_eq!(texts(&Compat::fixed()), vec!["He said 'hello' to me and 'goodbye' now", "a\u{E000}b", "\u{E000}edge\u{E000}"]);
}

#[test]
fn as_built_the_space_goes_and_the_verse_is_cut_at_the_private_use_character() {
    assert_eq!(texts(&Compat::as_built()), vec!["He said 'hello'to me and 'goodbye'now", "a b", "edge"]);
}
