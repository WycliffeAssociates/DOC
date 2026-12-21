#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The `stet.docx` handler end to end over a fake catalog and a fake acquirer, with the crafted STET source of the core experiment (`stet_en.docx`: the two
//! shapes of the fourth column, a reference to a chapter that does not exist, a book name that is neither language's): the job JSON and the findings file it
//! leaves, the Word document next to them, the key (DOC's in `as_built`, with `_c<8 hex>` for another flag set, the default set included), the cache (the document's
//! freshness), the email (a fake SMTP server: fresh, cache hit, once per task) and the permanent failures.

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use doc_app::{App, AppConfig};
use doc_jobs::clock::Clock;
use doc_jobs::email::{EmailConfig, SmtpTls};
use doc_jobs::mem_store::MemStore;
use doc_jobs::model::Progress;
use doc_jobs::output::Dirs;
use doc_lookup::catalog::Query;
use doc_lookup::reader::MemRepo;
use doc_model::model::BookCode;
use doc_model::names::{NameProvider, ProvidedName};
use doc_ports::{Acquired, Acquisition, Acquirer, Catalog, CatalogError, CatalogSnapshot, Deadline, Freshness, RepoRequest};
use doc_stet::Compat;
use doc_stet_handler::{docx_path, job_path, RunInfo, StetConfig, StetHandler};
use serde_json::{json, Value};

struct NoNames;
impl NameProvider for NoNames {
    fn national_name(&self, _lang: &str, _book: BookCode) -> Option<ProvidedName> {
        None
    }
    fn chapter_count(&self, _book: BookCode) -> Option<u32> {
        None
    }
}

struct FakeCatalog;

impl Catalog for FakeCatalog {
    fn snapshot(&self, query: Query, _deadline: Deadline) -> impl Future<Output = Result<Arc<CatalogSnapshot>, CatalogError>> + Send {
        let body = match query {
            Query::Primary => {
                let row = |url: &str, rt: &str, lang: &str, name: &str| format!(r#"{{"repo_url":"{url}","content":{{"resource_type":"{rt}","language":{{"english_name":"{name}","ietf_code":"{lang}","national_name":"{name}","direction":"ltr"}}}}}}"#);
                let rows = [row("https://content.example.org/WycliffeAssociates/en_ulb", "ulb", "en", "English"), row("https://content.example.org/WycliffeAssociates/es-419_ulb", "ulb", "es-419", "Spanish")];
                // gu: a ULB repository whose books have no verse text, and a regular repository per book that has it; hi: both have it
                let mut rows = rows.to_vec();
                for lang in ["gu", "hi"] {
                    rows.push(row(&format!("https://content.example.org/WA-Catalog/{lang}_ulb"), "ulb", lang, lang));
                    for (_, code, ..) in BOOKS {
                        rows.push(row(&format!("https://content.example.org/Someone/{lang}_{}_text_reg", code.to_lowercase()), "reg", lang, lang));
                    }
                }
                format!(r#"{{"data":{{"git_repo":[{}]}}}}"#, rows.join(","))
            }
            Query::Augmented => r#"{"data":{"git_repo":[]}}"#.to_string(),
        };
        std::future::ready(Ok(Arc::new(CatalogSnapshot::new(1, query, Arc::new(body.into_bytes()), false, 0))))
    }
}

/// `(file, code, name, chapter, verses)` of the books the crafted source refers to.
const BOOKS: &[(&str, &str, &str, u32, u32)] = &[("41-MRK", "MRK", "Mark", 9, 46), ("42-LUK", "LUK", "Luke", 1, 48), ("43-JHN", "JHN", "John", 3, 18), ("45-ROM", "ROM", "Romans", 8, 16), ("49-EPH", "EPH", "Ephesians", 2, 9), ("58-HEB", "HEB", "Hebrews", 11, 1)];

fn usfm(tag: &str, code: &str, name: &str, chapter: u32, verses: u32) -> String {
    let mut s = format!("\\id {code}\n\\h {name}\n\\c {chapter}\n\\p\n");
    for v in 1..=verses {
        s.push_str(&format!("\\v {v} {tag} {code} {chapter}:{v}\n"));
    }
    s
}

#[derive(Clone)]
struct FakeGit(Arc<AtomicUsize>);

impl Acquirer for FakeGit {
    fn acquire(&self, repos: &[RepoRequest], _deadline: Deadline) -> impl Future<Output = Acquisition> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        let acquired = repos
            .iter()
            .map(|r| {
                let tag = match r.segment.as_str() {
                    s if s.starts_with("es-419") => "es",
                    "hi_ulb" => "hi-ulb",
                    s if s.starts_with("hi_") => "hi-reg",
                    s if s.starts_with("gu_") && s != "gu_ulb" => "gu-reg",
                    _ => "en",
                };
                let mut repo = MemRepo::new();
                for (file, code, name, chapter, verses) in BOOKS {
                    // gu's ULB has the books, with the verse markers and no verse text
                    let text = if r.segment == "gu_ulb" { (1..=*verses).fold(format!("\\id {code}\n\\h {name}\n\\c {chapter}\n\\p\n"), |a, v| a + &format!("\\v {v}\n")) } else { usfm(tag, code, name, *chapter, *verses) };
                    repo = repo.with(&format!("{file}.usfm"), &text);
                }
                Acquired { url: r.url.clone(), segment: r.segment.clone(), reader: Arc::new(repo), freshness: Freshness::Fetched, age_secs: 0, refresh_error: None, root: None }
            })
            .collect();
        std::future::ready(Acquisition { acquired, failed: Vec::new() })
    }
}

fn stet_dir(dir: &std::path::Path) -> std::path::PathBuf {
    let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/stet-passages/stet_crafted/stet_en.docx");
    let to = dir.join("data");
    std::fs::create_dir_all(&to).unwrap();
    std::fs::copy(src, to.join("stet_en.docx")).unwrap();
    to
}

fn handler<A: Acquirer>(dir: &std::path::Path, compat: Compat, git: A) -> StetHandler<FakeCatalog, A, MemStore> {
    handler_with(dir, compat, git, None)
}

/// The tests of the handler's own fallback and of the empty-column notice run with the offer list as DOC has it (`offer_needs_verse_text: false`): those are the cases the handler's
/// own check is the safety net for.
fn handler_with<A: Acquirer>(dir: &std::path::Path, compat: Compat, git: A, email: Option<EmailConfig>) -> StetHandler<FakeCatalog, A, MemStore> {
    handler_offering(dir, compat, git, email, false)
}

fn handler_offering<A: Acquirer>(dir: &std::path::Path, compat: Compat, git: A, email: Option<EmailConfig>, offer_needs_verse_text: bool) -> StetHandler<FakeCatalog, A, MemStore> {
    let app = Arc::new(App::new(FakeCatalog, git, Arc::new(NoNames), AppConfig { offer_needs_verse_text, ..AppConfig::default() }));
    StetHandler {
        app,
        store: Arc::new(MemStore::new()),
        cfg: StetConfig { dirs: Dirs::new(dir.join("out")), stet_dir: stet_dir(dir), fresh_for: Duration::from_secs(3600), locate: Duration::from_secs(20), provision: Duration::from_secs(20), compat, clock: Clock::fixed(1_700_000_000), email, email_body_template: None, labeler: doc_l10n::Labeler::shipped(), findings: true },
    }
}

/// The acquirer after a refresh that failed while an earlier copy exists: every repository is served as that copy, with the reason and its age.
#[derive(Clone)]
struct StaleGit(FakeGit);

impl Acquirer for StaleGit {
    fn acquire(&self, repos: &[RepoRequest], deadline: Deadline) -> impl Future<Output = Acquisition> + Send {
        let fresh = self.0.acquire(repos, deadline);
        async move {
            let mut acquisition = fresh.await;
            for a in &mut acquisition.acquired {
                a.freshness = Freshness::Stale;
                a.age_secs = 86_400;
                a.refresh_error = Some("clone exceeded 180 s and was killed".into());
            }
            acquisition
        }
    }
}

/// The catalog after a refresh that failed while a snapshot is held: the snapshot of two hours ago, marked stale.
struct StaleCatalog;

impl Catalog for StaleCatalog {
    fn snapshot(&self, query: Query, deadline: Deadline) -> impl Future<Output = Result<Arc<CatalogSnapshot>, CatalogError>> + Send {
        let fresh = FakeCatalog.snapshot(query, deadline);
        async move { fresh.await.map(|s| Arc::new(s.relabelled(true, 7_200))) }
    }
}

fn handler_over<C: Catalog, A: Acquirer>(dir: &std::path::Path, catalog: C, git: A) -> StetHandler<C, A, MemStore> {
    let app = Arc::new(App::new(catalog, git, Arc::new(NoNames), AppConfig::default()));
    StetHandler {
        app,
        store: Arc::new(MemStore::new()),
        cfg: StetConfig { dirs: Dirs::new(dir.join("out")), stet_dir: stet_dir(dir), fresh_for: Duration::from_secs(3600), locate: Duration::from_secs(20), provision: Duration::from_secs(20), compat: Compat::as_built(), clock: Clock::fixed(1_700_000_000), email: None, email_body_template: None, labeler: doc_l10n::Labeler::shipped(), findings: true },
    }
}

fn findings_of(dir: &std::path::Path, key: &str) -> Vec<Value> {
    serde_json::from_slice(&std::fs::read(Dirs::new(dir.join("out")).findings_path(key)).unwrap()).unwrap()
}

/// A finding that says the catalog itself was an earlier copy.
fn earlier_catalog(findings: &[Value]) -> bool {
    with_code(findings, "catalog_served_stale").iter().any(|f| f["detail"].as_str().is_some_and(|d| d.contains("ago was served")))
}

fn with_code<'a>(findings: &'a [Value], code: &str) -> Vec<&'a Value> {
    findings.iter().filter(|f| f["code"] == code).collect()
}

