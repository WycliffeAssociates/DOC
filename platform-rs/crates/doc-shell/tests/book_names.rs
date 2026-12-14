#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The book-list API (the choose-books page and the basket that lists the chosen books' names read it) gives the same book name the document shows: the capital-case rule
//! (captain, 2026-12-08) picks `\toc1`/`\toc2` when `\h` is all capitals and the toc has the same word in capital case; otherwise the name is as written. id_ayt Genesis is
//! `KEJADIAN` in `\h` and `Kejadian` in `\toc1`; its New Testament books are in capitals in all three markers, so they stay as written.

mod support;

use doc_contract::Mode;
use support::*;

fn names(v: &serde_json::Value) -> Vec<(String, String)> {
    v.as_array().unwrap().iter().map(|e| (e[0].as_str().unwrap().to_string(), e[1].as_str().unwrap().to_string())).collect()
}

/// A fake `git` whose clone is an id_ayt-like repository: Genesis and Leviticus have a capital-case `\toc1`, Matthew has capitals everywhere.
fn install_usfm_repo(env: &Env) {
    let script = r#"#!/usr/bin/env bash
dest="${@: -1}"
mkdir -p "$dest/.git/objects"
echo "[core]" > "$dest/.git/config"; echo "ref: refs/heads/master" > "$dest/.git/HEAD"
printf '\\id GEN\n\\h KEJADIAN\n\\toc1 Kejadian\n\\toc2 Kej.\n\\toc3 gen\n\\mt1 KEJADIAN\n\\c 1\n\\p\n\\v 1 x\n' > "$dest/01-GEN.usfm"
printf '\\id LEV\n\\h IMAMAT\n\\toc1 Imamat\n\\toc2 Im.\n\\toc3 lev\n\\c 1\n\\p\n\\v 1 x\n' > "$dest/03-LEV.usfm"
printf '\\id MAT\n\\h MATIUS\n\\toc1 MATIUS\n\\toc2 MATIUS\n\\toc3 mat\n\\c 1\n\\p\n\\v 1 x\n' > "$dest/41-MAT.usfm"
exit 0
"#;
    std::fs::write(&env.git.bin, script).unwrap();
}

#[tokio::test]
async fn the_choose_books_list_and_the_basket_carry_the_toc_spelling() {
    let catalog = catalog_body(&[row("https://content.example.org/o/id_ayt", "ulb", "id")]);
    let env = start(vec![Step::Ok(catalog)], Knobs::default()).await;
    install_usfm_repo(&env);
    let want = vec![("gen".to_string(), "Kejadian".to_string()), ("lev".to_string(), "Imamat".to_string()), ("mat".to_string(), "MATIUS".to_string())];
    // the choose-books page: every book of the language, and the USFM-only list
    for path in ["/book_codes_for_lang/id", "/book_codes_for_lang_from_usfm_only/id"] {
        let (status, body, _) = env.get(path, Mode::Fixed).await;
        assert_eq!(status, 200, "{path}: {body}");
        assert_eq!(names(&body), want, "{path}");
    }
    // the basket lists the chosen books of two languages by the names of the shared list
    let (status, body, _) = env.get("/shared_book_codes/id/id", Mode::Fixed).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(names(&body), want, "shared_book_codes");
}

/// Task doc-rs-ot-buttons-names-not-localized: the four OT Survey labels of Passages take their book names from this route, for the first CHOSEN language (not the interface
/// language). es-419 has resources of its own: the route answers its own (Spanish) names. A language with only Translation Notes (pmy has no Bible text) still answers a list of
/// the books of its notes, every name filled (kitchen's, else English), so the page has names to show.
#[tokio::test]
async fn the_ot_survey_names_route_answers_the_chosen_languages_own_names_and_fills_a_language_without_a_bible() {
    let catalog = catalog_body(&[row("https://content.example.org/o/es-419_ulb", "ulb", "es-419"), row("https://content.example.org/o/pmy_tn", "tn", "pmy")]);
    let env = start(vec![Step::Ok(catalog)], Knobs::default()).await;
    env.git.put("es-419_ulb", "01-GEN.usfm", "\\id GEN\n\\h Génesis\n\\toc1 Génesis\n\\toc2 Génesis\n\\toc3 gen\n\\c 1\n\\p\n\\v 1 x\n".as_bytes());
    env.git.put("es-419_ulb", "05-DEU.usfm", "\\id DEU\n\\h Deuteronomio\n\\toc1 Deuteronomio\n\\toc2 Deuteronomio\n\\toc3 deu\n\\c 1\n\\p\n\\v 1 x\n".as_bytes());
    env.git.put("pmy_tn", "gen/01/01.md", b"a note");
    env.git.put("pmy_tn", "deu/01/01.md", b"a note");
    let (status, body, _) = env.get("/book_codes_for_lang_from_usfm_only/es-419", Mode::Fixed).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(names(&body), vec![("gen".to_string(), "Génesis".to_string()), ("deu".to_string(), "Deuteronomio".to_string())], "es-419: its own names, not English");
    let (status, body, _) = env.get("/book_codes_for_lang_from_usfm_only/pmy", Mode::Fixed).await;
    assert_eq!(status, 200, "{body}");
    let pmy = names(&body);
    assert_eq!(pmy.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["gen", "deu"], "{pmy:?}");
    assert!(pmy.iter().all(|(_, n)| !n.trim().is_empty()), "every name is filled: {pmy:?}");
}
