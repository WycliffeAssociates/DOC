#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! DOC's wizard step 3 (resource types) for languages `gu` and `en` and a book gu has a repository for but no chapters (Nahum, Lamentations, Ezekiel, Daniel), through the routes
//! with fake clones that hold real files. Step 2 lists the book (en has text for it); step 3 asks each language on its own: gu answers an empty list at once, en its offers. The
//! route must answer, for each language, promptly and without error; what the page does with an empty list is proved by `frontend/src/lib/resourceTypeOffers.test.ts` and
//! `e2e-ui/offer_list_web_test.ts`. Task doc-rs-step2-missing-book-hang.

mod support;

use doc_contract::Mode;
use serde_json::Value;
use std::time::Duration;
use support::*;

const EMPTY: [&str; 4] = ["nam", "lam", "ezk", "dan"];
/// The USFM file names of en's ULB for the books under test (`NN-BOOK.usfm`) and their ids.
const EN_BOOKS: [(&str, &str, &str); 5] = [("nam", "NAM", "34-NAM.usfm"), ("lam", "LAM", "26-LAM.usfm"), ("ezk", "EZK", "26-EZK.usfm"), ("dan", "DAN", "27-DAN.usfm"), ("luk", "LUK", "43-LUK.usfm")];

fn url(repo: &str) -> String {
    format!("https://content.example.org/o/{repo}")
}

/// gu as the live catalog has it (per-book Writer repositories; Luke has chapters, the four others have a repository and none) and en with a ULB that has text for all five books.
async fn gu_and_en() -> Env {
    let mut rows = vec![row(&url("gu_luk_text_reg"), "reg", "gu"), row(&url("en_ulb"), "ulb", "en")];
    for b in EMPTY {
        rows.push(row(&url(&format!("gu_{b}_text_reg")), "reg", "gu"));
    }
    let env = start(vec![Step::Ok(catalog_body(&rows))], Knobs::default()).await;
    env.git.put("gu_luk_text_reg", "manifest.yaml", b"dublin_core: {}\n");
    env.git.put("gu_luk_text_reg", "01/01.txt", b"the first chapter, with text");
    for b in EMPTY {
        env.git.put(&format!("gu_{b}_text_reg"), "manifest.yaml", b"dublin_core: {}\n");
    }
    for (_, id, file) in EN_BOOKS {
        env.git.put("en_ulb", file, format!("\\id {id}\n\\c 1\n\\p\n\\v 1 In the beginning\n").as_bytes());
    }
    env
}

/// The answer of a route, which must come at once: a hang is a test failure, not a stuck test run.
async fn answer(env: &Env, path: &str, mode: Mode) -> Value {
    let (status, body) = tokio::time::timeout(Duration::from_secs(60), async {
        let (s, b, _) = env.get(path, mode).await;
        (s, b)
    })
    .await
    .unwrap_or_else(|_| panic!("{path}: no answer in 60 s"));
    assert_eq!(status, 200, "{path}: {body}");
    body
}

fn codes(body: &Value) -> Vec<String> {
    body.as_array().unwrap().iter().map(|e| e[0].as_str().unwrap().to_string()).collect()
}

/// Step 2 with gu and en lists the four books (en has text), step 2 with gu alone does not: the masking condition of the hand test.
#[tokio::test]
async fn step_2_lists_the_four_books_with_gu_and_en_and_not_with_gu_alone() {
    let env = gu_and_en().await;
    let both = codes(&answer(&env, "/shared_book_codes/gu/en?with_text=true", Mode::Fixed).await);
    let alone = codes(&answer(&env, "/book_codes_for_lang/gu?with_text=true", Mode::Fixed).await);
    for b in EMPTY {
        assert!(both.contains(&b.to_string()), "{b} is listed for gu and en: {both:?}");
        assert!(!alone.contains(&b.to_string()), "{b} is not listed for gu alone: {alone:?}");
    }
    assert!(alone.contains(&"luk".to_string()) && both.contains(&"luk".to_string()));
}

/// The trigger: gu asked for a book it has no chapters for answers an empty list (200, at once); en, asked the same, answers its offer. Both ways of asking (the findings route too).
#[tokio::test]
async fn a_book_gu_has_no_text_for_gives_gu_an_empty_list_and_en_its_offer() {
    let env = gu_and_en().await;
    for b in EMPTY {
        for prefix in ["", "/findings"] {
            let (gu, en) = (format!("{prefix}/resource_types/gu/{b}?for_books=true"), format!("{prefix}/resource_types/en/{b}?for_books=true"));
            let (gu, en) = (answer(&env, &gu, Mode::Fixed).await, answer(&env, &en, Mode::Fixed).await);
            let (gu, en) = if prefix.is_empty() { (gu, en) } else { (gu["data"].clone(), en["data"].clone()) };
            assert_eq!(codes(&gu), Vec::<String>::new(), "gu, {b}: nothing, as an answer");
            assert_eq!(codes(&en), ["ulb"], "en, {b}");
        }
    }
    // more than one of the books at once: still the empty answer for gu and the offer for en
    assert_eq!(codes(&answer(&env, "/resource_types/gu/lam,ezk,dan,nam?for_books=true", Mode::Fixed).await), Vec::<String>::new());
    assert_eq!(codes(&answer(&env, "/resource_types/en/lam,ezk,dan,nam?for_books=true", Mode::Fixed).await), ["ulb"]);
}

/// A book gu provides: both languages offer.
#[tokio::test]
async fn a_book_gu_has_gives_both_languages_their_offer() {
    let env = gu_and_en().await;
    assert_eq!(codes(&answer(&env, "/resource_types/gu/luk?for_books=true", Mode::Fixed).await), ["reg"]);
    assert_eq!(codes(&answer(&env, "/resource_types/en/luk?for_books=true", Mode::Fixed).await), ["ulb"]);
}

/// The single-language gu case: a book gu has gives its offer; a hidden book (not reachable in step 2) is still answered, with the empty list, never left waiting.
#[tokio::test]
async fn gu_alone_answers_for_a_book_it_has_and_for_one_it_has_not() {
    let env = gu_and_en().await;
    assert_eq!(codes(&answer(&env, "/resource_types/gu/luk?for_books=true", Mode::Fixed).await), ["reg"]);
    assert_eq!(codes(&answer(&env, "/resource_types/gu/lam?for_books=true", Mode::Fixed).await), Vec::<String>::new());
    // a language that does not exist is answered with nothing too
    assert_eq!(codes(&answer(&env, "/resource_types/zz/lam?for_books=true", Mode::Fixed).await), Vec::<String>::new());
}

/// Python-compatible behaviour (`as_built`): the same requests are answered at once too, so the hang is not in the Python-compatible route either. With the flag the offer is judged by
/// the book (gu: nothing for a book with no chapters); without it, the language-wide offer of DOC's Python (gu's repository type is offered whatever the book).
#[tokio::test]
async fn the_python_compatible_route_answers_the_same_requests_at_once() {
    let env = gu_and_en().await;
    for b in EMPTY {
        let gu = codes(&answer(&env, &format!("/resource_types/gu/{b}?for_books=true"), Mode::AsBuilt).await);
        let en = codes(&answer(&env, &format!("/resource_types/en/{b}?for_books=true"), Mode::AsBuilt).await);
        assert_eq!(gu, Vec::<String>::new(), "as_built, gu, {b}");
        assert_eq!(en, ["ulb"], "as_built, en, {b}");
        let wide = codes(&answer(&env, &format!("/resource_types/gu/{b}"), Mode::AsBuilt).await);
        assert_eq!(wide, ["reg"], "as_built, language-wide, gu, {b}");
    }
}