#[tokio::test]
async fn a_document_made_from_an_earlier_copy_of_a_repository_says_so_once_for_each_repository() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler_over(dir.path(), FakeCatalog, StaleGit(FakeGit(Arc::new(AtomicUsize::new(0)))));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let findings = findings_of(dir.path(), &key);
    let stale = with_code(&findings, "repo_served_stale");
    let mut repos: Vec<&str> = stale.iter().map(|f| f["repo"].as_str().unwrap()).collect();
    repos.sort_unstable();
    // the book lists, the type check and the document's own acquisition each met the same copies: one finding for each repository, not one for each call
    let mut once = repos.clone();
    once.dedup();
    assert_eq!(repos, once, "a repository is named once");
    for text in ["https://content.example.org/WycliffeAssociates/en_ulb", "https://content.example.org/WycliffeAssociates/es-419_ulb"] {
        assert!(repos.contains(&text), "the repository the document's text was read from: {text} in {repos:?}");
    }
    for f in &stale {
        assert_eq!(f["severity"], "warning");
        let detail = f["detail"].as_str().unwrap();
        assert!(detail.contains("clone exceeded 180 s and was killed") && detail.contains("86400"), "the reason and the age of the copy: {detail}");
    }
    assert!(!earlier_catalog(&findings), "the catalog was fresh");
}

#[tokio::test]
async fn a_document_made_from_an_earlier_copy_of_the_catalog_says_so_once() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler_over(dir.path(), StaleCatalog, FakeGit(Arc::new(AtomicUsize::new(0))));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let findings = findings_of(dir.path(), &key);
    // (the same code also says that rows of the second, small catalog query came from the committed snapshot: that finding is another sentence and stays)
    let stale: Vec<&Value> = with_code(&findings, "catalog_served_stale").into_iter().filter(|f| f["detail"].as_str().is_some_and(|d| d.contains("ago was served"))).collect();
    assert_eq!(stale.len(), 1, "said once, not once for each call that read the catalog: {findings:?}");
    assert_eq!(stale[0]["severity"], "warning");
    assert!(stale[0]["detail"].as_str().unwrap().contains("7200"), "the age of the catalog: {}", stale[0]);
    assert!(with_code(&findings, "repo_served_stale").is_empty(), "the repositories were fresh");
}

#[tokio::test]
async fn a_document_made_from_fresh_sources_has_neither_finding() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler_over(dir.path(), FakeCatalog, FakeGit(Arc::new(AtomicUsize::new(0))));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let findings = findings_of(dir.path(), &key);
    assert!(with_code(&findings, "repo_served_stale").is_empty() && !earlier_catalog(&findings), "{findings:?}");
}

fn run() -> RunInfo {
    RunInfo::once("task-1")
}

fn payload(lang0: &str, lang1: &str) -> String {
    json!({"lang0_code": lang0, "lang1_code": lang1, "use_increased_line_spacing": false}).to_string()
}

