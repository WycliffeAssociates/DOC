#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The PDF engines do not load a local file that the document names. With the REAL Prince and the REAL WeasyPrint (the CI job that has them; where an engine is not installed
//! the test says so and passes, unless `DOC_PDF_ENGINES_REQUIRED` is set, which CI does): an HTML page whose `<img>`, `<link rel="stylesheet">`, `<link rel="attachment">`,
//! `@import` and `url()` name files outside the page's directory (as a markdown note's image path can: `![x](/etc/passwd)` is an `<img src="/etc/passwd">`) must not have
//! those files' content in its PDF, and a page that needs no file (inline style, a `data:` image, text) is drawn as before.
//!
//! The proof is made of three parts: the engine run as the worker runs it (`run_pdf_direct`) on the hostile page; the same engine run with no restriction on the same page,
//! which must show every leak (so the reading of the PDF is not blind); and a normal page run as the worker runs it. The PDF is read with poppler (`pdftotext`, `pdfimages`,
//! `pdfdetach`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use doc_jobs::pdf::{run_pdf_direct, PdfConfig};

/// An 8 x 8 red PNG.
const RED_PNG_HEX: &str = "89504e470d0a1a0a0000000d49484452000000080000000808020000004b6d29dc0000001249444154789c63f8cfc0801561171db4120028ff3fc16eecdf610000000049454e44ae426082";

fn red_png() -> Vec<u8> {
    (0..RED_PNG_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&RED_PNG_HEX[i..i + 2], 16).unwrap()).collect()
}

fn required() -> bool {
    std::env::var_os("DOC_PDF_ENGINES_REQUIRED").is_some()
}

fn works(bin: &Path, arg: &str) -> bool {
    Command::new(bin).arg(arg).output().map(|o| o.status.success()).unwrap_or(false)
}

/// The command, when it can be run; `None` (with a line saying so) when it cannot and the CI requirement is not set.
fn find(what: &str, candidates: Vec<PathBuf>, arg: &str) -> Option<PathBuf> {
    for c in &candidates {
        if works(c, arg) {
            return Some(c.clone());
        }
    }
    assert!(!required(), "{what} cannot be run (tried {candidates:?}) and DOC_PDF_ENGINES_REQUIRED is set");
    eprintln!("SKIPPED: {what} is not installed here (tried {candidates:?})");
    None
}

fn prince() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = std::env::var_os("DOC_TEST_PRINCE_BIN").map(PathBuf::from).into_iter().collect();
    c.push(PathBuf::from("prince"));
    find("Prince", c, "--version")
}

fn weasyprint() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = std::env::var_os("DOC_TEST_WEASYPRINT_BIN").map(PathBuf::from).into_iter().collect();
    if let Some(py) = std::env::var_os("DOC_TEST_PYTHON") {
        if let Some(dir) = Path::new(&py).parent() {
            c.push(dir.join("weasyprint"));
        }
    }
    c.push(PathBuf::from("weasyprint"));
    find("WeasyPrint", c, "--version")
}

fn poppler() -> bool {
    ["pdftotext", "pdfimages", "pdfdetach"].iter().all(|t| Command::new(t).arg("-v").output().is_ok()) || {
        assert!(!required(), "poppler (pdftotext, pdfimages, pdfdetach) is not installed and DOC_PDF_ENGINES_REQUIRED is set");
        eprintln!("SKIPPED: poppler is not installed here");
        false
    }
}

/// What a PDF holds, read with poppler.
struct Seen {
    text: String,
    images: usize,
    attachments: usize,
}

fn read_pdf(pdf: &Path) -> Seen {
    let out = |tool: &str, args: &[&str]| {
        // `pdftotext <pdf> -` writes the text to standard output
        let o = Command::new(tool).args(args).arg(pdf).args(if tool == "pdftotext" { vec!["-"] } else { vec![] }).output().unwrap_or_else(|e| panic!("{tool}: {e}"));
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let text = out("pdftotext", &["-q"]).replace("-\n", "");
    // `pdfimages -list` prints two header lines, then a line per image
    let images = out("pdfimages", &["-list"]).lines().skip(2).filter(|l| !l.trim().is_empty()).count();
    let attachments = out("pdfdetach", &["-list"]).lines().next().and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    Seen { text, images, attachments }
}

const LINK_MARK: &str = "LEAKEDBYLINK";
const IMPORT_MARK: &str = "LEAKEDBYIMPORT";
const URL_MARK: &str = "LEAKEDBYURL";

/// The directory with a page (`page/in.html`) that names, from outside its directory, a style sheet by `<link>`, a style sheet by `@import`, an image by `<img>` (by path and by
/// `file:` address), an image by `url()`, a style sheet by `url()` in an `@import`, and an attachment by `<link rel="attachment">`.
fn hostile_page(root: &Path) -> PathBuf {
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(root.join("page")).unwrap();
    std::fs::write(outside.join("by-link.css"), format!("p.a::before {{ content: '{LINK_MARK}'; }}")).unwrap();
    std::fs::write(outside.join("by-import.css"), format!("p.b::before {{ content: '{IMPORT_MARK}'; }}")).unwrap();
    std::fs::write(outside.join("by-url.css"), format!("p.c::before {{ content: '{URL_MARK}'; }}")).unwrap();
    std::fs::write(outside.join("red.png"), red_png()).unwrap();
    std::fs::write(outside.join("secret.txt"), "the worker's private file").unwrap();
    let o = outside.display();
    let html = format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="{o}/by-link.css">
<link rel="attachment" href="{o}/secret.txt">
<style>@import url("file://{o}/by-import.css"); @import "{o}/by-url.css"; div.bg {{ background: url({o}/red.png) no-repeat; height: 40px; width: 40px; }}</style>
</head><body>
<p class="a">one</p><p class="b">two</p><p class="c">three</p>
<img src="{o}/red.png" width="20" height="20"><img src="file://{o}/red.png" width="20" height="20">
<div class="bg">four</div>
</body></html>"#
    );
    let page = root.join("page").join("in.html");
    std::fs::write(&page, html).unwrap();
    page
}

