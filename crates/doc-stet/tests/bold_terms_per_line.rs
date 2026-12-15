#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The flag `bold_terms_per_line` (decision of 2026-12-12; on in the product default, off in `as_built`, Python's reading): the words to bold in the fourth column may be written one
//! term to a paragraph. The Divine Familial Terms file lists them that way and one term has a comma in it (`God, and Father`), which a comma list cannot hold.
//! `the_13_bundled_files_have_the_terms_they_always_had` is the proof that no bundled word list reads differently.

mod support;

use doc_stet::{read_source, Compat};
use doc_wordread::{terms_per_line, Column4, Para, Row, SourceTable, Table};
use support::{bundled, ctx, english};

const BUNDLED: [&str; 13] = ["bg", "ceb", "en", "es-419", "fr", "gu", "id", "pt-br", "ru", "sw", "tl", "tpi", "vi"];

fn product() -> Compat {
    Compat::from_values(None, None).unwrap()
}

fn as_built() -> Compat {
    Compat::from_values(Some("as_built"), None).unwrap()
}

fn row(col4: &str) -> Row {
    let cells = ["Father", "A father.", "John 3:16", col4];
    Row { cells: cells.iter().map(|c| (*c).to_string()).collect(), definition: vec![Para { text: "A father.".into(), style: Some("Normal".into()) }] }
}

fn terms(col4: &str, per_line: bool) -> Vec<String> {
    match row(col4).column4_with(per_line) {
        Column4::BoldList { phrases } => phrases,
        other => panic!("{other:?}"),
    }
}

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

/// The cell of the Divine Familial Terms file's Father row: one term per paragraph, a trailing empty paragraph, a comma inside one term, the short word first.
const DFT_FATHER: &str = "Father \nFather in heaven\nGod the Father \nGod and Father\nGod, and Father\nGod our Father\nheavenly Father\n";
const DFT_SON: &str = "Son \nSon of God\nSon of the living God\nSon of the Most High God";

#[test]
fn a_cell_with_a_term_to_a_line_is_read_as_written_longest_first() {
    assert_eq!(
        terms(DFT_FATHER, true),
        v(&["Father in heaven", "God, and Father", "heavenly Father", "God the Father", "God and Father", "God our Father", "Father"]),
        "a term with a comma is one term, a spacer paragraph is nothing, a longer term comes before its own first word, equal lengths keep the file's order"
    );
    assert_eq!(terms(DFT_SON, true), v(&["Son of the Most High God", "Son of the living God", "Son of God", "Son"]));
    assert_eq!(terms("Abba\nFather", true), v(&["Father", "Abba"]));
}

#[test]
fn as_built_the_same_cell_is_split_on_commas_only_and_bolds_nothing() {
    assert_eq!(terms(DFT_FATHER, false), v(&["Father \nFather in heaven\nGod the Father \nGod and Father\nGod", "and Father\nGod our Father\nheavenly Father"]), "Python's reading, the garbled phrases of the scout's finding");
    assert_eq!(terms(DFT_SON, false), v(&["Son \nSon of God\nSon of the living God\nSon of the Most High God"]));
}

#[test]
fn what_is_not_a_term_to_a_line_is_read_as_before_flag_on_or_off() {
    for cell in [
        "adorar, adoraron, adoración",                                    // one paragraph, a comma list
        "angel, angels\n",                                                // the same with a trailing empty paragraph
        "angel, angels\n\n\n",
        "adorarle, adoraron,\nadoración,\nadorarás, adoró,\nadora\n\n", // wrapped over lines that end with a comma
        "kubatiza\nwakibatizwa, atawabatiza, kubatizwa",               // a word, then a list with several commas
        "one\ntwo,\nthree",                                              // one line ends with a comma
        "abençoar\u{200b}, felizes, bendito\n\u{200b}",                 // the Portuguese list with a zero-width-space paragraph after it
        "Abba",
        "God, and Father",                                               // a cell of one line cannot be told from a comma list
    ] {
        assert_eq!(terms(cell, true), terms(cell, false), "{cell:?}");
    }
    assert_eq!(terms_per_line("angel, angels\n"), None);
    assert_eq!(terms_per_line("Father"), None);
    assert_eq!(terms_per_line("a\nb,"), None);
    assert_eq!(terms_per_line("a\nb\nc"), Some(v(&["a", "b", "c"])));
    assert_eq!(terms_per_line("  a b  \n\n  c "), Some(v(&["a b", "c"])), "lines are trimmed, blank lines are spacers");
}