fn noop(_: Progress) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async {})
}

fn read(dir: &std::path::Path, key: &str) -> (Value, Vec<Value>) {
    let dirs = Dirs::new(dir.join("out"));
    let job = serde_json::from_slice(&std::fs::read(job_path(&dirs, key)).unwrap()).unwrap();
    let findings = serde_json::from_slice(&std::fs::read(dirs.findings_path(key)).unwrap()).unwrap();
    (job, findings)
}

#[tokio::test]
async fn the_job_and_the_findings_are_written_under_docs_key_and_the_second_request_is_a_cache_hit() {
    let dir = tempfile::tempdir().unwrap();
    let git = FakeGit(Arc::new(AtomicUsize::new(0)));
    let h = handler(dir.path(), Compat::as_built(), git.clone());
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert_eq!(key, "en-es-419_stet_b2e30a4169c2", "DOC's key (the f4_en_es419 oracle's), no suffix in as_built");
    let (job, findings) = read(dir.path(), &key);
    assert_eq!(job["lang0_code"], "en");
    assert_eq!(job["column_headers"].as_array().unwrap().len(), 4);
    let entries = job["entries"].as_array().unwrap();
    assert!(entries.len() >= 8, "{} entries", entries.len());
    // a bold-list row and a marked-up row, in the one document
    let passages = |words: &str| -> Vec<Value> { entries.iter().find(|e| e["words"].as_array().unwrap().iter().any(|w| w == words)).unwrap()["passage_entries"].as_array().unwrap().clone() };
    let love = passages("love");
    assert!(love[0]["source_text"].as_str().unwrap().contains("en JHN 3:16") && love[0]["target_text"].as_str().unwrap().contains("es JHN 3:16"), "{}", love[0]);
    let bold = passages("bold form");
    assert!(bold[0]["source_text_with_bolding"].as_str().unwrap().contains("<b>God</b>"), "{}", bold[0]);
    let codes: Vec<&str> = findings.iter().map(|f| f["code"].as_str().unwrap()).collect();
    assert!(codes.contains(&"compat_flags"), "{codes:?}");
    assert!(!codes.contains(&"email_waits_for_writer"), "the writer exists: nothing waits for it any more");
    // the Word document is the cache's file, next to the job and the findings, and a whole docx
    let dirs = Dirs::new(dir.path().join("out"));
    let docx = std::fs::read(docx_path(&dirs, &key)).unwrap();
    for (n, bytes) in doc_docx::package::read_parts(&docx).unwrap() {
        roxmltree::Document::parse(std::str::from_utf8(&bytes).unwrap()).unwrap_or_else(|e| panic!("{n}: {e}"));
    }
    assert_eq!(docx_path(&dirs, &key).file_name().unwrap().to_str().unwrap(), format!("{key}.docx"));
    assert!(codes.contains(&"book_name_unresolved"), "a book name that is neither language's is a finding (Jonas): {codes:?}");
    assert!(codes.contains(&"chapter_missing"), "John 99:1 has no chapter: {codes:?}");
    // the same request again: served from the job file, nothing cloned
    let before = git.0.load(Ordering::SeqCst);
    assert_eq!(h.make(noop, &payload("en", "es-419"), &run()).await.unwrap(), key);
    assert_eq!(git.0.load(Ordering::SeqCst), before, "a fresh document means no clone");
}

#[tokio::test]
async fn another_flag_set_is_another_file_and_the_bullet_flag_is_one_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let a = handler(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0)))).make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let on = Compat::as_built().with_overrides("bullet_styles").unwrap();
    let b = handler(dir.path(), on, FakeGit(Arc::new(AtomicUsize::new(0)))).make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert_ne!(a, b);
    assert!(b.starts_with(&format!("{a}_c")), "{a} {b}");
    let (job, findings) = read(dir.path(), &b);
    assert!(job["compat"].as_array().unwrap().iter().any(|f| f == "bullet_styles"), "the resolved flag set is in the job: {}", job["compat"]);
    assert!(findings.iter().any(|f| f["code"] == "definition_style_read_as_bullet"), "the flag says which styles it read as list items");
}

#[tokio::test]
async fn a_language_with_no_strings_no_source_file_or_no_usfm_resource_fails_permanently() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))));
    let not_json = h.make(noop, "{}", &run()).await.unwrap_err();
    assert!(!not_json.retryable(), "{not_json}");
    let no_strings = h.make(noop, &payload("xx", "en"), &run()).await.unwrap_err();
    assert!(!no_strings.retryable(), "{no_strings}");
    // `fr` has strings but its source file is not in this directory
    let no_file = h.make(noop, &payload("fr", "en"), &run()).await.unwrap_err();
    assert!(!no_file.retryable() && no_file.to_string().contains("stet_fr.docx"), "{no_file}");
    // the target has no USFM resource in the catalog: DOC's KeyError at the first passage
    let no_usfm = h.make(noop, &payload("en", "sw"), &run()).await.unwrap_err();
    assert!(!no_usfm.retryable(), "{no_usfm}");
}

#[tokio::test]
async fn a_language_with_no_bible_is_a_finding_and_the_document_is_made_with_empty_cells() {
    let dir = tempfile::tempdir().unwrap();
    // the product's set: `sw` has no USFM resource in the catalog, which as built is DOC's KeyError at the first passage (the test above); the product makes the document
    let h = handler(dir.path(), Compat::product(), FakeGit(Arc::new(AtomicUsize::new(0))));
    let key = h.make(noop, &payload("en", "sw"), &run()).await.unwrap();
    let (job, findings) = read(dir.path(), &key);
    let f = findings.iter().find(|f| f["code"] == "no_usfm_resource").unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(f["severity"], "warning");
    assert_eq!(f["lang"], "sw");
    assert!(f["message"].as_str().unwrap().contains("empty"), "{f}");
    assert!(!job["entries"].as_array().unwrap().is_empty(), "the entries of the word list are in the document");
    assert!(std::fs::metadata(docx_path(&Dirs::new(dir.path().join("out")), &key)).is_ok(), "the Word document is written");
}

// The Word document: its structure from the crafted source, the default flag set, the cache on its freshness.

fn xml(docx: &[u8], part: &str) -> String {
    String::from_utf8(doc_docx::package::read_parts(docx).unwrap().into_iter().find(|(n, _)| n == part).unwrap().1).unwrap()
}

fn is(n: roxmltree::Node, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name
}

