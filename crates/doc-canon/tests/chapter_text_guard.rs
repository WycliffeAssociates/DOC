//! The guard on the chapter text of the Word look (`doc_canon::chapter_text`): the letters and digits the look prints for a chapter, in order, are the letters and
//! digits of the chapter's verse list, of the text before its first verse and of its heading lines. Where they are not, source text may be missing from or added to
//! the Word and PDF document, and the document says so.

use doc_canon::chapter_text::{differs, differs_from, expected, printed};
use doc_canon::look::{ulb_chapter_html, UlbOptions};
use doc_canon::usfm::parse_book;

fn chapter(usfm: &str) -> doc_canon::usfm::ChapterModel {
    parse_book(usfm).chapters.remove(0)
}

const PLAIN: &str = "\\id JUD\n\\c 1\n\\s A greeting\n\\r (2 Peter 1:1)\n\\p\n\\v 1 Jude, a servant & brother.\n\\s5\n\\v 2 May mercy <and> peace be yours.\\f + \\ft Some copies have 7 words. \\f*\n\\s The reason\n\\q1\n\\v 3 Beloved,\n\\q2 I had to write,\n\\p\n\\v 4-5 for 12 men came in.\n";

#[test]
fn a_chapter_the_look_prints_in_full_does_not_differ() {
    let c = chapter(PLAIN);
    let look = ulb_chapter_html(&c, &UlbOptions::default());
    assert!(!differs(&c, &look), "{:?}\n{:?}\n{look}", printed(&look), expected(&c));
    // the verse numbers, the chapter number, the caller and the text of the note are not the chapter's text; the heading lines are compared apart from it
    let got = printed(&look);
    assert_eq!(got.text, "JudeaservantbrotherMaymercyandpeacebeyoursBelovedIhadtowritefor12mencamein");
    assert_eq!(got.headings, "Agreeting2Peter11Thereason");
    assert_eq!(got, expected(&c));
}

#[test]
fn text_before_the_first_verse_and_a_chapter_with_no_paragraphs_do_not_differ() {
    let c = chapter("\\id PSA\n\\c 3\n\\d A psalm of David.\n\\q1 Selah before the number\n\\q1\n\\v 1 Lord, how many are my foes!\n");
    let look = ulb_chapter_html(&c, &UlbOptions::default());
    assert!(!differs(&c, &look), "{:?}\n{:?}\n{look}", printed(&look), expected(&c));
    assert!(printed(&look).text.starts_with("SelahbeforethenumberLord"), "{:?}", printed(&look));
    // a chapter whose structure was not read prints its list of verses
    let mut bare = chapter("\\id JUD\n\\c 1\n\\p\n\\v 1 One.\n\\v 2 Two.\n");
    bare.blocks.clear();
    let look = ulb_chapter_html(&bare, &UlbOptions::default());
    assert!(!differs(&bare, &look), "{look}");
}

#[test]
fn a_chapter_whose_printed_text_lacks_or_adds_a_letter_differs() {
    let c = chapter(PLAIN);
    let look = ulb_chapter_html(&c, &UlbOptions::default());
    // a word of a verse is not printed
    assert!(differs(&c, &look.replace("mercy ", "")));
    // a word is printed that no verse has
    assert!(differs(&c, &look.replace("Beloved,", "Beloved, friends,")));
    // two words change places
    assert!(differs(&c, &look.replace("mercy &lt;and&gt; peace", "peace &lt;and&gt; mercy")));
    // a heading line is not printed
    assert!(differs(&c, &look.replace("<p class=\"ulb-heading\">The reason</p>\n", "")));
    // a verse of the list that no paragraph holds
    let mut lost = c.clone();
    lost.verses[1].text.push_str(" More.");
    assert!(differs(&lost, &look));
    // white space and punctuation are not compared
    assert!(!differs(&c, &look.replace("Jude, a servant", "Jude  a   servant;")));
    assert!(differs_from(&expected(&c), &look.replace("12 men", "13 men")));
}

/// The heading of an acrostic (`\\qa`) is a line of its own that no verse holds; the look prints it between the verses and the guard expects it there.
#[test]
fn the_heading_of_an_acrostic_is_expected_where_it_stands() {
    let c = chapter("\\id PSA\n\\c 119\n\\qa ALEPH\n\\q1\n\\v 1 Blessed are they.\n\\q1\n\\v 8 I will keep.\n\\qa BETH\n\\q1\n\\v 9 How can a young person,\n\\q2 keep his path?\n");
    let look = ulb_chapter_html(&c, &UlbOptions::default());
    assert_eq!(printed(&look).text, "ALEPHBlessedaretheyIwillkeepBETHHowcanayoungpersonkeephispath");
    assert!(!differs(&c, &look), "{:?}\n{:?}\n{look}", printed(&look), expected(&c));
    assert!(differs(&c, &look.replace("BETH", "")));
    // inside a verse (Psalm 119:1 of the Bulgarian Bible: the verse's first line, the heading, the rest of the verse)
    let c = chapter("\\id PSA\n\\c 119\n\\q\n\\v 1 An alphabet psalm.\n\\qa Aleph\n\\q Blessed are they,\n\\q who walk.\n\\q\n\\v 2 Blessed too.\n");
    let look = ulb_chapter_html(&c, &UlbOptions::default());
    assert_eq!(printed(&look).text, "AnalphabetpsalmAlephBlessedaretheywhowalkBlessedtoo");
    assert!(!differs(&c, &look), "{:?}\n{:?}\n{look}", printed(&look), expected(&c));
}

/// What the guard found in real Bibles (Micah 7:8, Matthew 10:36 and Revelation 7:15 of the English ULB, as the source writes them): text on the line of a `\\b` marker
/// (a blank line) is text of the verse, in the list of verses, and the look prints no `\\b` paragraph. The guard says so for the chapter. This test holds the report,
/// not the defect: when the look prints that text the two do not differ and this test is to be turned round.
#[test]
fn verse_text_on_the_line_of_a_blank_line_marker_is_not_printed_by_the_look_and_the_guard_says_so() {
    for (source, lost) in [
        ("\\id MIC\n\\c 7\n\\q\n\\v 7 I will wait.\n\\q\n\\b\n\\v 8 Do not rejoice over me, my enemy.\n\\q2 After I fall, I will rise.\n", "Donotrejoiceovermemyenemy"),
        ("\\id MAT\n\\c 10\n\\q a daughter-in-law against her mother-in-law.\n\\b\n\\v 36 A man's enemies will be those of his own household.\n\n\\s5\n\\v 37 He who loves father.\n", "Amansenemieswillbethoseofhisownhousehold"),
        ("\\id REV\n\\c 7\n\\q\n\\v 15 For this reason,\n\\b they are before the throne of God,\n\\q2 and they worship him.\n", "theyarebeforethethroneofGod"),
    ] {
        let c = chapter(source);
        let look = ulb_chapter_html(&c, &UlbOptions::default());
        let (got, want) = (printed(&look), expected(&c));
        assert!(want.text.contains(lost), "the list of verses has the text: {want:?}");
        assert!(!got.text.contains(lost), "the look prints it now: turn this test round. {look}");
        assert!(differs(&c, &look));
    }
}
