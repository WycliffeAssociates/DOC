#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The approval switch and the machine drafts of the test round (nl, ne, es-419, fr, hi, id): with the switch `required` (the default) nothing draft is ever read; with it on
//! (`draft`) a draft is read as if approved, after the same checks as approved text (parses, the English placeholders, the hash of the English text it was drafted from).
//! Nothing is ever marked approved here.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use doc_l10n::{key_suffix, shipped_store, Approval, Catalog, Group, Labeler, State, Step};

#[path = "support/shipped.rs"]
mod shipped;
use shipped::{approved_ids, draft_ids, group_approved, reaches_approved_group};

/// The notes read outside every label group: one of them still being a draft marks the set of a language and moves its version.
const OUTSIDE_NOTES: [&str; 4] = ["common_stet_no_verse_text", "common_no_passage_text", "common_verse_missing_note", "common_tw_link_out"];

/// Does the process run with the approval switch off? The variable's own reading decides, not whether it is set: CI exports `DOC_L10N_APPROVAL=required`, and a test
/// that waited for the variable to be absent skipped its approval-off checks in exactly the job that is meant to run them. Only a process that exports `draft` skips them
/// (its process-wide store is then the draft one).
fn switch_is_off() -> bool {
    Approval::parse(std::env::var(doc_l10n::APPROVAL_ENV).ok().as_deref()) == Approval::Required
}

/// Does a label set of `group` in `lang`, read under the switch `draft`, use draft text: a word of the group that is not approved, or one of the notes read outside it?
fn uses_draft(lang: &str, group: Group) -> bool {
    !group_approved(lang, group) || OUTSIDE_NOTES.iter().any(|id| draft_ids(lang).contains(*id))
}

/// Every language that has a draft file and its states file in `catalog/draft` (what `build.rs` carries): the directory is the list, so a batch of languages adds files only.
fn langs() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir()).unwrap().flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".states.json").map(str::to_string)).collect();
    v.sort();
    v
}

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("catalog/draft")
}

fn on() -> Labeler {
    Labeler::with_store(shipped_store(Approval::Draft))
}

fn off() -> Labeler {
    Labeler::with_store(shipped_store(Approval::Required))
}

/// The seven Bible version names that carry a native title and/or English descriptive words. DOC gives them as they are in every language: they are never drafted (product decision,
/// docs/L10N.md "What is machine-drafted"), so no draft file has them and a document in any language shows the English catalog's text.
const NEVER_DRAFTED: [&str; 7] = ["ayt", "tbi", "nav", "blv", "bpb", "f10", "cuv"];

fn never_drafted() -> BTreeSet<String> {
    assert_eq!(doc_l10n::NEVER_DRAFTED.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(), NEVER_DRAFTED.iter().map(|c| format!("doc_resource_name_{c}")).collect::<BTreeSet<_>>());
    NEVER_DRAFTED.iter().map(|c| format!("doc_resource_name_{c}")).collect()
}

/// The ids a draft set must have: the DOC and Passages groups, the bridge note, the notice for a language with no verse text, the line of a passage with no text, the five sentences of
/// the notes about a chapter whose source text has a problem; not the seven names above.
fn wanted() -> BTreeSet<String> {
    let en = doc_l10n::store().english();
    let skip = never_drafted();
    en.ids().filter(|id| !skip.contains(*id)).filter(|id| id.starts_with("doc_") || id.starts_with("passages_") || *id == "common_list_separator" || *id == "common_bridge_note" || *id == "common_stet_no_verse_text" || *id == "common_no_passage_text" || *id == "common_verse_missing_note" || *id == "common_tw_link_out" || id.starts_with("common_source_note_")).map(str::to_string).collect()
}

