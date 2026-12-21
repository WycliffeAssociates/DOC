//! The verse text is the source's text (LKP-2, LKP-3 of the review, and the open point of the change that made a DOC document print it as written): the spaces of the verse and a
//! private-use character U+E000 the source itself has are not changed in the product's reading (`tight_word_markup`, `tight_notes` on); the reading as built (Cargo feature
//! `python-parity`, what the comparison with DOC's Python uses) still moves the spaces and cuts at U+E000.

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

/// STET and Passages print the verse text as the source writes it, the rule a DOC document follows (`doc_usfm::usfm::text_as_written`): only the layout of the source file
/// is set aside (a line break is a space, a run of spaces is one space). A spaced hyphen keeps its spaces, a space before `,` `;` `.` stays, none is put in after `,` `;`
/// and a space after an apostrophe stays. The reading as built is what it was (Python's `_normalize_verse_interior`), so the comparisons with DOC's Python that pin
/// that reading still compare like with like. (This test was the guard `the_verse_text_of_stet_and_passages_is_what_it_was`; its first list is now the source's text.)
#[test]
fn stet_and_passages_print_the_verse_text_as_written_and_as_built_it_is_what_it_was() {
    const SPACED: &str = "\\id LUK\n\\c 3\n\\p\n\\v 8 Do not say, 'We have Abraham for our father,' for I tell you.\n\\v 9 He began to wash the disciples' feet.\n\\v 10 Twenty - five men were there.\n\\v 11 Un mot , un autre ; et la fin .\n\\v 12 one,two;three\n\\v 13 came;\n\\q   the rest   stayed,\n";
    let texts = |compat: &Compat| -> Vec<String> {
        let source = doc_verse::source::for_compat(SPACED, compat).into_owned();
        let ch = BookVerses::from_usfm(&parse_book(&source), compat).chapters.remove(0);
        ch.verses.iter().map(|v| v.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("|")).collect()
    };
    assert_eq!(
        texts(&Compat::fixed()),
        vec!["Do not say, 'We have Abraham for our father,' for I tell you.", "He began to wash the disciples' feet.", "Twenty - five men were there.", "Un mot , un autre ; et la fin .", "one,two;three", "came;|the rest stayed,"]
    );
    assert_eq!(
        texts(&Compat::as_built()),
        vec!["Do not say, 'We have Abraham for our father, 'for I tell you.", "He began to wash the disciples'feet.", "Twenty-five men were there.", "Un mot, un autre; et la fin.", "one, two; three", "came;|the rest stayed,"]
    );
}

/// The real verses of the French `f10` (a word entry `\\w word|strong="G1"\\w*` on nearly every word, 15,260 of them with no word: `\\w |strong="G1161"\\w*`) whose text the
/// old tidying changed in the two classes that could hide what removing the word entries leaves: a space before `,` `;` `.` and a space put in after `,` `;`. The lines
/// are the source's, from `WA-Catalog/fr_f10` at the commit `fixtures/stet-passages/pins.json` pins. The text printed is the text between the markers and the white
/// space the source has outside them, in every reading: the verse rows and the HTML of a DOC document, its Word look, and the lines STET and Passages print.
/// * Numbers 21:14 and Revelation 19:3: the space before the ellipsis is typed (`: ...`, `! ...`); the old rule took the first full stop for the end of a sentence.
/// * Genesis 19:20 and Deuteronomy 3:9: `,...` and `,)` are typed with no space; the old rule put one in.
/// * John 2:9 and 1 Corinthians 12:15: a word entry with no word stands between the comma and the next sign, and the source has no space there (`vin,-ne`,
///   `corps,Äne`); the old rule put one in. The source's own slip is printed as it is (the apps observe and report; the same verse of John has `bien, -il` as typed).
/// * Genesis 11:27: a dash that opens a clause, typed after a space (`Haran. -Haran`); the old rule closed it up.
#[test]
fn the_real_verses_of_the_french_f10_read_as_the_source_types_them_in_every_layout() {
    const WANT: [(&str, &str); 7] = [
        ("14", "C'est pourquoi il est dit dans le livre des Guerres de l'Éternel: ...Vaheb en Supha, et les torrents de l'Arnon,"),
        ("3", "Et ils dirent une seconde fois: Alléluia! ...et sa fumée monte aux siècles des siècles."),
        ("20", "Voici, cette ville est assez proche pour que je m'y réfugie, et elle est petite. Oh! que je puisse m'y sauver,... n'est-elle pas petite?... et que mon âme vive!"),
        ("9", "(les Sidoniens donnent à l'Hermon le nom de Sirion, et les Amoréens celui de Senir,)"),
        ("9", "Quand l'ordonnateur du repas eut goûté l'eau changée en vin,-ne sachant d'où venait ce vin, tandis que les serviteurs, qui avaient puisé l'eau, le savaient bien, -il appela l'époux,"),
        ("15", "Si le pied disait: Parce que je ne suis pas une main, je ne suis pas du corps,Äne serait-il pas du corps pour cela?"),
        ("27", "Voici la postérité de Térach. Térach engendra Abram, Nachor et Haran. -Haran engendra Lot."),
    ];
    let sources: Vec<&str> = include_str!("fixtures/fr_f10_spaces.usfm").split("%%\n").collect();
    assert_eq!(sources.len(), WANT.len());
    let compat = Compat::fixed();
    for (source, (label, want)) in sources.iter().zip(WANT) {
        let prepared = doc_verse::source::for_compat(source, &compat).into_owned();
        assert_eq!(&prepared, source, "the product reads the source file as it is");
        let model = parse_book(&prepared);
        let ch = &model.chapters[0];
        let v = &ch.verses[0];
        assert_eq!(v.label, label);
        // STET and Passages
        let lines = BookVerses::from_usfm(&model, &compat).chapters.remove(0).verses.remove(0).lines;
        assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec![want], "{} {}:{label}: the lines of STET and Passages", model.book, ch.number);
        // a DOC document: the row of a verse layout (both shapes) and DOC's own HTML
        for shape in [doc_canon::notes::Shape::Doc, doc_canon::notes::Shape::Look] {
            let rows = doc_canon::notes::chapter_verses(ch, &doc_canon::notes::NoteIds::default(), shape);
            let text: String = rows[0].html.split('<').map(|piece| piece.split_once('>').map_or(piece, |(_, after)| after)).collect();
            assert_eq!(text.trim(), want, "{} {}:{label}: the verse row {}", model.book, ch.number, rows[0].html);
        }
        let own = doc_canon::notes::chapter_html_doc(ch, &doc_canon::notes::NoteIds::default());
        assert!(own.contains(&format!("</sup>{want}\n</span>")), "{} {}:{label}: DOC's own HTML {own}", model.book, ch.number);
        // the Word look of a chapter layout
        let look = doc_canon::look::ulb_chapter_html(ch, &doc_canon::look::UlbOptions::default());
        assert!(look.contains(&format!("<sup class=\"vn\">{label}</sup>{want}</p>")), "{} {}:{label}: the Word look {look}", model.book, ch.number);
    }
}
