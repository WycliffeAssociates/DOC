#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! DOC's wizard step 2 (the book list) without the books that have no text (`?with_text=true`), through the routes, with fake clones that hold real files. The book list is
//! shared with Passages, STET and the Reviewer's Guide: a call without the flag is the list as it was. Task doc-rs-step2-hide-empty-books.

mod support;

use doc_contract::Mode;
use serde_json::Value;
use support::*;

const TEXT_USFM: &str = "\\id LUK\n\\c 1\n\\p\n\\v 1 In the beginning\n";
const BARE_USFM: &str = "\\id LUK\n\\h Luke\n\\c 1\n\\s1 Heading\n\\p\n\\v 1\n\\v 2\n";

/// The 41 books of the live gu catalog's shape: per-book repositories (`gu_<book>_text_reg`, two of them `ulb`), in the old Writer layout (`NN/NN.txt`); four of them
/// (Nahum, Lamentations, Ezekiel, Daniel) have a repository but no chapters.
const EMPTY: [&str; 4] = ["nam", "lam", "ezk", "dan"];
const NT: [&str; 27] = [
    "mat", "mrk", "luk", "jhn", "act", "rom", "1co", "2co", "gal", "eph", "php", "col", "1th", "2th", "1ti", "2ti", "tit", "phm", "heb", "jas", "1pe", "2pe", "1jn", "2jn", "3jn", "jud", "rev",
];
const OT_WITH_TEXT: [&str; 10] = ["gen", "exo", "lev", "num", "deu", "jos", "rut", "psa", "isa", "neh"];

fn url(repo: &str) -> String {
    format!("https://content.example.org/o/{repo}")
}

/// Language `gu` as the live catalog has it: 41 per-book repositories, 4 without chapters.
async fn gu() -> Env {
    let mut rows = Vec::new();
    let mut books: Vec<&str> = NT.to_vec();
    books.extend(OT_WITH_TEXT);
    books.extend(EMPTY);
    assert_eq!(books.len(), 41);
    for b in &books {
        let kind = if matches!(*b, "exo" | "neh") { "ulb" } else { "reg" };
        rows.push(row(&url(&format!("gu_{b}_text_{kind}")), kind, "gu"));
    }
    let env = start(vec![Step::Ok(catalog_body(&rows))], Knobs::default()).await;
    for b in &books {
        let kind = if matches!(*b, "exo" | "neh") { "ulb" } else { "reg" };
        let repo = format!("gu_{b}_text_{kind}");
        // every repository has its manifest and a title; only the ones with chapters have `NN/NN.txt`
        env.git.put(&repo, "manifest.yaml", b"dublin_core: {}\n");
        env.git.put(&repo, "front/title.txt", b.as_bytes());
        if !EMPTY.contains(b) {
            env.git.put(&repo, "01/01.txt", b"the first chapter, with text");
        }
    }
    env
}

fn codes(body: &Value) -> Vec<String> {
    body.as_array().unwrap().iter().map(|e| e[0].as_str().unwrap().to_string()).collect()
}

async fn listed(env: &Env, path: &str) -> Vec<String> {
    let (status, body, _) = env.get(path, Mode::Fixed).await;
    assert_eq!(status, 200, "{path}: {body}");
    codes(&body)
}

#[tokio::test]
async fn gu_step_2_loses_the_four_books_without_chapters_and_keeps_the_other_37() {
    let env = gu().await;
    let plain = listed(&env, "/book_codes_for_lang/gu").await;
    assert_eq!(plain.len(), 41, "the list as it was: {plain:?}");
    for b in EMPTY {
        assert!(plain.contains(&b.to_string()), "{b} is listed without the flag");
    }
    let with_text = listed(&env, "/book_codes_for_lang/gu?with_text=true").await;
    assert_eq!(with_text.len(), 37, "{with_text:?}");
    for b in EMPTY {
        assert!(!with_text.contains(&b.to_string()), "{b} has no chapters: not listed");
    }
    assert!(with_text.contains(&"luk".to_string()) && with_text.contains(&"exo".to_string()));
    // the order of the list is the one it had
    let expected: Vec<String> = plain.iter().filter(|c| !EMPTY.contains(&c.as_str())).cloned().collect();
    assert_eq!(with_text, expected);
    // `1` is `true`; `false` and `0` are the list as it was; asked again (probes remembered) the answer is the same
    assert_eq!(listed(&env, "/book_codes_for_lang/gu?with_text=1").await, expected);
    assert_eq!(listed(&env, "/book_codes_for_lang/gu?with_text=false").await.len(), 41);
    assert_eq!(listed(&env, "/book_codes_for_lang/gu?with_text=0").await.len(), 41);
    assert_eq!(listed(&env, "/book_codes_for_lang/gu?with_text=true").await, expected);
    // the Writer-layout repositories are not judged (kept): the book list shows them as the offer list does, and the plain list after the flagged one is still whole
    assert_eq!(listed(&env, "/book_codes_for_lang/gu").await.len(), 41);
    // the same books as step 3 offers something for: nothing for a hidden book, something for the others
    assert_eq!(listed(&env, "/resource_types/gu/nam?for_books=true").await, Vec::<String>::new());
    assert_eq!(listed(&env, "/resource_types/gu/luk?for_books=true").await, ["reg"]);
}