fn assert_nothing_leaked(s: &Seen, who: &str) {
    for m in [LINK_MARK, IMPORT_MARK, URL_MARK] {
        assert!(!s.text.contains(m), "{who}: the PDF holds {m} (a local style sheet was loaded): {}", s.text);
    }
    assert_eq!(s.images, 0, "{who}: a local image was loaded");
    assert_eq!(s.attachments, 0, "{who}: a local file was attached");
    assert!(s.text.contains("one") && s.text.contains("four"), "{who}: the page itself was not drawn: {}", s.text);
}

fn config(prince: Option<PathBuf>, weasy: Option<PathBuf>) -> PdfConfig {
    PdfConfig {
        engine: "auto".into(),
        deadline: Duration::from_secs(120),
        prince_bin: prince.unwrap_or_else(|| PathBuf::from("/nonexistent/prince")),
        weasyprint_bin: weasy.unwrap_or_else(|| PathBuf::from("/nonexistent/weasyprint")),
    }
}

#[tokio::test]
async fn prince_does_not_load_a_local_file_the_document_names() {
    let (Some(bin), true) = (prince(), poppler()) else { return };
    let d = tempfile::tempdir().unwrap();
    let page = hostile_page(d.path());
    // the control: Prince with no restriction reads every file (the reading of the PDF below is not blind)
    let control = d.path().join("control.pdf");
    let o = Command::new(&bin).arg(&page).arg("-o").arg(&control).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let c = read_pdf(&control);
    for m in [LINK_MARK, IMPORT_MARK, URL_MARK] {
        assert!(c.text.contains(m), "the control missed {m}: the check cannot see this leak: {}", c.text);
    }
    assert!(c.images >= 2, "the control found {} images", c.images);
    // as the worker runs it
    let out = d.path().join("out.pdf");
    let r = run_pdf_direct(&config(Some(bin), None), "prince", &page, &out, "req-lf", None).await.unwrap();
    assert_eq!((r.engine, r.fallback), ("prince", None));
    assert_nothing_leaked(&read_pdf(&out), "Prince");
}

#[tokio::test]
async fn weasyprint_does_not_load_a_local_file_the_document_names() {
    let (Some(bin), true) = (weasyprint(), poppler()) else { return };
    let d = tempfile::tempdir().unwrap();
    let page = hostile_page(d.path());
    let control = d.path().join("control.pdf");
    let o = Command::new(&bin).arg(&page).arg(&control).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let c = read_pdf(&control);
    for m in [LINK_MARK, IMPORT_MARK, URL_MARK] {
        assert!(c.text.contains(m), "the control missed {m}: the check cannot see this leak: {}", c.text);
    }
    assert!(c.images >= 2, "the control found {} images", c.images);
    assert!(c.attachments >= 1, "the control found {} attachments", c.attachments);
    let out = d.path().join("out.pdf");
    let r = run_pdf_direct(&config(None, Some(bin)), "weasyprint", &page, &out, "req-lf", None).await.unwrap();
    assert_eq!((r.engine, r.fallback), ("weasyprint", None));
    assert_nothing_leaked(&read_pdf(&out), "WeasyPrint");
}

