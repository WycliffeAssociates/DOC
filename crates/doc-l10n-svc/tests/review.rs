//! Review mode routes (a spike): the gate (off by default, allowed hosts only), the words served, and that the routes that exist today answer byte for byte as before.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use doc_l10n::{Approval, WebStore};
use doc_l10n_svc::review::{host_name, review_routes, ReviewGate};
use serde_json::Value;

async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    format!("http://{addr}")
}

fn required_routes() -> Router {
    doc_l10n_svc::routes(Arc::new(WebStore::new(Approval::Required)))
}

async fn get(base: &str, path: &str, origin: Option<&str>) -> reqwest::Response {
    let mut request = reqwest::Client::new().get(format!("{base}{path}"));
    if let Some(o) = origin {
        request = request.header("Origin", o);
    }
    request.send().await.unwrap()
}

#[test]
fn the_host_of_an_origin_or_a_host_header() {
    assert_eq!(host_name("http://localhost:8001").as_deref(), Some("localhost"));
    assert_eq!(host_name("https://Doc-Dev.Walink.org").as_deref(), Some("doc-dev.walink.org"));
    assert_eq!(host_name("127.0.0.1:5005").as_deref(), Some("127.0.0.1"));
    assert_eq!(host_name("http://[::1]:8001").as_deref(), Some("::1"));
    assert_eq!(host_name("https://evil.example@doc-dev.walink.org.attacker.net/x").as_deref(), Some("doc-dev.walink.org.attacker.net"));
    assert_eq!(host_name(""), None);
}

#[tokio::test]
async fn with_review_off_the_existing_routes_answer_byte_for_byte_as_without_the_module_and_the_review_routes_do_not_exist() {
    let plain = serve(required_routes()).await;
    // the gate is off even though a host is listed: off is the default and the host list alone turns nothing on
    let with_module = serve(required_routes().merge(review_routes(ReviewGate::new(false, "localhost,doc-dev.walink.org")))).await;
    for path in ["/l10n/web/languages", "/l10n/web/catalog/fr", "/l10n/web/catalog/fr?related=1", "/l10n/web/catalog/en", "/l10n/web/catalog/!!", "/no/such/route"] {
        let (a, b) = (get(&plain, path, None).await, get(&with_module, path, None).await);
        assert_eq!(a.status(), b.status(), "{path}");
        let without_date = |r: &reqwest::Response| {
            let mut h = r.headers().clone();
            h.remove("date"); // the server stamps the second it answers in
            h
        };
        assert_eq!(without_date(&a), without_date(&b), "{path}: headers");
        assert_eq!(a.bytes().await.unwrap(), b.bytes().await.unwrap(), "{path}: body");
    }
    for path in ["/l10n/review/status", "/l10n/review/words/fr"] {
        let r = get(&with_module, path, Some("http://localhost:8001")).await;
        assert_eq!(r.status(), 404, "{path}: no route when review mode is off");
        assert!(r.bytes().await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn review_mode_answers_only_for_an_allowed_host_and_a_not_allowed_host_gets_the_answer_of_a_route_that_does_not_exist() {
    let base = serve(review_routes(ReviewGate::new(true, "doc-dev.walink.org, localhost"))).await;
    for path in ["/l10n/review/status", "/l10n/review/words/fr"] {
        for origin in ["https://doc.bibleineverylanguage.org", "http://127.0.0.1:8001", "http://doc-dev.walink.org.attacker.net", "null"] {
            let r = get(&base, path, Some(origin)).await;
            assert_eq!(r.status(), 404, "{path} from {origin}");
            assert!(r.bytes().await.unwrap().is_empty(), "{path} from {origin}: nothing is sent");
        }
        // no Origin: the Host header is this server's own address (127.0.0.1:port), which is not on the list
        assert_eq!(get(&base, path, None).await.status(), 404, "{path} without an origin");
    }
    for origin in ["https://doc-dev.walink.org", "http://localhost:8001"] {
        let status: Value = get(&base, "/l10n/review/status", Some(origin)).await.json().await.unwrap();
        assert_eq!(status["review"], "on");
    }
    // an allowed host with a bad tag is a not found too
    assert_eq!(get(&base, "/l10n/review/words/fr%2F..", Some("http://localhost:8001")).await.status(), 404);
}

#[tokio::test]
async fn the_words_of_a_language_are_its_drafts_and_the_global_switch_stays_required() {
    // one server: the ordinary routes under `required` and the review routes
    let router = required_routes().merge(review_routes(ReviewGate::new(true, "localhost")));
    let base = serve(router).await;
    let words: Value = get(&base, "/l10n/review/words/fr", Some("http://localhost:8001")).await.json().await.unwrap();
    let list = words["words"].as_array().unwrap();
    assert!(list.len() > 300, "fr has its drafts: {}", list.len());
    let ids: BTreeSet<&str> = list.iter().map(|w| w["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), list.len(), "one entry per message");
    let kinds: BTreeSet<&str> = list.iter().map(|w| w["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, BTreeSet::from(["web", "document"]));
    for w in list {
        assert!(!w["english"].as_str().unwrap().is_empty() && !w["draft"].as_str().unwrap().is_empty());
        let id = w["id"].as_str().unwrap();
        for code in ["ayt", "tbi", "nav", "blv", "bpb", "f10", "cuv"] {
            assert_ne!(id, format!("doc_resource_name_{code}"), "the Bible version names are not drafted");
        }
    }
    // the ordinary route of the same process still serves no draft: the switch is not touched
    let ordinary: Value = get(&base, "/l10n/web/catalog/fr", None).await.json().await.unwrap();
    assert_eq!(ordinary["approval"], "required");
    assert!(ordinary["messages"].as_object().unwrap().is_empty());
    // a language with no drafts has no words
    let none: Value = get(&base, "/l10n/review/words/xx", Some("http://localhost:8001")).await.json().await.unwrap();
    assert!(none["words"].as_array().unwrap().is_empty());
}
