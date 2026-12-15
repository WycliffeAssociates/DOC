#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A hand check, not a test: a long document (more than 100 pages, so "Page 198 of 198" is as wide as it gets) in a label language, as a docx and as the PDF's HTML (the docx's
//! look, through the same `look_body` and `pdf_document_sized` the pipeline calls), with the footer the pipeline writes: "Page n of N" and the "Generated on ..." line.
//!
//!     cargo run -p doc-jobs --example footer_samples -- OUT_DIR LANG NAME before|after [PAGES_WORDS_FACTOR]
//!     prince OUT_DIR/NAME-after.html -o OUT_DIR/NAME-after.pdf ; pdftoppm -png -r 110 -f 1 -l 3 OUT_DIR/NAME-after.pdf OUT_DIR/NAME-after
//!
//! `before` is `as_built` (10 pt line, 12 pt "Page n of N"), `after` the product (both 8 pt). The label sets are read under the approval switch `draft` so a drafted language
//! (Arabic) has its words; the time is fixed so the two copies of a file differ only in the footer.

use doc_l10n::{Approval, Group, Labeler, Moment};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (out, lang, name, mode) = (std::path::PathBuf::from(&a[1]), a[2].as_str(), a[3].as_str(), a[4].as_str());
    let pt = match mode {
        "before" => None,
        "after" => Some(doc_look::css::GENERATED_SMALL_PT),
        other => panic!("before or after, not {other}"),
    };
    std::fs::create_dir_all(&out).unwrap();
    let labeler = Labeler::with_store(doc_l10n::shipped_store(Approval::Draft));
    let set = labeler.resolve(Group::Doc, lang);
    let generated = labeler.generated_on(&set, &Moment { year: 2026, month: 12, day: 12, hour: 19, minute: 30, second: 39 });
    let footer = (!set.is_english()).then(|| doc_look::css::marked_footer(&set));
    let rtl_lang = doc_look::html::rtl_label_language(&set.language);
    let rtl = rtl_lang.is_some();
    let (sentence, title) = if rtl { ("وكان في ذلك الوقت أن كتب يهوذا إلى الذين دعوا وحفظوا ليسوع المسيح، وهو يحثهم على أن يجاهدوا لأجل الإيمان.", "يهوذا: ملاحظات الترجمة") } else { ("Ug si Judas misulat ngadto sa mga gitawag ug gipanalipdan alang kang Jesu-Cristo, ug gidasig niya sila sa pagpakigbisog alang sa pagtuo nga gihatag sa usa ka higayon.", "Judas: Mga Pahinumdom sa Paghubad") };
    let factor: usize = a.get(5).and_then(|f| f.parse().ok()).unwrap_or(1);
    let mut html = String::from(r#"<h1 class="resource-title">Translation Notes</h1><p class="ulb-chapter-num">1</p>"#);
    for i in 0..(260 * factor) {
        html.push_str(&format!(r#"<p class="ulb-text"><sup class="vn">{}</sup>{sentence} {sentence} {sentence}</p>"#, i % 30 + 1));
    }
    let parts = json!([{"content": html, "is_rtl": rtl, "book_name": "Jude"}]);
    let body = doc_jobs::pipeline::look_body(&parts, rtl);
    let doc = doc_look::html::pdf_document_sized(&body, "Jude", title, "", 2026, footer.as_deref(), Some(&generated), pt.unwrap_or(doc_look::css::GENERATED_PT), rtl_lang, rtl);
    std::fs::write(out.join(format!("{name}-{mode}.html")), doc).unwrap();
    let label_lang = (!set.is_english()).then(|| set.language.clone());
    let (zip, _) = doc_docx::build_docx(&doc_docx::Job { book: "Jude", title1: title, title2: "", year: 2026, parts: &[html.as_str()], books: &[], page_footer: footer.as_deref(), generated_half_points: pt.map(|p| p * 2), generated_on: Some(&generated), label_lang: label_lang.as_deref(), rtl: &[rtl] }).unwrap();
    std::fs::write(out.join(format!("{name}-{mode}.docx")), zip).unwrap();
    println!("{name} {mode}: footer {footer:?}, line {generated:?}, rtl {rtl}");
}