fn kids<'a>(n: roxmltree::Node<'a, 'a>, name: &str) -> Vec<roxmltree::Node<'a, 'a>> {
    n.children().filter(|c| is(*c, name)).collect()
}

#[tokio::test]
async fn the_document_has_a_table_per_word_a_repeating_header_row_cant_split_text_rows_a_checkbox_and_the_ruled_page() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let dirs = Dirs::new(dir.path().join("out"));
    let (job, _) = read(dir.path(), &key);
    let docx = std::fs::read(docx_path(&dirs, &key)).unwrap();
    let body_xml = xml(&docx, "word/document.xml");
    let doc = roxmltree::Document::parse(&body_xml).unwrap();
    let tables: Vec<_> = doc.descendants().filter(|n| is(*n, "tbl")).collect();
    let entries = job["entries"].as_array().unwrap();
    assert_eq!(tables.len(), entries.len(), "one table per word");
    let mut text_rows = 0;
    for (t, e) in tables.iter().zip(entries) {
        let grid: Vec<&str> = kids(kids(*t, "tblGrid")[0], "gridCol").iter().map(|c| c.attribute((doc_ns(), "w")).unwrap()).collect();
        let w: Vec<u32> = grid.iter().map(|g| g.parse().unwrap()).collect();
        assert_eq!(w.iter().sum::<u32>(), 9242, "the text column and a cell margin each side");
        assert_eq!(w[0], w[1], "the first two columns share what the third leaves");
        assert!(w[2] >= 924 && w[2] < 1200, "the third column is at least 10 % and wide enough for 'Status' (English: 1070): {w:?}");
        let rows = kids(*t, "tr");
        assert_eq!(rows.len(), 1 + 2 * e["passage_entries"].as_array().unwrap().len());
        let pr = |r: roxmltree::Node, name: &str| kids(r, "trPr").iter().any(|p| kids(*p, name).len() == 1);
        assert!(pr(rows[0], "tblHeader"), "the header row repeats");
        for (i, r) in rows.iter().enumerate().skip(1) {
            assert!(!pr(*r, "tblHeader"));
            assert_eq!(pr(*r, "cantSplit"), i % 2 == 0, "the text rows (even) do not split, the reference rows do");
        }
        for r in rows.iter().skip(2).step_by(2) {
            text_rows += 1;
            let cells = kids(*r, "tc");
            assert!(cells[2].descendants().any(|n| is(n, "t") && n.text() == Some("\u{2610}")), "the checkbox cell");
            assert!(cells[2].descendants().any(|n| is(n, "vAlign")), "vertically centred");
        }
    }
    assert!(text_rows >= 8);
    assert!(body_xml.contains(r#"<w:pStyle w:val="Heading2"/>"#) && !body_xml.contains("Heading1"), "the word is DOC's Heading 2, left aligned");
    assert!(body_xml.contains(r#"<w:tblInd w:w="-108" w:type="dxa"/>"#), "the cell text of the first column starts at the margin");
    // a marked-up reference: its bold word is a bold run, the rest explicitly not bold
    assert!(body_xml.contains(r#"<w:rPr><w:b/></w:rPr><w:t xml:space="preserve">God</w:t>"#) && body_xml.contains(r#"<w:rPr><w:b w:val="0"/></w:rPr>"#), "the marked-up row");
    // the first section ends in a paragraph that carries the header and footer, the ruled page is A4 and a leader tab, the document ends in its own sectPr
    assert!(body_xml.contains(r#"<w:pgSz w:w="11906" w:h="16838"/>"#));
    assert!(body_xml.contains(r#"<w:tab w:val="right" w:leader="underscore" w:pos="9026"/>"#));
    assert_eq!(body_xml.matches("<w:sectPr>").count(), 2, "two sections");
    let header = xml(&docx, "word/header1.xml");
    assert!(header.contains("EN/ES-419") && header.contains(job["header_phrase"].as_str().unwrap()), "{header}");
    let footer = xml(&docx, "word/footer1.xml");
    // the time is ISO (the fixed clock 1_700_000_000), as in DOC and Passages: no per-language date format any more
    assert_eq!(job["footer_text"], "Generated on 2023-11-14 22:13:20");
    assert!(job.get("date_format").is_none(), "the job no longer carries a date format");
    assert!(footer.contains(job["footer_text"].as_str().unwrap()) && footer.contains("PAGE") && !footer.contains("w:pos=") && footer.contains(r#"<w:pStyle w:val="Footer"/>"#), "the footer takes the style's stops (the margins'): {footer}");
}

fn doc_ns() -> &'static str {
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
}

#[tokio::test]
async fn the_default_set_is_as_built_plus_the_bridge_text_and_the_bullet_styles_so_its_key_carries_the_suffix_and_double_spacing_reaches_the_cells() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler(dir.path(), Compat::parity(), FakeGit(Arc::new(AtomicUsize::new(0))));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert!(key.starts_with("en-es-419_stet_b2e30a4169c2_c") && key.len() == "en-es-419_stet_b2e30a4169c2_c".len() + 8, "{key}");
    let (job, _) = read(dir.path(), &key);
    assert_eq!(job["compat"], json!(["bridge_aware_lookup", "bullet_styles"]));
    // double line spacing: a request of its own (the key hashes it), every text paragraph of the text rows has `line=480`
    let spaced = h.make(noop, &json!({"lang0_code": "en", "lang1_code": "es-419", "use_increased_line_spacing": true}).to_string(), &run()).await.unwrap();
    assert_ne!(spaced, key);
    let docx = std::fs::read(docx_path(&Dirs::new(dir.path().join("out")), &spaced)).unwrap();
    let x = xml(&docx, "word/document.xml");
    assert!(x.matches(r#"<w:spacing w:line="480" w:lineRule="auto"/>"#).count() >= 16, "two per text row");
    let plain = std::fs::read(docx_path(&Dirs::new(dir.path().join("out")), &key)).unwrap();
    assert!(!xml(&plain, "word/document.xml").contains(r#"w:lineRule="auto""#));
}

#[tokio::test]
async fn the_cache_is_the_documents_freshness_a_missing_or_torn_document_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = Dirs::new(dir.path().join("out"));
    let git = FakeGit(Arc::new(AtomicUsize::new(0)));
    let h = handler(dir.path(), Compat::as_built(), git.clone());
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let n = git.0.load(Ordering::SeqCst);
    h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert_eq!(git.0.load(Ordering::SeqCst), n, "a fresh document: no clone");
    // the job JSON alone is not the cache: without the document the request is made again
    std::fs::remove_file(docx_path(&dirs, &key)).unwrap();
    h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert!(git.0.load(Ordering::SeqCst) > n && docx_path(&dirs, &key).exists());
    // a torn file (not a whole zip) is not served either
    std::fs::write(docx_path(&dirs, &key), b"PK").unwrap();
    let m = git.0.load(Ordering::SeqCst);
    h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert!(git.0.load(Ordering::SeqCst) > m);
    doc_docx::package::read_parts(&std::fs::read(docx_path(&dirs, &key)).unwrap()).unwrap();
}

// The email, as Passages does it (stage 3b): sent whenever it was asked for and an address was given, a fresh document or a cache hit, once per task.

/// A one-connection-at-a-time SMTP server that accepts everything and keeps the messages it was given.
async fn fake_smtp() -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
    fake_smtp_on(0).await
}

/// The same on a given port (0: any), for a relay that comes up after the first attempt of a job.
async fn fake_smtp_on(port: u16) -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let got = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = got.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { return };
            let sink = sink.clone();
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut r = BufReader::new(r);
                let _ = w.write_all(b"220 fake ready\r\n").await;
                let mut line = String::new();
                let mut data = String::new();
                let mut in_data = false;
                loop {
                    line.clear();
                    if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    if in_data {
                        if line == ".\r\n" {
                            in_data = false;
                            sink.lock().unwrap().push(std::mem::take(&mut data));
                            let _ = w.write_all(b"250 queued\r\n").await;
                        } else {
                            data.push_str(&line);
                        }
                        continue;
                    }
                    let up = line.to_ascii_uppercase();
                    let reply: &[u8] = if up.starts_with("DATA") {
                        in_data = true;
                        b"354 go on\r\n"
                    } else if up.starts_with("QUIT") {
                        let _ = w.write_all(b"221 bye\r\n").await;
                        return;
                    } else {
                        b"250 ok\r\n"
                    };
                    let _ = w.write_all(reply).await;
                }
            });
        }
    });
    (port, got)
}

fn email_cfg(port: u16) -> EmailConfig {
    EmailConfig {
        enabled: true,
        host: "127.0.0.1".into(),
        port,
        tls: SmtpTls::None,
        username: None,
        password: None,
        from: "doc@example.org".into(),
        subject: "Your document".into(),
        ca_file: None,
        timeout: Duration::from_secs(10),
        body_template: None,
        record_ttl: Duration::from_secs(3600),
    }
}

/// A relay that refuses every recipient with `answer` (a relay often repeats the address it refuses) and accepts every other command.
async fn refusing_smtp(answer: &'static str) -> u16 {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut r = BufReader::new(r);
                let _ = w.write_all(b"220 fake ready\r\n").await;
                let mut line = String::new();
                loop {
                    line.clear();
                    if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let reply = if line.to_ascii_uppercase().starts_with("RCPT TO") { format!("{answer}\r\n") } else { "250 ok\r\n".to_string() };
                    let _ = w.write_all(reply.as_bytes()).await;
                }
            });
        }
    });
    port
}