#[test]
fn the_flag_is_in_the_product_default_and_off_as_built() {
    assert!(product().bold_terms_per_line && !as_built().bold_terms_per_line);
    assert!(product().on().contains(&"bold_terms_per_line") && as_built().differences_from_as_built().is_empty());
    assert_eq!(Compat::as_built().with_overrides("bold_terms_per_line").unwrap().differences_from_as_built(), vec!["+bold_terms_per_line"]);
}

#[test]
fn the_reader_of_the_core_follows_the_flag() {
    let table = SourceTable { tables: vec![Table { rows: vec![row(DFT_FATHER), row(DFT_SON), row("angel, angels")] }] };
    let en = english();
    let c = ctx("en", "es-419", &[], &[], &en);
    let on = read_source(&table, &c, &product());
    let off = read_source(&table, &c, &as_built());
    assert_eq!(on.dtos[0].bolded_phrases[..2], ["Father in heaven", "God, and Father"]);
    assert_eq!(on.dtos[1].bolded_phrases.last().map(String::as_str), Some("Son"));
    assert_eq!(on.dtos[2].bolded_phrases, v(&["angel", "angels"]), "a one-paragraph list is the same either way");
    assert_eq!(off.dtos[0].bolded_phrases.len(), 2, "as built: two garbled phrases");
    assert_eq!(off.dtos[2].bolded_phrases, on.dtos[2].bolded_phrases);
}

/// The proof the product owner asked for: every fourth cell of the 13 bundled word lists gives the same term list with the flag on and off, so no bundled list reads differently
/// (and, the terms being equal, the order in which the writer tries them is the same too), with one exception, named: the two rows of the Divine Familial Terms that
/// upstream's updated `stet_en.docx` carries (Father, Son), one term to a paragraph, the shape the flag is for. With the flag on they read as the lists of their paragraphs;
/// with it off, as DOC's Python reads them. No other cell of any bundled file differs.
#[test]
fn the_13_bundled_files_have_the_terms_they_always_had() {
    let (mut files, mut cells, mut lists) = (0, 0, 0);
    let mut differing: Vec<String> = Vec::new();
    for lang in BUNDLED {
        let table = doc_wordread::read_stet(&bundled(lang)).expect("reads").value;
        files += 1;
        for t in &table.tables {
            for r in &t.rows {
                cells += 1;
                let (on, off) = (r.column4_with(true), r.column4_with(false));
                assert_eq!(off, r.column4(), "the flag off is the Python reading");
                if on != off {
                    let cell = r.cells.get(3).map_or("", String::as_str);
                    assert_eq!(on, Column4::BoldList { phrases: terms_per_line(cell).expect("a differing cell is one term to a line") }, "stet_{lang}.docx, {:?}", r.cells.first());
                    differing.push(format!("{lang}: {}", r.cells.first().map_or("", String::as_str)));
                    lists += 1;
                    continue;
                }
                if matches!(on, Column4::BoldList { .. }) {
                    lists += 1;
                    assert_eq!(terms_per_line(r.cells.get(3).map_or("", String::as_str)), None, "stet_{lang}.docx: no bundled cell is one term to a line");
                }
            }
        }
    }
    for name in ["stet_en.docx", "stet_es-419.docx"] {
        let table = doc_wordread::read_stet(&support::crafted(name)).expect("reads").value;
        for r in table.tables.iter().flat_map(|t| &t.rows) {
            assert_eq!(r.column4_with(true), r.column4_with(false), "crafted {name}, {:?}", r.cells.first());
        }
    }
    eprintln!("bold_terms_per_line: {files} files, {cells} rows, {lists} bold lists: identical term lists with the flag on and off");
    assert_eq!(differing, ["en: Father (God the Father)", "en: Son (Son of God)"], "only upstream's two Divine Familial Terms rows read differently");
    assert_eq!(files, 13);
    assert!(lists > 300, "the bundled lists are really read ({lists})");
}
