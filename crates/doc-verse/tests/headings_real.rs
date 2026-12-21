//! The heading lines of real Bibles in a DOC chapter (SF-1, F2), on the pinned repositories: every title of a psalm (`\d`) of the English and the Brazilian Portuguese
//! ULB is in the Word look's chapter and in DOC's own HTML, above the chapter number, and the five book headings of the English Psalms (`\ms Book One` ... with
//! `\mr (Psalms 1-41)`), which the source writes before the `\c` they lead into, open that chapter. The verse rows of a verse layout have none of them.
//!
//! `DOC_VERSE_PINS` names the directory of pinned checkouts (CI: `ci/fetch_pins.sh`); without it the test says so and passes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use doc_canon::look::{ulb_chapter_html, UlbOptions};
use doc_canon::notes::{chapter_html_doc, chapter_verses, NoteIds, Shape};
use doc_canon::usfm::parse_book;

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The `\d` lines of the source that have words and no other marker (a title with a footnote or a character marker is not compared word for word here), by chapter.
fn plain_titles(source: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut chapter = 0;
    for line in source.lines() {
        let line = line.trim();
        if let Some(n) = line.strip_prefix("\\c ") {
            chapter = n.trim().parse().unwrap_or(0);
        } else if let Some(text) = line.strip_prefix("\\d ") {
            if !text.trim().is_empty() && !text.contains('\\') {
                out.push((chapter, collapse(text)));
            }
        }
    }
    out
}

fn psalms(pins: &str, repo: &str) -> Option<String> {
    let dir = Path::new(pins).join(repo);
    let file = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_uppercase().ends_with("PSA.USFM")))?;
    // as the document pipeline reads a book: the `\\cl` chapter labels come out unless a request asks for them
    std::fs::read_to_string(file).ok().map(|text| doc_canon::chapter_labels::remove_chapter_labels(&text))
}

#[test]
fn the_titles_of_the_psalms_of_the_real_bibles_are_printed() {
    let Ok(pins) = std::env::var("DOC_VERSE_PINS") else {
        assert!(std::env::var("DOC_VERSE_PINS_REQUIRED").is_err(), "DOC_VERSE_PINS_REQUIRED is set but DOC_VERSE_PINS is not set: the real-corpus test must run here, not skip");
        eprintln!("DOC_VERSE_PINS not set: the heading test on real Bibles needs the pinned repositories (CI only)");
        return;
    };
    for (repo, at_least) in [("en_ulb", 100), ("pt-br_ulb", 100)] {
        let source = psalms(&pins, repo).unwrap_or_else(|| panic!("no Psalms in {pins}/{repo}"));
        let model = parse_book(&source);
        let titles = plain_titles(&source);
        assert!(titles.len() >= at_least, "{repo}: {} titles", titles.len());
        for (chapter, title) in &titles {
            let c = model.chapters.iter().find(|c| c.number == *chapter).unwrap_or_else(|| panic!("{repo}: no chapter {chapter}"));
            let look = ulb_chapter_html(c, &UlbOptions::default());
            let line = format!("<p class=\"ulb-title\">{}</p>\n", escape(title));
            let number = format!("<p class=\"ulb-chapter-num\">{chapter}</p>\n");
            assert!(look.contains(&line), "{repo} Psalm {chapter}: {title}\n{}", &look[..look.len().min(600)]);
            assert!(look.find(&line) < look.find(&number), "{repo} Psalm {chapter}: the title is above the chapter number");
            let own = chapter_html_doc(c, &NoteIds::default());
            assert!(own.contains(&format!("<div class=\"doc-heading-title\">{}</div>\n", escape(title))), "{repo} Psalm {chapter}: {title}");
            for shape in [Shape::Doc, Shape::Look] {
                for row in chapter_verses(c, &NoteIds::default(), shape) {
                    assert!(!row.html.contains("ulb-title") && !row.html.contains("doc-heading"), "{repo} Psalm {chapter}:{}", row.label);
                }
            }
        }
        // the title is in no verse's text: STET and Passages read these
        for c in &model.chapters {
            for (chapter, title) in titles.iter().filter(|(n, _)| *n == c.number) {
                assert!(c.verses.iter().all(|v| !v.text.contains(title.as_str())), "{repo} Psalm {chapter}");
            }
        }
        println!("{repo}: {} titles of psalms printed in both chapter shapes", titles.len());
    }
    // the five books of the English Psalms: each heading and its reference line open the chapter the source writes them before
    let model = parse_book(&psalms(&pins, "en_ulb").unwrap());
    for (chapter, book, range) in [(1, "Book One", "(Psalms 1-41)"), (42, "Book Two", "(Psalms 42-72)"), (73, "Book Three", "(Psalms 73-89)"), (90, "Book Four", "(Psalms 90-106)"), (107, "Book Five", "(Psalms 107-150)")] {
        let c = model.chapters.iter().find(|c| c.number == chapter).unwrap();
        let look = ulb_chapter_html(c, &UlbOptions::default());
        assert!(look.starts_with(&format!("<p class=\"ulb-heading\">{book}</p>\n<p class=\"ulb-reference\">{range}</p>\n")), "Psalm {chapter}: {}", &look[..look.len().min(300)]);
        let before = model.chapters.iter().find(|c| c.number + 1 == chapter);
        if let Some(before) = before {
            assert!(!ulb_chapter_html(before, &UlbOptions::default()).contains(book), "Psalm {}: {book} is not at its foot", before.number);
        }
    }
}