/// The findings file belongs to the document: every request for the same document reads it, and the file server serves it. A note about one request's email is not in it, and
/// neither is the address the relay repeats in its answer.
#[tokio::test]
async fn a_refused_address_leaves_nothing_in_the_findings_file_of_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let port = refusing_smtp("550 5.1.1 <Who@Example.org>: Recipient address rejected").await;
    let h = handler_with(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))), Some(email_cfg(port)));
    let body = with_address(&payload("en", "es-419"), "who@example.org");
    // made with the email asked for, and asked for again from the cache: the same either way
    for task in ["t1", "t2"] {
        let run = RunInfo::once(task);
        let key = h.make(noop, &body, &run).await.unwrap();
        // the requester is told, with the relay's answer and without the address in it
        let told = run.request_findings.list();
        assert_eq!(told.len(), 1, "{task}: {told:?}");
        assert_eq!((told[0]["code"].as_str(), told[0]["severity"].as_str()), (Some("email_not_sent"), Some("warning")), "{task}");
        let message = told[0]["message"].as_str().unwrap();
        assert!(message.contains("550 5.1.1 <address>: Recipient address rejected"), "{task}: {message}");
        assert!(!message.to_lowercase().contains("who@example.org"), "{task}: {message}");
        let text = std::fs::read_to_string(Dirs::new(dir.path().join("out")).findings_path(&key)).unwrap();
        assert!(!text.to_lowercase().contains("who@example.org"), "{task}: the address is in the findings file: {text}");
        assert!(!text.contains("\"email_"), "{task}: a note about one request's email is in the findings file of the document: {text}");
    }
}

/// A person who gave no address asks for a document whose earlier requester's email was not sent: nothing about that email is theirs to read.
#[tokio::test]
async fn a_request_with_no_address_does_not_show_another_request_s_email_note() {
    let dir = tempfile::tempdir().unwrap();
    let dead = { tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port() };
    let h = handler_with(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))), Some(email_cfg(dead)));
    let first = RunInfo::once("t1");
    let key = h.make(noop, &with_address(&payload("en", "es-419"), "reader@example.org"), &first).await.unwrap();
    assert_eq!(request_codes(&first), ["email_not_sent"], "the person whose email was not sent is told");
    let second = RunInfo::once("t2");
    assert_eq!(h.make(noop, &payload("en", "es-419"), &second).await.unwrap(), key, "the same document, from the cache");
    assert!(request_codes(&second).is_empty(), "and the next person is told nothing about it");
    let text = std::fs::read_to_string(Dirs::new(dir.path().join("out")).findings_path(&key)).unwrap();
    assert!(!text.contains("\"email_"), "{text}");
}

fn with_address(body: &str, to: &str) -> String {
    let mut v: Value = serde_json::from_str(body).unwrap();
    v["email_address"] = json!(to);
    v.to_string()
}