#[test]
fn the_switch_reads_draft_and_nothing_else_is_draft() {
    assert_eq!(Approval::parse(None), Approval::Required);
    assert_eq!(Approval::parse(Some("")), Approval::Required);
    assert_eq!(Approval::parse(Some("required")), Approval::Required);
    assert_eq!(Approval::parse(Some("drafts")), Approval::Required, "a misspelling never lets unapproved text through");
    assert_eq!(Approval::parse(Some("draft")), Approval::Draft);
    assert_eq!(Approval::parse(Some(" Draft ")), Approval::Draft);
    assert_eq!(Approval::Draft.as_str(), "draft");
    assert_eq!(Approval::Required.as_str(), "required");
    // this test binary runs with the switch off (no variable, or `required` as CI exports it): the shipped store is `required`
    if switch_is_off() {
        assert_eq!(doc_l10n::approval(), Approval::Required);
        assert!(!doc_l10n::store().accepts_drafts());
    }
}

#[test]
fn every_draft_is_marked_draft_never_approved_and_passes_the_catalog_checks() {
    let want = wanted();
    assert_eq!(want.len(), 34, "20 DOC ids (27 less the seven Bible version names; `doc_generated_on` is the 25th, `doc_tw_used_in` and `doc_tw_used_in_more` the 26th and 27th), 4 Passages ids, the bridge note, the notice, the passage line, the missing verse note, the sentence of the Translation Words link page and the five sentences of the source notes: {want:?}");
    let store = shipped_store(Approval::Draft);
    assert_eq!(store.draft_languages(), langs().iter().map(String::as_str).collect::<Vec<_>>());
    assert!(langs().len() >= 6, "the six languages of the first round are still there: {:?}", langs());
    for lang in langs() {
        let lang = lang.as_str();
        let messages = fs::read_to_string(dir().join(format!("{lang}.json"))).unwrap();
        let states = fs::read_to_string(dir().join(format!("{lang}.states.json"))).unwrap();
        assert!(!states.contains("approved") && !states.contains("proposed"), "{lang}: nothing is marked approved");
        let cat = Catalog::translation(lang, &messages, Some(&states)).unwrap();
        let ids: BTreeSet<String> = cat.ids().map(str::to_string).collect();
        // the whole group minus what a reviewer has approved since (`ci/approve_labels.py` moves a message out of the draft file): no id twice, none lost
        let approved = shipped::approved_in_group(lang);
        let left: BTreeSet<String> = want.difference(&approved).cloned().collect();
        assert_eq!(ids, left, "{lang}: every document label, the bridge note and the notice that is not approved yet, and nothing of STET's approved set");
        let english = doc_l10n::store().english();
        for id in &ids {
            let e = cat.get(id).unwrap();
            assert_eq!(e.state, State::Draft, "{lang} {id}");
            assert!(e.message.check().is_ok(), "{lang} {id} parses");
            assert_eq!(e.source_hash.as_deref(), Some(doc_l10n::source_hash(english.get(id).unwrap().message.source()).as_str()), "{lang} {id}: the hash of the English text");
            let (mut a, mut b) = (e.message.placeholders().unwrap(), english.get(id).unwrap().message.placeholders().unwrap());
            a.sort();
            b.sort();
            assert_eq!(a, b, "{lang} {id}: the English placeholders");
            // read under the switch, through the same checks as approved text
            assert!(store.readable_kind(lang, id).is_some_and(|(_, draft)| draft), "{lang} {id} is readable as a draft");
            assert!(off().store().readable(lang, id).is_none(), "{lang} {id}: nothing is read with the switch off");
        }
        // the draft is a translation: not the English text (except where the words are the same in the language: the separator, the script-only names)
        let same: Vec<&String> = ids.iter().filter(|id| cat.get(id).unwrap().message.source() == english.get(id).unwrap().message.source()).collect();
        assert!(same.len() <= 4, "{lang}: untranslated: {same:?}");
    }
}

