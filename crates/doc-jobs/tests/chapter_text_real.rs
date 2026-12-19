//! The guard on the chapter text of the Word look (`doc_jobs::chapter_text`, `doc_canon::chapter_text`) over the pinned repositories (`DOC_VERSE_PINS`, CI's
//! `verse-corpus` job; skipped without them): every book of every repository that has scripture is read the way the job reads it (the file or the stitched chunk
//! files, the characters a Word file cannot hold left out, the chapter labels taken out), each chapter is rendered in the look and compared with its source text.
//!
//! The guard must not speak about a chapter the look prints in full. The chapters it names here are written down with what was found in them (`KNOWN`): a real
//! difference between the look and the list of verses stays listed until it is fixed; a mistake of the guard is fixed in the guard. The lines are printed
//! (`--nocapture`) for the report.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use doc_acquire::DiskRepo;
use doc_jobs::pipeline::{find_usfm, UsfmFound};
use doc_lookup::reader::{RepoReader, Workspace};

fn pins() -> Option<PathBuf> {
    match std::env::var("DOC_VERSE_PINS") {
        Ok(p) if std::path::Path::new(&p).is_dir() => Some(PathBuf::from(p)),
        _ => {
            assert!(std::env::var("DOC_VERSE_PINS_REQUIRED").is_err(), "DOC_VERSE_PINS_REQUIRED is set but DOC_VERSE_PINS is not set (or not a directory): the real-corpus test must run here, not skip");
            eprintln!("DOC_VERSE_PINS is not set: the real-repository test needs the pinned checkouts (CI: the `verse-corpus` job); skipped");
            None
        }
    }
}

/// The chapters the guard names in the pinned repositories, `(repository, book, chapter)`. One cause in all of them: text on the line of a `\\b` marker (a blank line), or
/// a verse that follows it in the same paragraph. That text is in the list of verses and the look prints no `\\b` paragraph, so it is not in the Word file or the PDF
/// of a chapter layout: Micah 7:8 (its first line), Matthew 10:36 (the whole verse) and Revelation 7:15 (`they are before the throne of God`) of the English ULB;
/// the end of Deuteronomy 4:5 and the line after the table of Revelation 7 of the Indonesian AYT; whole verses of the Tok Pisin ULB (Isaiah 57:14, Revelation 18:9-10
/// and others). The guard is right about each; they stay here until the look prints that text.
const KNOWN: &[(&str, &str, u32)] = &[
    ("en_ulb", "mic", 7),
    ("en_ulb", "mat", 10),
    ("en_ulb", "rev", 7),
    ("id_ayt", "deu", 4),
    ("id_ayt", "rev", 7),
    ("tpi_ulb", "isa", 57),
    ("tpi_ulb", "isa", 65),
    ("tpi_ulb", "hos", 4),
    ("tpi_ulb", "mic", 7),
    ("tpi_ulb", "mat", 10),
    ("tpi_ulb", "mat", 11),
    ("tpi_ulb", "rev", 18),
];

#[test]
fn the_guard_names_no_chapter_of_the_pinned_repositories_that_the_look_prints_in_full() {
    let Some(pins) = pins() else { return };
    let started = std::time::Instant::now();
    let mut dirs: Vec<String> = std::fs::read_dir(&pins).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    dirs.sort();
    let (mut repos, mut books, mut chapters, mut verses) = (0usize, 0usize, 0usize, 0usize);
    let mut hits: Vec<(String, String, u32)> = Vec::new();
    let mut per_repo: BTreeMap<String, usize> = BTreeMap::new();
    let opts = doc_canon::look::UlbOptions::default();
    for dir in &dirs {
        let reader: Arc<dyn RepoReader> = Arc::new(DiskRepo::new(pins.join(dir)));
        let ws = Workspace::new(vec![(dir.clone(), reader.clone())]);
        let mut any = false;
        for (book, _, _) in doc_model::tables::BOOKS.iter() {
            let source = match find_usfm(&ws, reader.as_ref(), dir, book).unwrap() {
                UsfmFound::None => continue,
                UsfmFound::Single(path) => ws.read(&path).unwrap().unwrap_or_default(),
                UsfmFound::Writer(files) => doc_canon::stitch::stitch_writer_book(&files, book, ""),
            };
            let source = doc_lookup::pytext::remove_xml_incompatible_chars(&source);
            let source = doc_canon::chapter_labels::remove_chapter_labels(&source);
            let model = doc_canon::usfm::parse_book(&source);
            if model.chapters.is_empty() {
                continue;
            }
            any = true;
            books += 1;
            chapters += model.chapters.len();
            verses += model.chapters.iter().map(|c| c.verses.len()).sum::<usize>();
            let contents: Vec<String> = model.chapters.iter().map(|c| doc_canon::look::ulb_chapter_html(c, &opts)).collect();
            for n in doc_jobs::chapter_text::chapters_that_differ(&model, contents.iter().map(String::as_str)) {
                let c = model.chapters.iter().find(|c| c.number == n).unwrap();
                let html = &contents[model.chapters.iter().position(|c| c.number == n).unwrap()];
                let (got, want) = (doc_canon::chapter_text::printed(html), doc_canon::chapter_text::expected(c));
                eprintln!("HIT {dir} {book} {n}: {}", first_difference(&got.text, &want.text).or_else(|| first_difference(&got.headings, &want.headings).map(|d| format!("headings: {d}"))).unwrap_or_default());
                hits.push((dir.clone(), book.to_string(), n));
                *per_repo.entry(dir.clone()).or_default() += 1;
            }
        }
        repos += usize::from(any);
    }
    eprintln!("chapter text guard: {repos} repositories with scripture, {books} books, {chapters} chapters, {verses} verses; {} chapter(s) named in {:.1} s ({})", hits.len(), started.elapsed().as_secs_f64(), if cfg!(debug_assertions) { "debug build" } else { "release build" });
    for (repo, n) in &per_repo {
        eprintln!("chapter text guard: {repo}: {n} chapter(s)");
    }
    assert!(books > 100 && chapters > 2_000, "the pinned repositories were read: {books} books, {chapters} chapters");
    let known: Vec<(String, String, u32)> = KNOWN.iter().map(|(r, b, c)| ((*r).to_string(), (*b).to_string(), *c)).collect();
    let unexpected: Vec<_> = hits.iter().filter(|h| !known.contains(h)).collect();
    assert!(unexpected.is_empty(), "the guard names chapters that are not written down: {unexpected:?}");
    // a chapter written down that the guard no longer names, in a repository that was read: the list is out of date
    let stale: Vec<_> = known.iter().filter(|k| dirs.contains(&k.0) && !hits.contains(k)).collect();
    assert!(stale.is_empty(), "chapters written down that the guard no longer names (take them out of the list): {stale:?}");
}

/// Where two strings of letters part: the printed letters and the source's letters around the first place they differ.
fn first_difference(printed: &str, source: &str) -> Option<String> {
    if printed == source {
        return None;
    }
    let (p, s): (Vec<char>, Vec<char>) = (printed.chars().collect(), source.chars().collect());
    let at = p.iter().zip(&s).position(|(a, b)| a != b).unwrap_or(p.len().min(s.len()));
    let cut = |v: &[char]| v[at.saturating_sub(30)..v.len().min(at + 40)].iter().collect::<String>();
    Some(format!("at letter {at} of {} printed and {} of the source: printed `{}`, source `{}`", p.len(), s.len(), cut(&p), cut(&s)))
}