#[tokio::test]
async fn the_email_is_sent_when_the_document_is_made_and_again_for_each_request_served_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let (port, got) = fake_smtp().await;
    let git = FakeGit(Arc::new(AtomicUsize::new(0)));
    let h = handler_with(dir.path(), Compat::parity(), git.clone(), Some(email_cfg(port)));
    let body = with_address(&payload("en", "es-419"), "reader@example.org");
    let key = h.make(noop, &body, &RunInfo::once("task-a")).await.unwrap();
    {
        let sent = got.lock().unwrap();
        assert_eq!(sent.len(), 1, "one message for the fresh document");
        assert!(sent[0].contains("To: reader@example.org") && sent[0].contains(&format!("{key}.docx")) && sent[0].contains("wordprocessingml.document"), "{}", sent[0]);
    }
    // the same request again is served from the cache (nothing cloned) and the person who asked for the email gets it
    let clones = git.0.load(Ordering::SeqCst);
    assert_eq!(h.make(noop, &body, &RunInfo::once("task-b")).await.unwrap(), key);
    assert_eq!(git.0.load(Ordering::SeqCst), clones, "a cache hit clones nothing");
    {
        let sent = got.lock().unwrap();
        assert_eq!(sent.len(), 2, "one more message for the cache hit");
        assert!(sent[1].contains("To: reader@example.org") && sent[1].contains(&format!("{key}.docx")), "{}", sent[1]);
    }
    // another address on a cached document: that address gets it; a cached request with no address sends nothing
    h.make(noop, &with_address(&payload("en", "es-419"), "other@example.org"), &RunInfo::once("task-c")).await.unwrap();
    assert!(got.lock().unwrap()[2].contains("To: other@example.org"));
    h.make(noop, &payload("en", "es-419"), &RunInfo::once("task-d")).await.unwrap();
    assert_eq!(got.lock().unwrap().len(), 3, "no address, no email, cached or not");
    // the finding that said the email waits for the writer is gone for good
    let (_, findings) = read(dir.path(), &key);
    assert!(!findings.iter().any(|f| f["code"] == "email_waits_for_writer"));
}

#[tokio::test]
async fn one_job_sends_one_email_however_often_it_is_run_again_fresh_or_cached() {
    let dir = tempfile::tempdir().unwrap();
    let (port, got) = fake_smtp().await;
    let h = handler_with(dir.path(), Compat::parity(), FakeGit(Arc::new(AtomicUsize::new(0))), Some(email_cfg(port)));
    let body = with_address(&payload("en", "es-419"), "reader@example.org");
    let first = RunInfo::attempt("task-x", 1, 3);
    let key = h.make(noop, &body, &first).await.unwrap();
    for attempt in 2..=3 {
        let again = RunInfo::attempt("task-x", attempt, 3);
        assert_eq!(h.make(noop, &body, &again).await.unwrap(), key);
    }
    assert_eq!(got.lock().unwrap().len(), 1, "one job, one email");
    // a job whose document was already cached when it came: its first run sends, its retries do not
    let second = RunInfo::attempt("task-y", 1, 3);
    h.make(noop, &body, &second).await.unwrap();
    h.make(noop, &body, &RunInfo::attempt("task-y", 2, 3)).await.unwrap();
    assert_eq!(got.lock().unwrap().len(), 2, "task-y sent once, on its cache hit");
}

#[tokio::test]
async fn a_refused_send_is_a_retry_of_the_job_and_the_retry_sends_once_when_the_relay_is_back() {
    let dir = tempfile::tempdir().unwrap();
    let port = { tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port() };
    let h = handler_with(dir.path(), Compat::parity(), FakeGit(Arc::new(AtomicUsize::new(0))), Some(email_cfg(port)));
    let body = with_address(&payload("en", "es-419"), "reader@example.org");
    let run = |attempt| RunInfo::attempt("task-r", attempt, 3);
    let err = h.make(noop, &body, &run(1)).await.unwrap_err();
    assert!(format!("{err:?}").contains("email_retry"), "{err:?}");
    let (_, got) = fake_smtp_on(port).await;
    let key = h.make(noop, &body, &run(2)).await.unwrap();
    assert!(docx_path(&Dirs::new(dir.path().join("out")), &key).exists());
    assert_eq!(got.lock().unwrap().len(), 1, "the retry sent it");
    h.make(noop, &body, &run(3)).await.unwrap();
    assert_eq!(got.lock().unwrap().len(), 1, "and a further retry does not send it again");
}

#[tokio::test]
async fn a_failed_send_on_a_cache_hit_is_a_note_for_that_request_and_the_next_request_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let body = with_address(&payload("en", "es-419"), "reader@example.org");
    let (port, got) = fake_smtp().await;
    let dead = { tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port() };
    let git = FakeGit(Arc::new(AtomicUsize::new(0)));
    // the document is made with no email asked for
    let key = handler_with(dir.path(), Compat::parity(), git.clone(), Some(email_cfg(port))).make(noop, &payload("en", "es-419"), &RunInfo::once("t0")).await.unwrap();
    let findings_path = Dirs::new(dir.path().join("out")).findings_path(&key);
    let in_file = || -> Vec<String> { serde_json::from_slice::<Vec<Value>>(&std::fs::read(&findings_path).unwrap()).unwrap().iter().map(|f| f["code"].as_str().unwrap().to_string()).collect() };
    let before = in_file();
    assert!(!before.iter().any(|c| c.starts_with("email_")));
    // a request for the email, served from the cache, with a relay that is down: the document is delivered, and the request is told that the mail was not sent
    let down = handler_with(dir.path(), Compat::parity(), git.clone(), Some(email_cfg(dead)));
    let t1 = RunInfo::once("t1");
    assert_eq!(down.make(noop, &body, &t1).await.unwrap(), key);
    assert_eq!(request_codes(&t1), ["email_not_sent"]);
    assert_eq!(in_file(), before, "the findings file of the document is as it was");
    // and the next request, relay up: sent, and nothing to say
    let up = handler_with(dir.path(), Compat::parity(), git, Some(email_cfg(port)));
    let t2 = RunInfo::once("t2");
    up.make(noop, &body, &t2).await.unwrap();
    assert_eq!(got.lock().unwrap().len(), 1);
    assert!(request_codes(&t2).is_empty(), "{:?}", t2.request_findings.list());
    assert_eq!(in_file(), before);
}

/// The codes of what a run said about its own request.
fn request_codes(run: &RunInfo) -> Vec<String> {
    run.request_findings.list().iter().filter_map(|f| f["code"].as_str().map(str::to_string)).collect()
}

