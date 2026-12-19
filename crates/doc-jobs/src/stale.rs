//! A document made from an earlier copy says so. When a refresh fails and an earlier copy exists, the acquirer serves the earlier copy of a repository and the
//! catalog serves the snapshot it holds: the document is still made, and its findings file carries one quiet finding for each repository (`repo_served_stale`) and
//! one for the catalog (`catalog_served_stale`), with the reason and the age of the copy. The three document jobs (DOC, Passages, STET) pass these on from here.

use std::collections::HashSet;

use doc_contract::{Finding, FindingCode};
use doc_ports::Acquisition;
use serde_json::Value;

const REPOSITORY: &str = "repo_served_stale";
const CATALOG: &str = "catalog_served_stale";

/// One finding for each repository of `acquisition` that was served as an earlier copy because its refresh failed (the words and the fields of
/// [`Acquisition::findings`]: the repository, why the refresh failed, the age of the copy).
pub fn repositories(acquisition: &Acquisition) -> Vec<Value> {
    acquisition.findings().iter().filter(|f| f.code == FindingCode::RepoServedStale).filter_map(|f| serde_json::to_value(f).ok()).collect()
}

/// The catalog's own finding that it was an earlier copy, out of what the catalog read reported (`doc_app::App::catalog_rows_for_document`).
pub fn catalog(findings: &[Finding]) -> Vec<Value> {
    findings.iter().filter(|f| f.code == FindingCode::CatalogServedStale).filter_map(|f| serde_json::to_value(f).ok()).collect()
}

/// Each of these things is said once in a findings list: a repository once, however many steps of the job met its copy, and each sentence about the catalog once (the
/// age in it differs by seconds from one step to the next, so the digits are not compared). The first one stays where it is; every other finding is left alone.
pub fn said_once(findings: &mut Vec<Value>) {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    findings.retain(|f| match f["code"].as_str() {
        Some(REPOSITORY) => seen.insert((REPOSITORY.to_string(), f["repo"].as_str().unwrap_or_default().to_string())),
        Some(CATALOG) => seen.insert((CATALOG.to_string(), f["detail"].as_str().unwrap_or_default().chars().filter(|c| !c.is_ascii_digit()).collect())),
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use doc_lookup::reader::MemRepo;
    use doc_ports::{Acquired, Freshness};
    use serde_json::json;
    use std::sync::Arc;

    fn acquired(segment: &str, freshness: Freshness) -> Acquired {
        let stale = freshness == Freshness::Stale;
        Acquired { url: format!("https://content.example.org/o/{segment}"), segment: segment.into(), reader: Arc::new(MemRepo::new()), freshness, age_secs: if stale { 86_400 } else { 0 }, refresh_error: stale.then(|| "clone exceeded 180 s and was killed".to_string()), root: None }
    }

    #[test]
    fn only_a_repository_served_as_an_earlier_copy_is_a_finding() {
        let acquisition = Acquisition { acquired: vec![acquired("en_ulb", Freshness::Fetched), acquired("en_tn", Freshness::Stale), acquired("en_tq", Freshness::Cached)], failed: Vec::new() };
        let found = repositories(&acquisition);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0]["code"].as_str(), found[0]["severity"].as_str(), found[0]["repo"].as_str()), (Some("repo_served_stale"), Some("warning"), Some("https://content.example.org/o/en_tn")));
        let detail = found[0]["detail"].as_str().unwrap();
        assert!(detail.contains("clone exceeded 180 s and was killed") && detail.contains("86400"), "{detail}");
    }

    #[test]
    fn each_repository_and_each_sentence_about_the_catalog_is_said_once() {
        let repo = |url: &str, age: u32| json!({"code": "repo_served_stale", "severity": "warning", "repo": url, "detail": format!("refresh failed (x); the copy from {age} s ago was served")});
        let cat = |age: u32| json!({"code": "catalog_served_stale", "severity": "warning", "detail": format!("the data API could not be reached; the catalog from {age} s ago was served")});
        let other = json!({"code": "catalog_served_stale", "severity": "warning", "detail": "the data API did not answer 7 of the wanted augmented repositories"});
        let kept = json!({"code": "verse_missing", "severity": "warning", "lang": "en"});
        let mut list = vec![cat(7200), repo("a", 10), kept.clone(), other.clone(), repo("b", 10), repo("a", 12), cat(7203), kept.clone(), other.clone()];
        said_once(&mut list);
        assert_eq!(list, vec![cat(7200), repo("a", 10), kept.clone(), other, repo("b", 10), kept]);
    }
}
