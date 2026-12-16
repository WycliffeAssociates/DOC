#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The P7 suite: the shell runs no Python. The docx is made in-process by the Rust writer; the PDF by the engine command (Prince, or the `weasyprint`
//! command as the fallback), here fake engines. Real Redis or Valkey (DOC_SERVER_BIN), real `doc-jobd` processes; git, the catalog and SMTP are fakes.

mod support;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use support::*;

struct Rig {
    dir: TempDir,
    redis: Redis,
    catalog: Catalog,
    git: FakeGit,
    c: reqwest::Client,
}

impl Rig {
    async fn new(tag: &str) -> Rig {
        let dir = TempDir::new(tag);
        let redis = Redis::start(&dir.path().join("redis"), true).await;
        let catalog = Catalog::start(vec![english_catalog()]).await;
        let git = FakeGit::install(dir.path());
        Rig { dir, redis, catalog, git, c: reqwest::Client::new() }
    }
    fn setup(&self) -> Setup {
        setup(self.dir.path(), &self.redis, &self.catalog, &self.git)
    }
    async fn daemon(&self, name: &str, extra: &[(&str, &str)]) -> Daemon {
        Daemon::spawn(&self.setup(), name, extra).await
    }
    async fn submit(&self, d: &Daemon, route: &str, body: &Value) -> String {
        let r = self.c.post(format!("{}/{route}", d.base())).json(body).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        r.json::<Value>().await.unwrap()["task_id"].as_str().unwrap().to_string()
    }
    async fn done(&self, d: &Daemon, id: &str) -> Value {
        let (seen, last) = watch(&self.c, &d.base(), id, Duration::from_secs(120)).await;
        assert_eq!(last["state"], "SUCCESS", "states {seen:?}; log:\n{}", tail_log(&d.log_text()));
        last
    }
    fn out(&self) -> PathBuf {
        self.setup().output
    }
}

fn tail_log(s: &str) -> String {
    let l: Vec<&str> = s.lines().collect();
    l[l.len().saturating_sub(30)..].join("\n")
}

// =============================================================================================== PDF, engine commands (no Python of ours)