/// A findings file written before the notes about an email moved to the task status can hold one, with the mail server's answer as it was. The next request for the
/// document takes it out, whether it asks for an email or not.
#[tokio::test]
async fn an_email_note_left_in_a_findings_file_by_an_earlier_version_is_taken_out_at_the_next_request() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler_with(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))), None);
    let key = h.make(noop, &payload("en", "es-419"), &RunInfo::once("t0")).await.unwrap();
    let path = Dirs::new(dir.path().join("out")).findings_path(&key);
    let mut list: Vec<Value> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let before = list.clone();
    list.push(json!({"code": "email_not_sent", "severity": "warning", "message": "RCPT TO answered 550 <who@example.org> no such user"}));
    std::fs::write(&path, serde_json::to_vec_pretty(&list).unwrap()).unwrap();
    assert_eq!(h.make(noop, &payload("en", "es-419"), &RunInfo::once("t1")).await.unwrap(), key, "a cache hit");
    let after: Vec<Value> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(after, before, "the note and the address in it are gone; every other finding stays");
}

#[tokio::test]
async fn no_address_no_email() {
    let dir = tempfile::tempdir().unwrap();
    let (port, got) = fake_smtp().await;
    let h = handler_with(dir.path(), Compat::parity(), FakeGit(Arc::new(AtomicUsize::new(0))), Some(email_cfg(port)));
    h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert!(got.lock().unwrap().is_empty(), "a request with no address sends nothing");
}

// The notice for a language with no verse text (the product owner's request after the gu/en document: the empty column said nothing).

/// Like [`FakeGit`], but the books of the listed languages (by the start of the repository's name) have every verse empty: the resource and its books are there, the
/// verse text is not (the shape of a language whose published text has no usable verses). A language with no USFM at all fails the document (DOC's `KeyError`), so the
/// notice is for this case and for a book that cannot be read.
struct GitWithEmptyVerses(&'static [&'static str]);

fn usfm_without_text(code: &str, name: &str, chapter: u32, verses: u32) -> String {
    let mut s = format!("\\id {code}\n\\h {name}\n\\c {chapter}\n\\p\n");
    for v in 1..=verses {
        s.push_str(&format!("\\v {v}\n"));
    }
    s
}

impl Acquirer for GitWithEmptyVerses {
    fn acquire(&self, repos: &[RepoRequest], _deadline: Deadline) -> impl Future<Output = Acquisition> + Send {
        let acquired = repos
            .iter()
            .map(|r| {
                let empty = self.0.iter().any(|l| r.segment.starts_with(l));
                let tag = if r.segment.starts_with("es-419") { "es" } else { "en" };
                let mut repo = MemRepo::new();
                for (file, code, name, chapter, verses) in BOOKS {
                    let text = if empty { usfm_without_text(code, name, *chapter, *verses) } else { usfm(tag, code, name, *chapter, *verses) };
                    repo = repo.with(&format!("{file}.usfm"), &text);
                }
                Acquired { url: r.url.clone(), segment: r.segment.clone(), reader: Arc::new(repo), freshness: Freshness::Fetched, age_secs: 0, refresh_error: None, root: None }
            })
            .collect();
        std::future::ready(Acquisition { acquired, failed: Vec::new() })
    }
}

const NOTICE_ES: &str = "No Bible text is available for Spanish (es-419) in the source catalog, so its verse cells are empty.";

#[tokio::test]
async fn a_language_whose_verses_are_all_empty_gets_a_notice_under_the_header_and_its_cells_stay_empty() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler(dir.path(), Compat::as_built(), GitWithEmptyVerses(&["es-419"]));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    assert_eq!(key, "en-es-419_stet_b2e30a4169c2", "the notice is not in the key: an English-labelled document keeps DOC's key");
    let (job, findings) = read(dir.path(), &key);
    assert_eq!(job["empty_verse_languages"], json!(["es-419"]));
    assert_eq!(job["verse_notices"], json!([NOTICE_ES]));
    let entries = job["entries"].as_array().unwrap();
    let cells: usize = entries.iter().map(|e| e["passage_entries"].as_array().unwrap().len()).sum();
    assert!(entries.iter().all(|e| e["passage_entries"].as_array().unwrap().iter().all(|p| p["target_text"] == "" && p["target_paragraphs"].as_array().unwrap().is_empty())), "the cells stay empty");
    assert!(entries.iter().any(|e| e["passage_entries"].as_array().unwrap().iter().any(|p| p["source_text"].as_str().unwrap_or("").contains("en JHN 3:16"))), "the source column is filled");
    // the findings file records that the notice was shown, once, with the number of cells it stands for, next to the findings that say why the cells are empty
    let shown: Vec<&Value> = findings.iter().filter(|f| f["code"] == "no_verse_text_notice").collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0]["lang"] == "es-419" && shown[0]["severity"] == "info" && shown[0]["cells"] == json!(cells), "{}", shown[0]);
    assert!(findings.iter().any(|f| (f["code"] == "verse_text_empty" || f["code"] == "verse_missing") && f["lang"] == "es-419"), "the reason is still a finding");
    // the document: the notice is the first paragraph of the body, before the first word, in a quiet italic; the target cells hold no text
    let dirs = Dirs::new(dir.path().join("out"));
    let docx = std::fs::read(docx_path(&dirs, &key)).unwrap();
    let body = xml(&docx, "word/document.xml");
    let at = body.find(NOTICE_ES).expect("the notice is in the document");
    assert!(at < body.find(r#"<w:pStyle w:val="Heading2"/>"#).unwrap(), "above the first word");
    assert_eq!(body.matches(NOTICE_ES).count(), 1);
    let para_start = body[..at].rfind("<w:p>").unwrap();
    assert!(body[..para_start].ends_with("<w:body>"), "the first paragraph of the body: {}", &body[para_start.saturating_sub(40)..at]);
    let run_props = &body[para_start..at];
    assert!(run_props.contains("<w:i/>") && run_props.contains(r#"<w:color w:val="767676"/>"#) && run_props.contains(r#"<w:sz w:val="18"/>"#), "{run_props}");
    assert!(!body.contains("es JHN 3:16"), "no Spanish verse text");
    // the header, the footer and every table are what the same job writes without the notice: it is the one paragraph that differs
    let mut bare: doc_stet::StetDocJob = serde_json::from_value(job).unwrap();
    bare.verse_notices.clear();
    bare.empty_verse_languages.clear();
    let without = doc_stet_handler::docx::stet_docx(&bare).unwrap();
    assert_ne!(without, docx);
    assert_eq!(xml(&without, "word/header1.xml"), xml(&docx, "word/header1.xml"));
    assert_eq!(xml(&without, "word/footer1.xml"), xml(&docx, "word/footer1.xml"));
    let body_without = xml(&without, "word/document.xml");
    assert_eq!(body.replacen(&body[para_start..body[at..].find("</w:p>").map(|e| at + e + "</w:p>".len()).unwrap()], "", 1), body_without, "the notice paragraph is the only difference");
}

#[tokio::test]
async fn a_marked_up_source_reference_is_text_so_an_empty_source_is_not_named_while_the_target_is() {
    let dir = tempfile::tempdir().unwrap();
    // every verse of both languages is empty: the source column keeps the one marked-up reference's text, the target has nothing
    let h = handler(dir.path(), Compat::as_built(), GitWithEmptyVerses(&["en", "es-419"]));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let (job, findings) = read(dir.path(), &key);
    // the crafted source has a marked-up reference (its text comes from the Word file), so the source column has text and only the target is named
    assert_eq!(job["empty_verse_languages"], json!(["es-419"]), "a marked-up source reference is text");
    assert_eq!(findings.iter().filter(|f| f["code"] == "no_verse_text_notice").count(), 1);
}

#[tokio::test]
async fn a_document_with_verse_text_in_both_columns_has_no_notice_and_the_bytes_of_the_writer_alone() {
    let dir = tempfile::tempdir().unwrap();
    let h = handler(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))));
    let key = h.make(noop, &payload("en", "es-419"), &run()).await.unwrap();
    let (job, findings) = read(dir.path(), &key);
    assert!(job.get("verse_notices").is_none() && job.get("empty_verse_languages").is_none(), "the job JSON is the one it always was");
    assert!(!findings.iter().any(|f| f["code"] == "no_verse_text_notice"));
    let dirs = Dirs::new(dir.path().join("out"));
    let docx = std::fs::read(docx_path(&dirs, &key)).unwrap();
    assert!(!xml(&docx, "word/document.xml").contains("No verse text was found"));
    // an old job file (without the new fields) reads, and writes the same bytes
    let again = doc_stet_handler::docx::stet_docx(&serde_json::from_value(job).unwrap()).unwrap();
    assert_eq!(again, docx, "the document is a function of the job alone, and the job has no notice");
}

