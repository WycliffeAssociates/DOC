//! STET and Passages do not print the heading lines of the source (decision with SF-1: a DOC document prints them in its chapter layouts; these two apps print verses,
//! and a heading is not part of a verse). The verse text they read has no section heading, no title of a psalm and no reference line in it, whatever a DOC document does
//! with those lines: the product's reading (`headings_apart` on) gives the verse's own paragraphs and keeps the headings that follow a verse beside it; the reading as
//! built (Cargo feature `python-parity`, the comparison with DOC's Python) still puts a `\s` heading after the verse it follows, as DOC's Python does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use doc_usfm::usfm::parse_book;
use doc_verse::{BookVerses, Compat};

/// Psalm 3 as the English ULB opens it, with a section heading and its reference line before verse 2, and a heading before the next chapter.
const USFM: &str = "\\id PSA\n\\ms Book One\n\\c 3\n\\m\n\\d A psalm of David.\n\\q\n\\v 1 Yahweh, how many are my enemies!\n\\s1 A cry for help\n\\r (Psalm 4)\n\\q\n\\v 2 Many say about me.\n\\ms Book Two\n\\c 4\n\\q\n\\v 1 Answer me when I call.\n";

fn chapters(compat: &Compat) -> Vec<Vec<(String, Vec<String>, String)>> {
    let source = doc_verse::source::for_compat(USFM, compat).into_owned();
    BookVerses::from_usfm(&parse_book(&source), compat).chapters.iter().map(|ch| ch.verses.iter().map(|v| (v.label.clone(), v.paragraphs(compat), v.flat(compat))).collect()).collect()
}

#[test]
fn the_verse_text_of_the_product_has_no_heading_line() {
    let fixed = Compat::fixed();
    let got = chapters(&fixed);
    assert_eq!(
        got,
        vec![
            vec![
                ("1".to_string(), vec!["Yahweh, how many are my enemies!".to_string()], "Yahweh, how many are my enemies!".to_string()),
                ("2".to_string(), vec!["Many say about me.".to_string()], "Many say about me.".to_string()),
            ],
            vec![("1".to_string(), vec!["Answer me when I call.".to_string()], "Answer me when I call.".to_string())],
        ]
    );
    // the heading that follows verse 1 is kept beside the verse, as it was; the title, the reference line and the headings between chapters are with no verse
    let source = doc_verse::source::for_compat(USFM, &fixed).into_owned();
    let book = BookVerses::from_usfm(&parse_book(&source), &fixed);
    let headings: Vec<&Vec<String>> = book.chapters.iter().flat_map(|c| c.verses.iter().map(|v| &v.headings)).collect();
    assert_eq!(headings, [&vec!["A cry for help".to_string()], &Vec::<String>::new(), &Vec::new()]);
}

#[test]
fn as_built_a_section_heading_still_follows_its_verse_and_nothing_else_is_added() {
    let got = chapters(&Compat::as_built());
    assert_eq!(got[0][0].1, ["Yahweh, how many are my enemies!", "A cry for help"]);
    assert_eq!(got[0][1].1, ["Many say about me."]);
    assert_eq!(got[1][0].1, ["Answer me when I call."]);
    for verse in got.iter().flatten() {
        for words in ["psalm of David", "Psalm 4", "Book One", "Book Two"] {
            assert!(!verse.2.contains(words), "{verse:?}");
        }
    }
}
