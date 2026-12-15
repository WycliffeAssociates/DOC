#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A file the reader cannot read does not end the document (ILV-2, ILV-9 of the review): a verse file named `01-02.md`, whose name is not a number, is left out and said (`ReadBooks::unread`), the
//! other notes are read; a Translation Words link whose URL has a backslash is replaced as the text it is, not through a pattern made of it. As built (`ReaderCompat::as_built`) both
//! still end the read, which is Python's behaviour and what the comparison with it needs.

use std::collections::BTreeMap;

use doc_md::links::{ReaderCompat, Req};
use doc_md::readers::{read_books, Dto, ReadBooks, ReaderSettings};
use doc_model::model::Direction;
use doc_model::tree::{Tree, TreeData};

fn tree(intro: &str) -> Tree {
    let mut tree = Tree::default();
    let files: Vec<String> = ["jud/01/01.md", "jud/01/01-02.md", "jud/01/02.md", "jud/01/intro.md"].iter().map(|f| (*f).to_string()).collect();
    let mut texts = BTreeMap::new();
    texts.insert("jud/01/01.md".to_string(), Some("The first note.\n".to_string()));
    texts.insert("jud/01/01-02.md".to_string(), Some("A note whose file is named for two verses.\n".to_string()));
    texts.insert("jud/01/02.md".to_string(), Some("The second note.\n".to_string()));
    texts.insert("jud/01/intro.md".to_string(), Some(intro.to_string()));
    tree.add_dir("en_tn", &TreeData { files, texts: texts.into_iter().collect() });
    tree
}

fn read(compat: ReaderCompat, intro: &str) -> Result<ReadBooks, doc_md::links::PyError> {
    let dtos = vec![Dto { lang_code: "en".into(), lang_name: "English".into(), resource_type: "tn".into(), resource_type_name: String::new(), book_code: "jud".into(), lang_direction: Direction::Ltr, dir: "en_tn".into() }];
    let reqs = vec![Req { lang_code: "en".into(), resource_type: "tn".into(), book_code: "jud".into() }];
    let settings = ReaderSettings { generate_docx: true, show_tn_book_intro: true, compat, xref_links: false, heading_names: BTreeMap::new(), own_names: BTreeMap::new() };
    read_books(&dtos, &reqs, &tree(intro), &settings)
}

#[test]
fn a_verse_file_with_a_name_that_is_not_a_number_is_left_out_and_said_and_the_other_notes_are_read() {
    let rb = read(ReaderCompat::fixed(), "# Introduction\n\nA chapter intro.\n").unwrap();
    let labels: Vec<&str> = rb.tn[0].chapters.0[0].1.verses.iter().map(|v| v.label.raw.as_str()).collect();
    assert_eq!(labels, vec!["01", "02"], "the two notes with a number for a name are in the chapter");
    assert_eq!(rb.unread.len(), 1, "{:?}", rb.unread);
    let u = &rb.unread[0];
    assert_eq!((u.lang.as_str(), u.resource_type.as_str(), u.book.as_str()), ("en", "tn", "jud"));
    assert!(u.path.ends_with("01-02.md") && u.why.contains("not a number"), "{u:?}");
}

#[test]
fn as_built_the_same_file_ends_the_whole_read() {
    let e = read(ReaderCompat::as_built(), "# Introduction\n\nA chapter intro.\n").err().expect("Python's ValueError");
    assert_eq!(e.kind, "ValueError");
}

#[test]
fn a_wiki_link_whose_url_is_not_a_pattern_is_replaced_as_the_text_it_is() {
    let intro = "# Introduction\n\nSee [[rc://en/tw/dict/bible/kt/a\\qb]] here.\n";
    let rb = read(ReaderCompat::fixed(), intro).unwrap();
    let html = &rb.tn[0].chapters.0[0].1.intro_html;
    assert!(html.contains("a\\qb") && !html.contains("[["), "{html}");
    // as built the URL is a pattern with an escape no pattern has: the read ends (the verse file named for two verses is out of the way)
    let mut as_built = ReaderCompat::as_built();
    as_built.abort_on_unreadable_file = true;
    let e = read(as_built, intro).err().expect("Python's re.error");
    assert_eq!(e.kind, "re.error", "{e:?}");
}

/// ILV-8: a long line with many `](rc://` that never reaches `/tn/help/` makes the scripture-link pattern (it has a look-ahead, so a backtracking engine) give up on its limit.
#[test]
fn a_note_a_pattern_gives_up_on_is_left_out_and_said_not_the_end_of_the_document() {
    let hard = "[a](rc://x ".repeat(400);
    let tree = {
        let mut tree = Tree::default();
        let files = vec!["jud/01/01.md".to_string(), "jud/01/02.md".to_string()];
        let mut texts = BTreeMap::new();
        texts.insert("jud/01/01.md".to_string(), Some(hard.clone()));
        texts.insert("jud/01/02.md".to_string(), Some("The second note.\n".to_string()));
        tree.add_dir("en_tn", &TreeData { files, texts: texts.into_iter().collect() });
        tree
    };
    let run = |compat: ReaderCompat| {
        let dtos = vec![Dto { lang_code: "en".into(), lang_name: "English".into(), resource_type: "tn".into(), resource_type_name: String::new(), book_code: "jud".into(), lang_direction: Direction::Ltr, dir: "en_tn".into() }];
        let reqs = vec![Req { lang_code: "en".into(), resource_type: "tn".into(), book_code: "jud".into() }];
        let settings = ReaderSettings { generate_docx: true, show_tn_book_intro: true, compat, xref_links: false, heading_names: BTreeMap::new(), own_names: BTreeMap::new() };
        read_books(&dtos, &reqs, &tree, &settings)
    };
    let as_built = run(ReaderCompat::as_built());
    let fixed = run(ReaderCompat::fixed()).expect("the product reads the rest of the resource");
    match as_built {
        Err(e) => {
            assert_eq!(e.kind, "re.error", "{e:?}");
            assert_eq!(fixed.unread.len(), 1, "{:?}", fixed.unread);
            assert!(fixed.unread[0].path.ends_with("01.md") && fixed.unread[0].why.contains("pattern"), "{:?}", fixed.unread[0]);
            assert_eq!(fixed.tn[0].chapters.0[0].1.verses.len(), 1, "the other note is read");
        }
        Ok(_) => panic!("the pattern did not give up: make the line harder"),
    }
}