#[test]
fn a_language_with_approved_text_keeps_it_and_the_draft_adds_only_what_is_missing() {
    // the languages that have approved STET labels and drafts too
    let both: Vec<String> = langs().into_iter().filter(|l| doc_l10n::store().catalog(l).is_some()).collect();
    assert_eq!(both.iter().filter(|l| !approved_ids(l).is_empty()).count(), both.len());
    assert!(both.len() >= 3, "{both:?}");
    for lang in &both {
        let lang = lang.as_str();
        let approved = doc_l10n::store().catalog(lang).unwrap();
        let draft = shipped_store(Approval::Draft);
        let draft = draft.draft_catalog(lang).unwrap();
        for id in approved.ids() {
            assert!(draft.get(id).is_none(), "{lang} {id} is approved: the draft file does not repeat it");
            assert_eq!(approved.get(id).unwrap().state, State::Approved);
        }
        // with the switch on, the approved STET set is the very same text and not a draft
        let (a, b) = (on().resolve(Group::Stet, lang), off().resolve(Group::Stet, lang));
        assert_eq!((&a.messages, &a.language, a.step), (&b.messages, &b.language, b.step), "{lang}: the seven approved labels are the same text");
        // the notice for a language with no verse text lives outside the group and is a draft here (until a reviewer approves it): it alone marks the set and moves its version
        if OUTSIDE_NOTES.iter().any(|id| draft_ids(lang).contains(*id)) {
            assert!(a.draft && !b.draft && a.version != b.version, "{lang}");
        } else {
            assert!(!a.draft && !b.draft, "{lang}: every note is approved, nothing is a draft");
        }
        assert_eq!(b.findings(Group::Stet).len(), 0);
    }
}

#[test]
fn off_the_drafts_are_never_read_and_the_labels_are_english_with_the_old_key() {
    for lang in langs() {
        let lang = lang.as_str();
        for group in [Group::Doc, Group::Passages] {
            let set = off().resolve(group, lang);
            // English unless a whole group of an approved catalog (the language's, or a language its chain reaches) is there: the directory says
            if reaches_approved_group(lang, group) {
                assert!(!set.is_english() && !set.draft && !set.messages.is_empty(), "{lang} {group:?}: an approved group is read, as approved");
            } else {
                assert!(set.is_english() && !set.draft && set.messages.is_empty(), "{lang} {group:?}");
                assert_eq!(key_suffix([&set]), "");
            }
            assert!(set.draft_finding(group).is_none());
        }
        // and the process-wide shipped store, with no variable set, is the same
        if switch_is_off() {
            assert_eq!(Labeler::shipped().resolve(Group::Doc, lang).is_english(), !reaches_approved_group(lang, Group::Doc));
        }
    }
}

#[test]
fn on_the_drafts_answer_for_doc_and_passages_with_a_version_and_a_finding() {
    let mut versions: BTreeSet<(String, Group, String)> = BTreeSet::new();
    for lang in langs() {
        let lang = lang.as_str();
        for group in [Group::Doc, Group::Passages] {
            let set = on().resolve(group, lang);
            // a draft set is marked draft while any word it reads (the group, or a note outside it) is a draft; a group a reviewer approved whole is read as approved
            let draft = uses_draft(lang, group);
            assert_eq!((set.language.as_str(), set.step, set.draft), (lang, Step::Exact, draft), "{lang} {group:?}");
            assert!(!set.fell_back());
            assert!(!set.messages.is_empty());
            let suffix = key_suffix([&set]);
            assert!(suffix.starts_with("_l") && suffix.len() == 10, "{lang} {group:?}: {suffix}");
            versions.insert((lang.to_string(), group, set.version.clone()));
            let findings = set.findings(group);
            if draft {
                assert_eq!(findings.len(), 1, "{lang} {group:?}: {findings:?}");
                assert_eq!(findings[0]["code"], "labels_used_draft");
                assert_eq!(findings[0]["severity"], "info");
                assert_eq!(findings[0]["lang"], lang);
            } else {
                assert!(findings.is_empty(), "{lang} {group:?}: nothing is a draft: {findings:?}");
            }
        }
    }
    assert_eq!(versions.len(), 2 * langs().len(), "one version per language and group");
    // English is as it was under the switch
    for group in [Group::Doc, Group::Passages, Group::Stet] {
        let en = on().resolve(group, "en");
        assert_eq!(en, off().resolve(group, "en"));
        assert!(en.findings(group).is_empty());
    }
    // a language with no draft and no approved set is English with the fallback finding, as before
    // (bg: the batches of gateway languages give ceb and the others a draft; bg has only approved STET labels and an inert bridge note)
    assert!(!langs().contains(&"bg".to_string()), "bg is the language of this check: it has no draft");
    let bg = on().resolve(Group::Doc, "bg");
    assert_eq!(bg, off().resolve(Group::Doc, "bg"));
}

