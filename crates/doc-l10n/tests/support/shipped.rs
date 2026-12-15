#![allow(dead_code)]
//! What the shipped catalog holds, read from its directories, so a test does not hard-code which messages are approved: approving a reviewed message (`ci/approve_labels.py`)
//! moves it from `catalog/draft/` to `catalog/` and must not break a test. The tests read this instead of a number or a list of twelve languages.
//!
//! Read by test binaries only: `#[path = "support/shipped.rs"] mod shipped;`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use doc_l10n::Group;

pub fn catalog() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("catalog")
}

fn stems_with_states(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).map(|r| r.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".states.json").map(str::to_string)).collect()).unwrap_or_default();
    v.sort();
    v
}

/// The languages with an approved label catalog (`catalog/<lang>.json` and its states file), in code order.
pub fn approved_languages() -> Vec<String> {
    stems_with_states(&catalog())
}

/// The ids a language has approved (the keys of `catalog/<lang>.json`); empty when it has no approved catalog.
pub fn approved_ids(lang: &str) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(catalog().join(format!("{lang}.json"))) else { return BTreeSet::new() };
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

/// The languages with a label draft (`catalog/draft/<lang>.json` and its states file), in code order.
pub fn draft_languages() -> Vec<String> {
    stems_with_states(&catalog().join("draft"))
}

/// The ids a language still has as label drafts.
pub fn draft_ids(lang: &str) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(catalog().join("draft").join(format!("{lang}.json"))) else { return BTreeSet::new() };
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

/// The ids of a label group (every English id with one of its prefixes, the seven Bible version names left out: [`doc_l10n::Store::group`]).
pub fn group_ids(group: Group) -> Vec<String> {
    doc_l10n::store().group(group.prefixes()).into_iter().map(str::to_string).collect()
}

/// Is the whole group approved in `lang` (so a document of the group reads the language's own words under the default switch)?
pub fn group_approved(lang: &str, group: Group) -> bool {
    let have = approved_ids(lang);
    group_ids(group).iter().all(|id| have.contains(id))
}

/// Does the chain of `lang` (the tag, its parent, its gateways) reach a language other than English whose whole group is approved? When it does not, a label set of the group
/// is English with the old cache key.
pub fn reaches_approved_group(lang: &str, group: Group) -> bool {
    doc_l10n::store().chain(lang).iter().any(|(l, _)| l != "en" && group_approved(l, group))
}

/// The label ids the draft sets are made of: the DOC and Passages groups, the bridge note, the notice, the passage line, the missing-verse note, the Translation Words sentence and
/// the five source notes, without the seven Bible version names (what `tests/draft.rs` calls the whole 34-id group).
pub fn drafted_group() -> BTreeSet<String> {
    let en = doc_l10n::store().english();
    let never: BTreeSet<&str> = doc_l10n::NEVER_DRAFTED.iter().copied().collect();
    en.ids()
        .filter(|id| !never.contains(*id))
        .filter(|id| {
            id.starts_with("doc_")
                || id.starts_with("passages_")
                || *id == "common_list_separator"
                || *id == "common_bridge_note"
                || *id == "common_stet_no_verse_text"
                || *id == "common_no_passage_text"
                || *id == "common_verse_missing_note"
                || *id == "common_tw_link_out"
                || id.starts_with("common_source_note_")
        })
        .map(str::to_string)
        .collect()
}

/// The approved ids of `lang` that belong to the drafted group (what a draft set no longer holds once they are approved).
pub fn approved_in_group(lang: &str) -> BTreeSet<String> {
    let want = drafted_group();
    approved_ids(lang).into_iter().filter(|id| want.contains(id)).collect()
}