#[tokio::test]
async fn the_findings_route_and_the_usfm_only_route() {
    let env = gu().await;
    let (status, body, _) = env.get("/findings/book_codes_for_lang/gu?with_text=true", Mode::Fixed).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(codes(&body["data"]).len(), 37, "{body}");
    // the Writer layout is not a finding: it is kept, quietly (the log says so)
    assert!(!body["findings"].to_string().contains("repo_unreadable"), "{body}");
    // the flag is for step 2's two routes: the USFM-only list (Passages, STET) is not given it and stays whole
    assert_eq!(listed(&env, "/book_codes_for_lang_from_usfm_only/gu?with_text=true").await.len(), 41);
    let (status, body, _) = env.get("/book_codes_for_lang/gu?with_text=maybe", Mode::Fixed).await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("with_text"), "{body}");
}

/// A language whose every book has text keeps all of them: USFM files (a whole-Bible ULB with text in each book), and a Translation Words repository that does not matter.
#[tokio::test]
async fn a_language_with_text_in_every_book_is_listed_whole() {
    let rows = [row(&url("fr_ulb"), "ulb", "fr"), row(&url("fr_tn"), "tn", "fr")];
    let env = start(vec![Step::Ok(catalog_body(&rows))], Knobs::default()).await;
    for (file, book) in [("41-MAT.usfm", "mat"), ("42-MRK.usfm", "mrk"), ("43-LUK.usfm", "luk")] {
        env.git.put("fr_ulb", file, TEXT_USFM.replace("LUK", &book.to_uppercase()).as_bytes());
    }
    env.git.put("fr_tn", "mat/01/01.md", b"a note");
    let plain = listed(&env, "/book_codes_for_lang/fr").await;
    assert_eq!(plain, ["mat", "mrk", "luk"]);
    assert_eq!(listed(&env, "/book_codes_for_lang/fr?with_text=true").await, plain);
}

/// A book whose files are bare markers is hidden; Translation Words (no book) does not keep it listed.
#[tokio::test]
async fn a_bare_book_is_hidden_even_when_translation_words_has_entries() {
    let rows = [row(&url("hi_ulb"), "ulb", "hi"), row(&url("hi_tw"), "tw", "hi")];
    let env = start(vec![Step::Ok(catalog_body(&rows))], Knobs::default()).await;
    env.git.put("hi_ulb", "41-MAT.usfm", TEXT_USFM.as_bytes());
    env.git.put("hi_ulb", "42-MRK.usfm", BARE_USFM.as_bytes());
    env.git.put("hi_tw", "bible/kt/god.md", b"# God\n\nthe creator");
    assert_eq!(listed(&env, "/book_codes_for_lang/hi").await, ["mat", "mrk"]);
    assert_eq!(listed(&env, "/book_codes_for_lang/hi?with_text=true").await, ["mat"]);
    // step 3 for the hidden book would offer Translation Words only: the person is not led there from step 2
    assert_eq!(listed(&env, "/resource_types/hi/mrk?for_books=true").await, ["tw"]);
}