/// A fake engine command: a shell script that keeps a copy of its input (the first argument that is not an option and names an existing file: both engines are given options first, WeasyPrint `--allowed-protocols data`) beside it and writes a minimal PDF to its last argument.
fn fake_engine(dir: &Path, name: &str, fail: bool) -> PathBuf {
    let p = dir.join(name);
    let body = if fail {
        format!("#!/bin/sh\nin=\nfor a; do case \"$a\" in -*) ;; *) [ -n \"$in\" ] || [ ! -f \"$a\" ] || in=\"$a\" ;; esac; done\ncp \"$in\" '{}'\necho '{name}: error: injected failure' >&2\nexit 1\n", dir.join(format!("{name}-input.html")).display())
    } else {
        format!(
            "#!/bin/sh\nin=\nfor a; do case \"$a\" in -*) ;; *) [ -n \"$in\" ] || [ ! -f \"$a\" ] || in=\"$a\" ;; esac; done\ncp \"$in\" '{}'\nfor a; do out=\"$a\"; done\n{{ printf '%%PDF-1.4\\n'; head -c 2000 /dev/zero | tr '\\0' 'x'; printf '\\n%%%%EOF\\n'; echo '{name}'; }} > \"$out\"\n",
            dir.join(format!("{name}-input.html")).display()
        )
    };
    std::fs::write(&p, body).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

async fn findings_of(rig: &Rig, key: &str) -> Value {
    serde_json::from_slice(&std::fs::read(rig.out().join(format!("{key}.findings.json"))).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn pdf_direct_path_writes_the_docx_look_html_and_runs_prince_itself() {
    let rig = Rig::new("pdf-direct").await;
    let bin = rig.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (prince, weasy) = (fake_engine(&bin, "prince", false), fake_engine(&bin, "weasyprint", false));
    // the engine commands are the only thing the worker runs for the PDF
    let d = rig.daemon("d", &[("DOC_PDF_ENGINE", "auto"), ("DOC_PRINCE_BIN", prince.to_str().unwrap()), ("DOC_WEASYPRINT_BIN", weasy.to_str().unwrap()), ("DOC_JOBD_FIXED_CLOCK_UNIX", "1938038400")]).await;
    let body = jude_request(json!({"generate_pdf": true, "generate_docx": false, "use_prince": true}));
    let id = rig.submit(&d, "documents", &body).await;
    let last = rig.done(&d, &id).await;
    let key = last["result"].as_str().unwrap().to_string();
    let pdf = std::fs::read(rig.out().join(format!("{key}.pdf"))).unwrap();
    assert!(pdf.starts_with(b"%PDF-") && pdf.ends_with(b"prince\n"), "Prince made the PDF");
    // the PDF's footer carries the "Generated on" line of the clock (2031-06-01 00:00:00 UTC), in the box at the right edge, 8 pt (the product's size, `DOC_GENERATED_LINE_SMALL`; the boxes are 2.2 in), and the page number is 10 pt; the front pages have no line (the docx's first section)
    let html_for_line = std::fs::read_to_string(bin.join("prince-input.html")).unwrap();
    assert!(html_for_line.contains(r#"@bottom-right { content: "Generated on 2031-06-01 00:00:00"; width: 2.2in; text-align: right;"#), "the PDF look has the line: {}", html_for_line.lines().filter(|l| l.contains("@bottom")).collect::<Vec<_>>().join("\n"));
    assert!(html_for_line.contains(r#"@bottom-center { content: "Page " counter(page) " of " counter(pages);"#), "and the page number");
    assert!(html_for_line.lines().any(|l| l.contains("@bottom-right") && l.contains("font-size: 8pt")) && html_for_line.lines().any(|l| l.contains("@bottom-center { content: \"Page \"") && l.contains("font-size: 10pt")), "the line is 8 pt, the page phrase 10 pt");
    assert!(html_for_line.contains(r#"@page front { @top-left { content: none; } @top-center { content: none; } @top-right { content: none; }  @bottom-center { content: none; } @bottom-right { content: ""; } }"#), "the front pages clear the line's box, not the logo's");
    assert!(!bin.join("weasyprint-input.html").exists(), "WeasyPrint was not asked");
    let html = std::fs::read_to_string(bin.join("prince-input.html")).unwrap();
    assert!(html.contains("<div class=\"front\">") && html.contains("@page front") && html.contains("string-set: resource content()"), "the docx's look: {}", &html[..html.len().min(300)]);
    assert!(html.contains("class=\"ulb-text\"") || html.contains("class=\"resource-title\""), "the core's parts are the body");
    assert!(rig.out().join(format!("{key}.html")).is_file(), "DOC's own HTML is placed too");
    assert!(!findings_of(&rig, &key).await.to_string().contains("pdf_engine_fallback"));
}

/// The PDF cache: a PDF that is on disk and young is served again; the engine does not run, and the hit is counted. (The check used to stat the `.docx` path for a
/// PDF and so could not succeed: every PDF request ran the engine again.)
#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_pdf_is_served_again_and_the_engine_does_not_run() {
    let rig = Rig::new("pdf-cache-hit").await;
    let bin = rig.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (prince, weasy) = (fake_engine(&bin, "prince", false), fake_engine(&bin, "weasyprint", false));
    let d = rig.daemon("d", &[("DOC_PDF_ENGINE", "auto"), ("DOC_PRINCE_BIN", prince.to_str().unwrap()), ("DOC_WEASYPRINT_BIN", weasy.to_str().unwrap())]).await;
    let body = jude_request(json!({"generate_pdf": true, "generate_docx": false, "use_prince": true}));
    let id1 = rig.submit(&d, "documents", &body).await;
    let key = rig.done(&d, &id1).await["result"].as_str().unwrap().to_string();
    let modified = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap();
    let (pdf, engine_input) = (rig.out().join(format!("{key}.pdf")), bin.join("prince-input.html"));
    let (pdf_at, input_at) = (modified(&pdf), modified(&engine_input));
    let metrics = |text: &str| text.lines().find(|l| l.starts_with("doc_cache_hits_total{kind=\"document\"}")).and_then(|l| l.rsplit(' ').next()).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0);
    let hits_before = metrics(&rig.c.get(format!("{}/metrics", d.base())).send().await.unwrap().text().await.unwrap());
    tokio::time::sleep(Duration::from_millis(100)).await;

    let id2 = rig.submit(&d, "documents", &body).await;
    assert_ne!(id1, id2);
    assert_eq!(rig.done(&d, &id2).await["result"].as_str(), Some(key.as_str()), "the same document");
    assert_eq!(modified(&pdf), pdf_at, "the PDF on disk was served again, not made again");
    assert_eq!(modified(&engine_input), input_at, "the engine was not run");
    let hits_after = metrics(&rig.c.get(format!("{}/metrics", d.base())).send().await.unwrap().text().await.unwrap());
    assert_eq!(hits_after, hits_before + 1.0, "the cache hit is counted");
}

#[tokio::test(flavor = "multi_thread")]
async fn pdf_direct_path_falls_back_to_weasyprint_and_records_a_finding() {
    let rig = Rig::new("pdf-direct-fallback").await;
    let bin = rig.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (prince, weasy) = (fake_engine(&bin, "prince", true), fake_engine(&bin, "weasyprint", false));
    let d = rig.daemon("d", &[("DOC_PDF_ENGINE", "auto"), ("DOC_PRINCE_BIN", prince.to_str().unwrap()), ("DOC_WEASYPRINT_BIN", weasy.to_str().unwrap())]).await;
    let body = jude_request(json!({"generate_pdf": true, "generate_docx": false, "use_prince": true}));
    let id = rig.submit(&d, "documents", &body).await;
    let last = rig.done(&d, &id).await;
    let key = last["result"].as_str().unwrap().to_string();
    let pdf = std::fs::read(rig.out().join(format!("{key}.pdf"))).unwrap();
    assert!(pdf.starts_with(b"%PDF-") && pdf.ends_with(b"weasyprint\n"), "WeasyPrint made the PDF");
    let findings = findings_of(&rig, &key).await.to_string();
    assert!(findings.contains("pdf_engine_fallback") && findings.contains("injected failure"), "typed finding with the reason: {findings}");
    // a request that does not ask for Prince goes straight to WeasyPrint, with no finding of its own
    let body2 = jude_request(json!({"generate_pdf": true, "generate_docx": false, "use_prince": false, "email_address": null, "show_tn_chapter_intro": false}));
    let id2 = rig.submit(&d, "documents", &body2).await;
    let key2 = rig.done(&d, &id2).await["result"].as_str().unwrap().to_string();
    assert!(std::fs::read(rig.out().join(format!("{key2}.pdf"))).unwrap().ends_with(b"weasyprint\n"));
}

// =============================================================================================== docx: the in-process writer

fn parts_of(path: &Path) -> Vec<(String, Vec<u8>)> {
    doc_docx::package::read_parts(&std::fs::read(path).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_docx_is_made_in_process_with_no_python_at_all() {
    let rig = Rig::new("no-python").await;
    // the daemon's environment holds nothing but PATH made of the fake git's directory and the system's; every Python setting an old deployment had
    // points nowhere, and the job must not care
    let d = rig.daemon("d", &[("DOC_JOBD_PYTHON", "/nonexistent/python3"), ("DOC_JOBD_DOCX_WORKER", "/nonexistent/docx_worker.py"), ("DOC_DOCX_ENGINE", "python"), ("DOC_DOCX_MODE", "persistent"),
        // an environment file of DOC's old Python product: the same one warning names these too
        ("CELERY_RESULT_BACKEND", "redis://redis:6379/0"), ("PORT", "5005"), ("USE_GIT_CLI", "true"), ("CHECK_USFM", "true")]).await;
    let id = rig.submit(&d, "documents_docx", &jude_request(json!({}))).await;
    let last = rig.done(&d, &id).await;
    let path = rig.out().join(format!("{}.docx", last["result"].as_str().unwrap()));
    assert_eq!(check_docx(&path)["ok"], true, "{}", check_docx(&path));
    assert!(d.log_text().contains("docx written by the core"), "{}", tail_log(&d.log_text()));
    assert!(!d.log_text().contains("persistent docx worker started"), "no Python process was started");
    let log = d.log_text();
    assert!(log.contains("no longer does anything"), "the old settings are named in the log as ignored");
    assert_eq!(log.matches("no longer does anything").count(), 1, "one warning for all of them, not one line each:\n{}", tail_log(&log));
    for name in ["DOC_DOCX_ENGINE", "CELERY_RESULT_BACKEND", "PORT", "USE_GIT_CLI", "CHECK_USFM"] {
        assert!(log.contains(name), "{name} is named in the warning");
    }
}

/// The copyright year of the title page is the year of the generation date, read from the daemon's clock: a daemon whose clock says 2031 writes
/// 2031, one whose clock says 2040 writes 2040 (nothing in the writer or a template fixes it).
#[tokio::test(flavor = "multi_thread")]
async fn a_generated_docx_carries_the_year_of_the_clock() {
    for (secs, year) in [("1938038400", 2031), ("2222121600", 2040)] {
        let rig = Rig::new(&format!("year-{year}")).await;
        let d = rig.daemon("d", &[("DOC_JOBD_FIXED_CLOCK_UNIX", secs)]).await;
        let id = rig.submit(&d, "documents_docx", &jude_request(json!({}))).await;
        let last = rig.done(&d, &id).await;
        let parts = parts_of(&rig.out().join(format!("{}.docx", last["result"].as_str().unwrap())));
        let document = String::from_utf8(parts.iter().find(|p| p.0 == "word/document.xml").unwrap().1.clone()).unwrap();
        assert!(document.contains(&format!("©{year} Wycliffe Associates")), "the title page names {year}");
        // the footer of the pages: a tab, "Page n of N", a tab, "Generated on <the clock's time>" (ISO, 24 hour, UTC)
        let footer = String::from_utf8(parts.iter().find(|p| p.0 == "word/footer2.xml").unwrap().1.clone()).unwrap();
        assert!(footer.contains(&format!("Generated on {year}-06-01 00:00:00</w:t>")) && footer.matches("<w:tab/>").count() == 2 && footer.contains("PAGE") && footer.contains("NUMPAGES"), "{footer}");
        assert!(!footer.contains(r#"w:val="24""#) && footer.contains(r#"<w:sz w:val="16"/>"#) && footer.contains(r#"<w:b/><w:bCs/><w:sz w:val="20"/>"#), "the line is 8 pt and the page text 10 pt in the Word file: {footer}");
        let cover = String::from_utf8(parts.iter().find(|p| p.0 == "word/footer1.xml").unwrap().1.clone()).unwrap();
        assert!(!cover.contains("Generated on"), "the title page has the logo only");
        let core = String::from_utf8(parts.iter().find(|p| p.0 == "docProps/core.xml").unwrap().1.clone()).unwrap();
        assert!(core.contains("<dc:creator>DOC</dc:creator>") && core.contains("<cp:lastModifiedBy>DOC</cp:lastModifiedBy>"), "{core}");
    }
}

/// CI keeps each docx job's exact inputs (`<key>.docx-job.json`) so the Python reference generator can be run on them and compared part by part.
#[tokio::test(flavor = "multi_thread")]
async fn dump_parts_keeps_the_writers_inputs_beside_the_docx() {
    let rig = Rig::new("dump-docx-job").await;
    let d = rig.daemon("d", &[("DOC_JOBD_DUMP_PARTS", "1"), ("DOC_JOBD_FIXED_CLOCK_UNIX", "1938038400")]).await;
    let id = rig.submit(&d, "documents_docx", &jude_request(json!({}))).await;
    let key = rig.done(&d, &id).await["result"].as_str().unwrap().to_string();
    let job: Value = serde_json::from_slice(&std::fs::read(rig.out().join(format!("{key}.docx-job.json"))).unwrap()).unwrap();
    let mut names: Vec<&str> = job.as_object().unwrap().keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["book_name", "generated_on", "generated_pt", "parts", "title1", "title2", "year"]);
    assert_eq!(job["generated_pt"], 8, "the size of the line and the page text, for the Python twin");
    assert_eq!(job["year"], 2031);
    assert_eq!(job["generated_on"], "Generated on 2031-06-01 00:00:00", "the footer's line as printed, for the Python twin");
    assert_eq!(job["parts"], serde_json::from_slice::<Value>(&std::fs::read(rig.out().join(format!("{key}.parts.json"))).unwrap()).unwrap(), "the same parts the other dump holds");
    assert!(job["parts"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(job["book_name"].as_str().is_some_and(|b| !b.is_empty()));
    // without the switch nothing is written
    let rig2 = Rig::new("no-dump").await;
    let d2 = rig2.daemon("d", &[]).await;
    let id2 = rig2.submit(&d2, "documents_docx", &jude_request(json!({}))).await;
    let key2 = rig2.done(&d2, &id2).await["result"].as_str().unwrap().to_string();
    assert!(!rig2.out().join(format!("{key2}.docx-job.json")).exists());
}

/// A document served from the cache keeps the time it was made at: the line is written when the document is, the cache returns the file as it is. A second daemon whose clock
/// is a month later gets the first one's document (the same key, still fresh) and so the first one's time.
#[tokio::test(flavor = "multi_thread")]
async fn a_cached_docx_keeps_the_time_it_was_generated_at() {
    let rig = Rig::new("generated-on-cache").await;
    let first = rig.daemon("first", &[("DOC_JOBD_FIXED_CLOCK_UNIX", "1938038400")]).await;
    let id = rig.submit(&first, "documents_docx", &jude_request(json!({}))).await;
    let key = rig.done(&first, &id).await["result"].as_str().unwrap().to_string();
    let footer_of = |key: &str| {
        let parts = parts_of(&rig.out().join(format!("{key}.docx")));
        String::from_utf8(parts.iter().find(|p| p.0 == "word/footer2.xml").unwrap().1.clone()).unwrap()
    };
    assert!(footer_of(&key).contains("Generated on 2031-06-01 00:00:00"));
    let later = rig.daemon("later", &[("DOC_JOBD_FIXED_CLOCK_UNIX", "1940630400")]).await; // 2031-07-01
    let id2 = rig.submit(&later, "documents_docx", &jude_request(json!({}))).await;
    let key2 = rig.done(&later, &id2).await["result"].as_str().unwrap().to_string();
    assert_eq!(key, key2, "the same request has the same key: the line is not part of it");
    assert!(footer_of(&key2).contains("Generated on 2031-06-01 00:00:00") && !footer_of(&key2).contains("2031-07-01"), "the cached file is served as it was made");
}

// =============================================================================================== a picture in a note: one quiet finding

/// Copies `fixtures/content/<name>` to `to`.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_tree(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// The rig's fake `git` copies the notes (and the Bible) from a copy of the fixtures in which the Jude verse-3 note ends with two markdown pictures (an https one, which the notes' link pass reduces to the text `![a concept]`, and a relative one, which is an `<img>`).
const PICTURE: &str = "![a concept](https://pictures.example.org/concept.png)\n\n![local](pictures/local.png)";
fn with_note_picture(rig: &Rig) {
    let content = rig.dir.path().join("content-with-picture");
    for name in ["en_ulb", "en_tn"] {
        copy_tree(&support::p5_root().join("fixtures/content").join(name), &content.join(name));
    }
    let note = content.join("en_tn/jud/01/03.md");
    let mut text = std::fs::read_to_string(&note).unwrap();
    text.push_str(&format!("\n\n{PICTURE}\n"));
    std::fs::write(&note, text).unwrap();
    let script = std::fs::read_to_string(&rig.git.bin).unwrap();
    let was = support::p5_root().join("fixtures/content").display().to_string();
    assert!(script.contains(&was));
    std::fs::write(&rig.git.bin, script.replace(&was, &content.display().to_string())).unwrap();
}

fn picture_findings(findings: &Value) -> Vec<&Value> {
    findings.as_array().unwrap().iter().filter(|f| f["code"] == "note_image_left_out").collect()
}

/// A note whose markdown names a picture: the Word file does not carry it and the PDF engines do not load it, and each document says so once (info, a count, an example with the
/// address as written); the document is otherwise as it was (the engine is still given the `<img>`, the words are there); a note with no picture says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_in_a_note_is_one_quiet_finding_in_the_word_file_and_in_the_pdf_and_a_note_without_one_has_none() {
    // the control: the notes as they are
    let plain = Rig::new("note-picture-none").await;
    let d0 = plain.daemon("d", &[]).await;
    let id0 = plain.submit(&d0, "documents_docx", &jude_request(json!({}))).await;
    let key0 = plain.done(&d0, &id0).await["result"].as_str().unwrap().to_string();
    assert!(picture_findings(&findings_of(&plain, &key0).await).is_empty(), "a note with no picture says nothing");

    let rig = Rig::new("note-picture").await;
    with_note_picture(&rig);
    let bin = rig.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (prince, weasy) = (fake_engine(&bin, "prince", false), fake_engine(&bin, "weasyprint", false));
    let d = rig.daemon("d", &[("DOC_PDF_ENGINE", "auto"), ("DOC_PRINCE_BIN", prince.to_str().unwrap()), ("DOC_WEASYPRINT_BIN", weasy.to_str().unwrap())]).await;
    // Word
    let id = rig.submit(&d, "documents_docx", &jude_request(json!({}))).await;
    let key = rig.done(&d, &id).await["result"].as_str().unwrap().to_string();
    let findings = findings_of(&rig, &key).await;
    let f = picture_findings(&findings);
    assert_eq!(f.len(), 1, "{findings}");
    assert_eq!((f[0]["severity"].as_str(), f[0]["count"].as_u64()), (Some("info"), Some(2)));
    let m = f[0]["message"].as_str().unwrap();
    assert!(m.contains("Word file") && m.contains("pictures/local.png") && m.contains("![a concept]"), "{m}");
    assert!(f[0].get("origin").is_none(), "a plain finding");
    let docx = parts_of(&rig.out().join(format!("{key}.docx")));
    let body = String::from_utf8(docx.iter().find(|p| p.0 == "word/document.xml").unwrap().1.clone()).unwrap();
    assert!(!body.contains("pictures/local.png") && !body.contains("pictures.example.org"), "the Word body carries neither the picture's address");
    // PDF
    let id = rig.submit(&d, "documents", &jude_request(json!({"generate_pdf": true, "generate_docx": false, "use_prince": true}))).await;
    let key = rig.done(&d, &id).await["result"].as_str().unwrap().to_string();
    let findings = findings_of(&rig, &key).await;
    let f = picture_findings(&findings);
    assert_eq!(f.len(), 1, "{findings}");
    assert!(f[0]["message"].as_str().unwrap().contains("PDF") && f[0]["message"].as_str().unwrap().contains("pictures/local.png"), "{}", f[0]);
    let html = std::fs::read_to_string(bin.join("prince-input.html")).unwrap();
    assert!(html.contains("src=\"pictures/local.png\""), "the engine is given the document as it was; it is the engine that does not load the address");
    assert!(!findings.to_string().contains("pdf_engine_fallback"));
}
