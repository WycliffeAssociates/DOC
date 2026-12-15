#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The note of a left-to-right language in a right-to-left cell (flag `note_ltr_fence`, captain 2026-12-15): the English "Text of the bridge 5-6." on its own line in the Arabic column of R2
//! is fenced with a left-to-right mark (U+200E) on each side, so LibreOffice's PDF ends the sentence with its full stop on the right as Word does. Decided by the note's language: an Arabic
//! note in an Arabic cell, and every note of a left-to-right document, is written as before. The documents are written to `DOC_RTL_NOTE_OUT` when it is set (the captain's samples).

#[path = "numbers_fixtures.rs"]
mod fixtures;
#[path = "note_fixtures.rs"]
mod notes;
mod support;

use doc_l10n::{shipped_store_baseline as shipped_store, Approval, Labeler};
use doc_passages::{BibleReference, BibleReferenceWithAvailability, Compat, LangInput, PassagesDocJob, PassagesRequest};
use doc_verse::BookVerses;
use fixtures::{lang, rtl_cases, Case, Lang};

const LRM: char = '\u{200E}';

fn off() -> Compat {
    Compat::fixed().with_overrides("-note_ltr_fence").unwrap()
}

fn now() -> doc_passages::NowParts {
    doc_passages::NowParts { year: 2026, month: 12, day: 15, hour: 9, minute: 0, second: 0 }
}

fn request(l0: &Lang, l1: &Lang, cases: &[Case]) -> PassagesRequest {
    let mut refs: Vec<BibleReferenceWithAvailability> = Vec::new();
    for cs in cases {
        for l in [l0, l1] {
            let nm = if l.code == l0.code { format!("[{}] {}", cs.id, fixtures::name(cs.book, l.code)) } else { fixtures::name(cs.book, l.code).to_string() };
            refs.push(BibleReferenceWithAvailability {
                reference: BibleReference { lang_code: Some(l.code.to_string()), book_code: cs.book.to_string(), book_name: nm, start_chapter: cs.chapter, start_chapter_verse_ref: cs.spec.to_string(), end_chapter: cs.end.map(|e| e.0), end_chapter_verse_ref: cs.end.map(|e| e.1.to_string()) },
                is_available: true,
            });
        }
    }
    PassagesRequest { lang0_code: l0.code.into(), lang0_name: l0.code.into(), lang1_code: Some(l1.code.into()), lang1_name: Some(l1.code.into()), bible_references: refs }
}

fn job_of(labeler: &Labeler, req: &PassagesRequest, l0: &Lang, l1: &Lang, rtl: [bool; 2], compat: &Compat) -> PassagesDocJob {
    let books0: Vec<BookVerses> = l0.books.iter().map(|b| b.1.clone()).collect();
    let books1: Vec<BookVerses> = l1.books.iter().map(|b| b.1.clone()).collect();
    let built = doc_passages::build(req, &LangInput { usfm_type: "ulb", books: &books0, scheme: None }, &LangInput { usfm_type: "ulb", books: &books1, scheme: None }, compat).expect("build");
    let mut job = doc_passages::build_job_with(labeler, req, &built, &now(), compat);
    if rtl.iter().any(|r| *r) {
        job.rtl = doc_passages_handler::docx::rtl_layout(&labeler.resolve(doc_l10n::Group::Passages, l0.code).language, &[(l0.code, rtl[0]), (l1.code, rtl[1])]);
    }
    job
}

/// R1-R5: Arabic and English, English notes in the Arabic column (no approved Arabic text of the note exists).
fn r_cases(compat: &Compat) -> PassagesDocJob {
    let ar = lang("ar", &[("jhn", fixtures::JHN_AR)]);
    let en = lang("en", &[("jhn", fixtures::JHN_EN_FOR_AR)]);
    let req = request(&ar, &en, &rtl_cases());
    job_of(&Labeler::with_store(shipped_store(Approval::Required)), &req, &ar, &en, [true, false], compat)
}

fn docx(job: &PassagesDocJob) -> Vec<u8> {
    doc_passages_handler::docx::passages_docx(job).unwrap()
}