#[test]
fn a_draft_is_not_the_cache_entry_of_the_same_words_approved() {
    // the version of a draft set hashes a draft marker with the text, so the same words approved later would be another key (and another document, not a stale one)
    use doc_l10n::{Catalog, Store};
    let mut approved = Store::new(Catalog::english(doc_l10n::EN_JSON).unwrap());
    let mut states = serde_json::Map::new();
    let mut texts = serde_json::Map::new();
    let mut nl: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&fs::read_to_string(dir().join("nl.json")).unwrap()).unwrap();
    // what nl has approved since moves out of its draft file: the fixture is the whole of its words, approved and draft
    if let Ok(text) = fs::read_to_string(shipped::catalog().join("nl.json")) {
        nl.extend(serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text).unwrap());
    }
    for (id, t) in &nl {
        let en = doc_l10n::store().english().get(id).unwrap().message.source();
        texts.insert(id.clone(), t.clone());
        states.insert(id.clone(), serde_json::json!({"state": "approved", "en": doc_l10n::source_hash(en)}));
    }
    approved.add(Catalog::translation("nl", &serde_json::to_string(&texts).unwrap(), Some(&serde_json::to_string(&states).unwrap())).unwrap());
    let a = Labeler::with_store(approved).resolve(Group::Doc, "nl");
    let d = on().resolve(Group::Doc, "nl");
    assert!(!a.draft);
    assert_eq!(a.messages, d.messages, "the same words");
    if uses_draft("nl", Group::Doc) {
        assert!(d.draft);
        assert_ne!(a.version, d.version, "not the same key");
    } else {
        assert!(!d.draft && a.version == d.version, "nothing of nl's DOC set is a draft any more: the same words are the same key");
    }
}