/// gu offers a ULB with no verse text and a Regular resource with text; hi offers both with text. DOC's own choice is the ULB for both.
#[tokio::test]
async fn a_ulb_with_no_verse_text_gives_way_to_the_regular_resource_and_a_ulb_with_text_is_kept() {
    for (lang, want, tag, how) in [("gu", "gu-reg", "reg", "has none"), ("hi", "hi-ulb", "ulb", "DOC's choice")] {
        let dir = tempfile::tempdir().unwrap();
        let h = handler(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))));
        let key = h.make(noop, &payload("en", lang), &run()).await.unwrap();
        let (job, findings) = read(dir.path(), &key);
        let entries = job["entries"].as_array().unwrap();
        assert!(entries.iter().any(|e| e["passage_entries"].as_array().unwrap().iter().any(|p| p["target_text"].as_str().unwrap_or("").contains(&format!("{want} JHN 3:16")))), "{lang}: the target is read from {want}");
        assert!(job.get("empty_verse_languages").is_none() && !findings.iter().any(|f| f["code"] == "no_verse_text_notice"), "{lang}: no notice, the column has text");
        let chosen = findings.iter().find(|f| f["code"] == "resource_type_chosen" && f["lang"] == lang).unwrap_or_else(|| panic!("{findings:?}"));
        let message = chosen["message"].as_str().unwrap();
        assert!(message.contains(&format!("{tag} resource")) && message.contains(how), "{lang}: {message}");
        assert!(!findings.iter().any(|f| f["code"] == "usfm_not_found" && f["lang"] == lang), "{lang}: {findings:?}");
        // the person is told when the type changed (gu: the ULB was asked for, the Regular was read) and not otherwise (hi)
        let fell: Vec<&serde_json::Value> = findings.iter().filter(|f| f["code"] == "resource_fell_back").collect();
        if tag == "reg" {
            assert_eq!(fell.len(), 1, "{lang}: {findings:?}");
            assert_eq!((fell[0]["lang"].as_str(), fell[0]["severity"].as_str(), fell[0]["asked"].as_str(), fell[0]["used"].as_str()), (Some(lang), Some("info"), Some("ulb"), Some("reg")), "{lang}: {}", fell[0]);
            assert!(fell[0].get("origin").is_none(), "{lang}: a plain finding");
            let m = fell[0]["message"].as_str().unwrap();
            assert!(m.contains("Unlocked Literal Bible") && m.contains("Regular") && m.contains("John"), "{lang}: {m}");
        } else {
            assert!(fell.is_empty(), "{lang}: nothing fell back: {findings:?}");
        }
    }
}

/// With the offer list as the platform has it (a USFM type whose files have no verse text is not offered), gu's target column is read from the Regular resource, DOC's choice over
/// that offer, with no notice; hi keeps its ULB.
#[tokio::test]
async fn an_empty_ulb_is_not_offered_so_the_regular_resource_is_the_choice_from_the_start() {
    for (lang, want, tag) in [("gu", "gu-reg", "reg"), ("hi", "hi-ulb", "ulb")] {
        let dir = tempfile::tempdir().unwrap();
        let h = handler_offering(dir.path(), Compat::as_built(), FakeGit(Arc::new(AtomicUsize::new(0))), None, true);
        let key = h.make(noop, &payload("en", lang), &run()).await.unwrap();
        let (job, findings) = read(dir.path(), &key);
        let entries = job["entries"].as_array().unwrap();
        assert!(entries.iter().any(|e| e["passage_entries"].as_array().unwrap().iter().any(|p| p["target_text"].as_str().unwrap_or("").contains(&format!("{want} JHN 3:16")))), "{lang}: the target is read from {want}");
        assert!(job.get("empty_verse_languages").is_none() && !findings.iter().any(|f| f["code"] == "no_verse_text_notice"), "{lang}: no notice");
        let chosen = findings.iter().find(|f| f["code"] == "resource_type_chosen" && f["lang"] == lang).unwrap_or_else(|| panic!("{findings:?}"));
        let message = chosen["message"].as_str().unwrap();
        assert!(message.contains(&format!("{tag} resource")) && message.contains("DOC's choice"), "{lang}: {message}");
        assert!(!findings.iter().any(|f| f["code"] == "resource_fell_back"), "{lang}: nothing was passed over: {findings:?}");
    }
}