fn paragraphs_with(xml: &str, needle: &str) -> Vec<String> {
    xml.split("<w:p>").filter(|p| p.contains(needle)).map(str::to_string).collect()
}

#[test]
fn the_english_bridge_note_in_the_arabic_column_is_fenced_on_its_own_bidi_line() {
    let xml = support::part(&docx(&r_cases(&Compat::fixed())), "word/document.xml");
    let notes = paragraphs_with(&xml, "Text of the bridge 5-6.");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("<w:bidi/>"), "{}", notes[0]);
    assert!(notes[0].contains(&format!(">{LRM}Text of the bridge 5-6.{LRM}</w:t>")), "{}", notes[0]);
}

#[test]
fn with_the_flag_off_the_document_is_the_one_before_and_the_flag_only_adds_the_marks() {
    let on = support::part(&docx(&r_cases(&Compat::fixed())), "word/document.xml");
    let before = support::part(&docx(&r_cases(&off())), "word/document.xml");
    assert!(!before.contains(LRM), "no left-to-right mark in the document before");
    assert!(on.matches(LRM).count() >= 2);
    assert_eq!(on.replace(LRM, ""), before, "the marks are the only difference");
    assert!(before.contains("Text of the bridge 5-6.</w:t>"));
}

#[test]
fn an_arabic_note_in_an_arabic_column_and_a_left_to_right_document_are_the_same_bytes_with_the_flag_on_or_off() {
    let draft = Labeler::with_store(shipped_store(Approval::Draft));
    let ar = lang("arb", &[("jhn", notes::JHN_AR), ("jud", notes::JUD_AR)]);
    let en = lang("en", &[("jhn", notes::JHN_EN), ("psa", notes::PSA_EN)]);
    let req = request_samples(&ar, &en, &notes::ar_samples());
    let a = job_of(&draft, &req, &ar, &en, [true, false], &Compat::fixed());
    let b = job_of(&draft, &req, &ar, &en, [true, false], &off());
    assert_eq!(docx(&a), docx(&b), "Arabic notes in the Arabic column, English column left to right");
    let es = lang("es-419", &[("jhn", notes::JHN_ES)]);
    let req = request_samples(&en, &es, &notes::es_samples());
    let a = job_of(&draft, &req, &en, &es, [false, false], &Compat::fixed());
    let b = job_of(&draft, &req, &en, &es, [false, false], &off());
    assert_eq!(docx(&a), docx(&b), "a left-to-right document");
}

fn request_samples(l0: &Lang, l1: &Lang, samples: &[notes::Sample]) -> PassagesRequest {
    let mut refs: Vec<BibleReferenceWithAvailability> = Vec::new();
    for sm in samples {
        for l in [l0, l1] {
            let nm = if l.code == l0.code { format!("[{}] {}", sm.id, notes::name(sm.book, l.code)) } else { notes::name(sm.book, l.code).to_string() };
            refs.push(BibleReferenceWithAvailability {
                reference: BibleReference { lang_code: Some(l.code.to_string()), book_code: sm.book.to_string(), book_name: nm, start_chapter: sm.chapter, start_chapter_verse_ref: sm.spec.to_string(), end_chapter: None, end_chapter_verse_ref: None },
                is_available: true,
            });
        }
    }
    PassagesRequest { lang0_code: l0.code.into(), lang0_name: l0.code.into(), lang1_code: Some(l1.code.into()), lang1_name: Some(l1.code.into()), bible_references: refs }
}

/// The Word files for the captain's hand test: R1-R5 with the flag on and, as `-before`, with it off (the document as it was).
#[test]
fn the_documents_are_written_when_asked() {
    let Ok(dir) = std::env::var("DOC_RTL_NOTE_OUT") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/passages-rtl-R1-R5.docx"), docx(&r_cases(&Compat::fixed()))).unwrap();
    std::fs::write(format!("{dir}/passages-rtl-R1-R5-before.docx"), docx(&r_cases(&off()))).unwrap();
}