/// Two languages: the shared books are listed as before, and a shared book is hidden only when neither language has text for it.
#[tokio::test]
async fn with_two_languages_a_shared_book_is_hidden_only_when_neither_has_text() {
    // gu: Luke has chapters, Nahum and Lamentations have none. hi: Luke, Nahum with text, Lamentations none.
    let rows = [
        row(&url("gu_luk_text_reg"), "reg", "gu"),
        row(&url("gu_nam_text_reg"), "reg", "gu"),
        row(&url("gu_lam_text_reg"), "reg", "gu"),
        row(&url("hi_luk_text_reg"), "reg", "hi"),
        row(&url("hi_nam_text_reg"), "reg", "hi"),
        row(&url("hi_lam_text_reg"), "reg", "hi"),
    ];
    let env = start(vec![Step::Ok(catalog_body(&rows))], Knobs::default()).await;
    for repo in ["gu_luk_text_reg", "hi_luk_text_reg", "hi_nam_text_reg"] {
        env.git.put(repo, "01/01.txt", b"text");
    }
    for repo in ["gu_nam_text_reg", "gu_lam_text_reg", "hi_lam_text_reg"] {
        env.git.put(repo, "manifest.yaml", b"dublin_core: {}\n");
    }
    let plain = listed(&env, "/shared_book_codes/gu/hi").await;
    let mut sorted = plain.clone();
    sorted.sort();
    assert_eq!(sorted, ["lam", "luk", "nam"]);
    // the list keeps its order; Nahum: hi has text (gu has none) so it stays; Lamentations: neither has text, so it goes
    let expected: Vec<String> = plain.iter().filter(|c| *c != "lam").cloned().collect();
    assert_eq!(listed(&env, "/shared_book_codes/gu/hi?with_text=true").await, expected);
    let swapped = listed(&env, "/shared_book_codes/hi/gu?with_text=true").await;
    assert_eq!(swapped.len(), 2);
    assert!(swapped.contains(&"luk".to_string()) && swapped.contains(&"nam".to_string()));
    let (status, body, _) = env.get("/findings/shared_book_codes/gu/hi?with_text=true", Mode::Fixed).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(codes(&body["data"]), expected);
    assert_eq!(listed(&env, "/shared_book_codes/gu/hi?with_text=false").await, plain);
    // one language alone is judged alone
    assert_eq!(listed(&env, "/book_codes_for_lang/gu?with_text=true").await, ["luk"]);
    // gu's Luke is in the old layout (kept, not judged), hi's Luke and Nahum are too: the 'text' above is the layout's, the empty ones are the ones with no file at all
}

/// Fail-open: what cannot be judged stays listed (a file that cannot be decoded; the old layout), the findings route says why once, and the check never fails the list.
#[tokio::test]
async fn what_cannot_be_judged_stays_listed_and_the_findings_route_says_why_once() {
    let rows = [row(&url("ga_ulb"), "ulb", "ga"), row(&url("ga_tn"), "tn", "ga")];
    let env = start(vec![Step::Ok(catalog_body(&rows))], Knobs::default()).await;
    env.git.put("ga_tn", "mat/01/01.md", &[0xff, 0xfe, 0x41]); // cannot be decoded: kept
    env.git.put("ga_ulb", "42-MRK.usfm", BARE_USFM.as_bytes()); // bare: hidden
    env.git.put("ga_ulb", "43-LUK.usfm", TEXT_USFM.as_bytes());
    let plain = listed(&env, "/book_codes_for_lang/ga").await;
    let mut sorted = plain.clone();
    sorted.sort();
    assert_eq!(sorted, ["luk", "mat", "mrk"]);
    let expected: Vec<String> = plain.iter().filter(|c| *c != "mrk").cloned().collect();
    assert_eq!(listed(&env, "/book_codes_for_lang/ga?with_text=true").await, expected);
    let (status, body, _) = env.get("/findings/book_codes_for_lang/ga?with_text=true", Mode::Fixed).await;
    assert_eq!(status, 200, "{body}");
    let findings = body["findings"].to_string();
    assert!(findings.contains("repo_unreadable"), "{findings}");
    assert_eq!(findings.matches("repo_unreadable").count(), 1, "one finding, not one per book: {findings}");
}

/// The switch: a deployment that keeps DOC's offer rule (`offer_needs_verse_text: false`) and `as_built` (DOC's list as it is) answer with the list as it was, flag or not.
#[tokio::test]
async fn the_list_is_as_it_was_when_the_offer_rule_is_off_and_in_as_built() {
    let rows = [row(&url("hi_ulb"), "ulb", "hi")];
    let body = catalog_body(&rows);
    let off = start(vec![Step::Ok(body.clone())], Knobs { app: Box::new(|c| c.offer_needs_verse_text = false), ..Knobs::default() }).await;
    off.git.put("hi_ulb", "41-MAT.usfm", TEXT_USFM.as_bytes());
    off.git.put("hi_ulb", "42-MRK.usfm", BARE_USFM.as_bytes());
    assert_eq!(listed(&off, "/book_codes_for_lang/hi?with_text=true").await, ["mat", "mrk"]);
    let on = start(vec![Step::Ok(body)], Knobs::default()).await;
    on.git.put("hi_ulb", "41-MAT.usfm", TEXT_USFM.as_bytes());
    on.git.put("hi_ulb", "42-MRK.usfm", BARE_USFM.as_bytes());
    let (status, body, _) = on.get("/book_codes_for_lang/hi?with_text=true", Mode::AsBuilt).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(codes(&body), ["mat", "mrk"]);
}