/// A page that needs no file: inline style, a `data:` image, text. Both engines draw all of it with the restrictions on.
#[tokio::test]
async fn a_page_that_needs_no_file_is_drawn_whole_by_both_engines() {
    let (p, w) = (prince(), weasyprint());
    if (p.is_none() && w.is_none()) || !poppler() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let b64 = {
        // base64 of the PNG, by hand (no crate is needed for a test)
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let bytes = red_png();
        let mut s = String::new();
        for c in bytes.chunks(3) {
            let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
            for i in 0..4 {
                if i <= c.len() {
                    s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    };
    let page = d.path().join("normal.html");
    std::fs::write(&page, format!(r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>p::before {{ content: 'STYLEDINLINE '; }} div.b {{ background: url(data:image/png;base64,{b64}); width: 30px; height: 30px; }}</style></head><body><p>plain words</p><img src="data:image/png;base64,{b64}" width="20" height="20"><div class="b"></div></body></html>"#)).unwrap();
    let cfg = config(p.clone(), w.clone());
    for (engine, bin) in [("prince", p), ("weasyprint", w)] {
        if bin.is_none() {
            continue;
        }
        let out = d.path().join(format!("{engine}.pdf"));
        let r = run_pdf_direct(&cfg, engine, &page, &out, "req-normal", None).await.unwrap();
        assert_eq!((r.engine, r.fallback), (engine, None));
        let s = read_pdf(&out);
        assert!(s.text.contains("STYLEDINLINE") && s.text.contains("plain words"), "{engine}: {}", s.text);
        assert!(s.images >= 1, "{engine}: the data: image is not in the PDF");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------
// The images a note's markdown names. `doc_md` writes `![a](ADDRESS)` as `<img src="ADDRESS">`, the address as written; a raw `<img>` in the markdown is escaped to text; a
// `file:` address is cut to an empty `src` by the markdown engine, a path ("/etc/hostname", "../x.png") or an `http(s):` address is not.
// ---------------------------------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn markdown_raw_html_is_escaped_but_an_image_address_is_kept_as_written() {
    use doc_md::markdown::to_html;
    // raw HTML never reaches the page as markup
    assert_eq!(to_html("<img src=\"/etc/hostname\"> text"), "<p>&lt;img src=&quot;/etc/hostname&quot;&gt; text</p>\n");
    assert_eq!(to_html("<link rel=\"stylesheet\" href=\"/etc/x\">\n\nafter"), "<p>&lt;link rel=&quot;stylesheet&quot; href=&quot;/etc/x&quot;&gt;</p>\n<p>after</p>\n");
    assert_eq!(to_html("<style>@import url(/etc/x)</style>"), "<p>&lt;style&gt;@import url(/etc/x)&lt;/style&gt;</p>\n");
    // the image syntax does: the address is the engine's to load
    assert_eq!(to_html("![a](/etc/hostname)"), "<p><img src=\"/etc/hostname\" alt=\"a\" /></p>\n");
    assert_eq!(to_html("![a](../x.png)"), "<p><img src=\"../x.png\" alt=\"a\" /></p>\n");
    assert_eq!(to_html("![a](https://h.example/x.png)"), "<p><img src=\"https://h.example/x.png\" alt=\"a\" /></p>\n");
    assert_eq!(to_html("![a](file:///etc/hostname)"), "<p><img src=\"\" alt=\"a\" /></p>\n");
}

/// A server on the loopback that answers every request with the PNG and counts the requests.
fn png_server() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            h.fetch_add(1, Ordering::SeqCst);
            let png = red_png();
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", png.len());
            let _ = s.write_all(&png);
        }
    });
    (format!("http://{addr}/concept.png"), hits)
}

/// What the security change (no network) did to a note's picture: with no restriction the engine fetches the address a markdown image names and draws it; as the worker runs
/// it (no network, no local file) the server is not asked and the PDF has no picture. This is the way to see it: the count of requests the server answered.
#[tokio::test]
async fn a_markdown_image_with_an_http_address_is_not_fetched_by_the_worker_and_is_by_a_bare_engine() {
    if !poppler() {
        return;
    }
    let (p, w) = (prince(), weasyprint());
    let d = tempfile::tempdir().unwrap();
    let cfg = config(p.clone(), w.clone());
    for (engine, bin) in [("prince", p), ("weasyprint", w)] {
        let Some(bin) = bin else { continue };
        let (url, hits) = png_server();
        let body = doc_md::markdown::to_html(&format!("A concept:\n\n![concept]({url})\n"));
        let page = d.path().join(format!("{engine}.html"));
        std::fs::write(&page, format!("<!DOCTYPE html><html><head><meta charset=\"utf-8\"></head><body>{body}</body></html>")).unwrap();
        // the bare engine
        let bare = d.path().join(format!("{engine}-bare.pdf"));
        let o = if engine == "prince" { Command::new(&bin).arg(&page).arg("-o").arg(&bare).output() } else { Command::new(&bin).arg(&page).arg(&bare).output() }.unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(hits.load(std::sync::atomic::Ordering::SeqCst) >= 1, "{engine}: the bare engine did not fetch the address");
        assert!(read_pdf(&bare).images >= 1, "{engine}: the bare engine's PDF has no picture");
        // as the worker runs it
        let before = hits.load(std::sync::atomic::Ordering::SeqCst);
        let out = d.path().join(format!("{engine}-worker.pdf"));
        run_pdf_direct(&cfg, engine, &page, &out, "req-img", None).await.unwrap();
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), before, "{engine}: the worker's engine asked the server");
        let s = read_pdf(&out);
        assert_eq!(s.images, 0, "{engine}: the worker's PDF has a picture");
        assert!(s.text.contains("A concept"), "{engine}: {}", s.text);
    }
}