#[test]
fn a_stale_or_bad_draft_is_not_read() {
    use doc_l10n::Store;
    // a draft that records another English text's hash, or a placeholder the English message lacks, is not read even with the switch on
    let mut store = Store::new(Catalog::english(r#"{"doc_chapter_label": "Chapter {number}", "doc_testament_old": "Old Testament"}"#).unwrap());
    let h = doc_l10n::source_hash("Chapter {number}");
    store.add_draft(
        Catalog::translation(
            "qq",
            r#"{"doc_chapter_label": "Hoofdstuk {number}", "doc_testament_old": "Oude {extra}"}"#,
            Some(&format!(r#"{{"doc_chapter_label": {{"state": "draft", "en": "{h}"}}, "doc_testament_old": {{"state": "draft", "en": "{h}"}}}}"#)),
        )
        .unwrap(),
    );
    assert!(store.readable("qq", "doc_chapter_label").is_none(), "the switch is off");
    store.set_accept_drafts(true);
    assert!(store.readable("qq", "doc_chapter_label").is_some());
    assert!(store.readable("qq", "doc_testament_old").is_none(), "wrong hash and a placeholder the English does not have");
    // no state file: a draft without a recorded hash is not read
    store.add_draft(Catalog::translation("qr", r#"{"doc_chapter_label": "Hoofdstuk {number}"}"#, None).unwrap());
    assert!(store.readable("qr", "doc_chapter_label").is_none());
}

#[test]
fn an_explicit_request_for_traditional_chinese_is_not_answered_with_the_simplified_words() {
    use doc_l10n::{parent, WebStore};
    // the parent chain stops at the region of Traditional Chinese and at the Hant script; Simplified tags keep their parent
    for tag in ["zh-tw", "zh-hk", "zh-mo", "cmn-tw", "yue-hk", "zh-hant", "zh-hant-tw", "zh-hant-hk"] {
        assert_ne!(parent(tag).as_deref(), Some("zh"), "{tag}");
    }
    assert_eq!(parent("zh-cn").as_deref(), Some("zh"));
    assert_eq!(parent("zh-sg").as_deref(), Some("zh"));
    assert_eq!(parent("zh-hans-cn").as_deref(), Some("zh-hans"));
    assert_eq!(parent("zh-hans").as_deref(), Some("zh"), "Simplified by script is a child of zh");
    assert_eq!(parent("ur-deva"), None, "every other script still stands alone");
    assert_eq!(parent("sr-latn"), None);
    assert_eq!(parent("en-tw").as_deref(), Some("en"), "only the Chinese languages are touched");
    // under the draft switch: labels and web pages
    let l = on();
    for tag in ["zh-TW", "zh-HK", "zh-MO", "zh_TW", "zh-Hant", "zh-Hant-TW", "cmn-TW", "yue-HK"] {
        for g in [Group::Doc, Group::Passages, Group::Stet] {
            let s = l.resolve(g, tag);
            assert_eq!(s.language, "en", "{tag} {g:?}: English, as before the zh draft");
        }
        let web = WebStore::new(Approval::Draft);
        assert_eq!(web.served(tag).language, "en", "{tag}: web");
        assert!(web.served(tag).messages.is_empty(), "{tag}: web");
        let (rel, _) = web.served_related(tag).unwrap();
        assert_eq!(rel.language, "en", "{tag}: related");
    }
    // Simplified: still zh
    for tag in ["zh", "zh-CN", "zh-SG", "zh-Hans", "zh-Hans-CN", "cmn"] {
        assert_eq!(l.resolve(Group::Doc, tag).language, "zh", "{tag}");
        assert_eq!(WebStore::new(Approval::Draft).served_related(tag).unwrap().0.language, "zh", "{tag}: related");
    }
    assert_eq!(WebStore::new(Approval::Draft).served("zh-CN").language, "zh");
    assert_eq!(WebStore::new(Approval::Draft).served("zh-SG").language, "zh");
}

/// The two messages of an empty column and an empty cell: English words as the product owner's wording (no Bible text *available in the source catalog*), read outside every group
/// (a language does not lose its labels for them), a draft only under the switch, and the draft moves the label set's version (so the cache key follows the text).
#[test]
fn the_notice_and_the_line_of_a_passage_with_no_text_are_read_outside_the_group_and_only_as_drafts() {
    assert_eq!(doc_l10n::fmt("common_stet_no_verse_text", &[("language", "Chinese (zh)".into())]), "No Bible text is available for Chinese (zh) in the source catalog, so its verse cells are empty.");
    assert_eq!(doc_l10n::text("common_no_passage_text"), "No text is available for this passage.");
    assert_eq!(doc_l10n::no_verse_text_notice("en", "Chinese (zh)"), doc_l10n::fmt("common_stet_no_verse_text", &[("language", "Chinese (zh)".into())]));
    assert_eq!(doc_l10n::no_passage_text_note("en"), "No text is available for this passage.");
    // not in a label group: the groups' ids are the same as before (a language with an approved set keeps it)
    for group in [Group::Doc, Group::Passages, Group::Stet] {
        assert!(!group.prefixes().iter().any(|p| "common_no_passage_text".starts_with(p) || "common_stet_no_verse_text".starts_with(p)), "{group:?}");
    }
    // with the switch off (the shipped default) a drafted language still gets English words; on, its own draft
    let on_store = shipped_store(Approval::Draft);
    let off_store = shipped_store(Approval::Required);
    for lang in langs() {
        let lang = lang.as_str();
        for id in ["common_no_passage_text", "common_stet_no_verse_text"] {
            // a draft is never read with the switch off; approved text is read with it off or on
            let approved = approved_ids(lang).contains(id);
            assert_eq!(off_store.readable(lang, id).is_some(), approved, "{lang} {id}: a draft is never read with the switch off, approved text is");
            let (entry, is_draft) = on_store.readable_kind(lang, id).unwrap_or_else(|| panic!("{lang}: no readable text of {id}"));
            assert_eq!((is_draft, entry.state == State::Draft), (!approved, !approved), "{lang} {id}");
        }
    }
    let fr = on_store.readable(&"fr", "common_no_passage_text").unwrap();
    assert!(!fr.message.source().is_empty() && fr.message.source() != doc_l10n::text("common_no_passage_text"), "{}", fr.message.source());
    if !approved_ids("fr").contains("common_no_passage_text") {
        assert!(fr.message.source().starts_with("Aucun texte"), "{}", fr.message.source());
    }
    // the set that carries only drafts outside its group is marked draft and has its own version
    let (a, b) = (on().resolve(Group::Passages, "fr"), off().resolve(Group::Passages, "fr"));
    if uses_draft("fr", Group::Passages) {
        assert!(a.draft && !b.draft && a.version != b.version);
    } else {
        assert!(!a.draft && !b.draft);
    }
}

#[test]
fn the_seven_bible_version_names_are_never_drafted_and_every_language_gives_the_english_text() {
    // ayt, tbi, nav, blv, bpb, f10 and cuv have a native title and/or English descriptive words; machine-drafting them would render those words (an AI-translated Bible name).
    // They are not in any draft file or states file, and a document in a drafted language shows exactly the English catalog's text, with the switch on or off.
    let english = doc_l10n::store().english();
    let skip = never_drafted();
    assert_eq!(skip.len(), 7);
    let web_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("catalog/web");
    for id in &skip {
        assert!(english.get(id).is_some_and(|e| e.message.plain().is_some()), "{id} is plain English text in the catalog");
    }
    assert_eq!(english.get("doc_resource_name_cuv").unwrap().message.source(), "新标点和合本", "cuv's native Chinese title is the same text in every language");
    let store = shipped_store(Approval::Draft);
    for lang in langs() {
        let lang = lang.as_str();
        let messages = fs::read_to_string(dir().join(format!("{lang}.json"))).unwrap();
        let states = fs::read_to_string(dir().join(format!("{lang}.states.json"))).unwrap();
        for id in &skip {
            assert!(!messages.contains(id.as_str()) && !states.contains(id.as_str()), "{lang}: {id} is in the draft files");
            assert!(store.readable_kind(lang, id).is_none(), "{lang}: {id} is read from a draft");
        }
        for labeler in [on(), off()] {
            for group in [Group::Doc, Group::Passages] {
                let set = labeler.resolve(group, lang);
                for (code, id) in NEVER_DRAFTED.iter().zip(skip_in_order().iter()) {
                    let want = english.get(id).unwrap().message.source();
                    assert!(!set.messages.contains_key(id), "{lang} {group:?}: {id} is not carried by the set");
                    assert_eq!(set.text(id), want, "{lang} {group:?}: {id}");
                    assert_eq!(set.resource_type_name(code).as_deref(), Some(want), "{lang} {group:?}: the resource type name of {code}");
                }
            }
        }
    }
    // the web catalogs do not draft them either (the resource types page keeps a Bible's own title as the server gives it)
    for entry in fs::read_dir(web_dir.join("doc/draft")).unwrap().flatten() {
        let text = fs::read_to_string(entry.path()).unwrap();
        for id in &skip {
            assert!(!text.contains(id.as_str()), "{}: {id}", entry.path().display());
        }
        for code in NEVER_DRAFTED {
            assert!(!text.contains(&format!("doc_resource_type_{code}\"")), "{}: the web page does not draft the name of {code}", entry.path().display());
        }
    }
}

fn skip_in_order() -> Vec<String> {
    NEVER_DRAFTED.iter().map(|c| format!("doc_resource_name_{c}")).collect()
}

#[test]
fn the_draft_finding_says_which_words_are_machine_drafted_in_the_approved_sentence() {
    // the product owner's approved wording (2026-12-08); {language} is the language whose words the document used
    for lang in ["fr", "zh", "ur"] {
        if !uses_draft(lang, Group::Doc) {
            continue; // every word is approved: there is no finding to word
        }
        let set = on().resolve(Group::Doc, lang);
        let finding = set.draft_finding(Group::Doc).unwrap();
        let want = format!("The words DOC adds around the content, such as headings, \"Chapter\", \"Page 1 of 3\", resource type names and notices, are machine-drafted in {lang} and have not been reviewed by a speaker. Bible text and translation resources are not machine-translated.");
        assert_eq!(finding["message"], want.as_str());
        assert_eq!((finding["code"].as_str(), finding["severity"].as_str(), finding["lang"].as_str()), (Some("labels_used_draft"), Some("info"), Some(lang)));
    }
}

#[test]
fn the_sentence_of_the_translation_words_link_page_is_english_with_the_switch_off_and_a_draft_in_every_language_with_it_on() {
    let url = "https://bibleineverylanguage.org/resources/languages/ceb?resource-type=tw";
    let english = "The Translation Words for Cebuano (ceb) are not printed in this document. They are available online: https://bibleineverylanguage.org/resources/languages/ceb?resource-type=tw";
    let read = |lang: &str| doc_l10n::tw_link_out_text(lang, "Cebuano (ceb)", url).unwrap_or_else(|| doc_l10n::fmt("common_tw_link_out", &[("language", "Cebuano (ceb)".into()), ("url", url.into())]));
    assert_eq!(read("en"), english);
    assert_eq!(read("xx"), english, "a language the catalog does not know reads English");
    for word in ["error", "bug", "fix", "wrong", "mistake"] {
        assert!(!english.to_lowercase().contains(word), "{word}");
    }
    // the process runs with the switch off: no draft is read
    if switch_is_off() {
        for lang in langs() {
            if approved_ids(&lang).contains("common_tw_link_out") {
                assert_ne!(read(&lang), english, "{lang}: approved text is read with the switch off");
            } else {
                assert_eq!(read(&lang), english, "{lang}: a draft is never read with the switch off");
            }
        }
    }
    let on_store = shipped_store(Approval::Draft);
    let off_store = shipped_store(Approval::Required);
    for lang in langs() {
        let lang = lang.as_str();
        let approved = approved_ids(lang).contains("common_tw_link_out");
        assert_eq!(off_store.readable(lang, "common_tw_link_out").is_some(), approved, "{lang}");
        let (entry, is_draft) = on_store.readable_kind(lang, "common_tw_link_out").unwrap_or_else(|| panic!("{lang}: no readable text"));
        assert_eq!((is_draft, entry.state == State::Draft), (!approved, !approved), "{lang}");
        let text = doc_l10n::Message::new(entry.message.source()).format(lang, &[("language", "Cebuano (ceb)".into()), ("url", "URL".into())]).unwrap();
        assert!(text.contains("Cebuano (ceb)") && text.contains("URL"), "{lang}: {text}");
    }
    // outside every label group, so a set that carries only this draft is marked draft too
    for group in [Group::Doc, Group::Passages, Group::Stet] {
        assert!(!group.prefixes().iter().any(|p| "common_tw_link_out".starts_with(p)), "{group:?}");
    }
    let (a, b) = (on().resolve(Group::Doc, "fr"), off().resolve(Group::Doc, "fr"));
    if uses_draft("fr", Group::Doc) {
        assert!(a.draft && !b.draft && a.version != b.version);
    } else {
        assert!(!a.draft && !b.draft);
    }
}
