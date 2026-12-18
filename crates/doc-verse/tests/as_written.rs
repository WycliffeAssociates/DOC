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

/// Guard for the change that made DOC's own HTML and the verse rows print the text as written (`doc_usfm::usfm::VerseSpacing`): the verse text STET and Passages read was
/// not part of it and is what it was, in the product's set and as built. (Both still close up a spaced hyphen and a space before `,` `;` `.`, and put a space after
/// `,` `;`; only the space after an apostrophe differs between the two sets.)
#[test]
fn the_verse_text_of_stet_and_passages_is_what_it_was() {
    const SPACED: &str = "\\id LUK\n\\c 3\n\\p\n\\v 8 Do not say, 'We have Abraham for our father,' for I tell you.\n\\v 9 He began to wash the disciples' feet.\n\\v 10 Twenty - five men were there.\n\\v 11 Un mot , un autre ; et la fin .\n\\v 12 one,two;three\n";
    let texts = |compat: &Compat| -> Vec<String> {
        let source = doc_verse::source::for_compat(SPACED, compat).into_owned();
        let ch = BookVerses::from_usfm(&parse_book(&source), compat).chapters.remove(0);
        ch.verses.iter().map(|v| v.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("|")).collect()
    };
    assert_eq!(texts(&Compat::fixed()), vec!["Do not say, 'We have Abraham for our father, ' for I tell you.", "He began to wash the disciples' feet.", "Twenty-five men were there.", "Un mot, un autre; et la fin.", "one, two; three"]);
    assert_eq!(texts(&Compat::as_built()), vec!["Do not say, 'We have Abraham for our father, 'for I tell you.", "He began to wash the disciples'feet.", "Twenty-five men were there.", "Un mot, un autre; et la fin.", "one, two; three"]);
}
