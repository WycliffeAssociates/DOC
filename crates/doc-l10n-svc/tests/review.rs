//! Review mode routes: the gate (on by default, refused on the deny list, off with DOC_REVIEW_MODE=off), the words served, and that the routes that exist today answer byte for byte as before.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use doc_l10n::{Approval, WebStore};
use doc_l10n_svc::review::{host_name, review_routes, ReviewGate, DEFAULT_DENY_HOSTS};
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
    // the opaque origin has no host; a fully qualified name is the same host
    assert_eq!(host_name("null"), None);
    assert_eq!(host_name("https://doc.bibleineverylanguage.org./x").as_deref(), Some("doc.bibleineverylanguage.org"));
}

#[test]
fn the_gate_of_the_settings_is_on_by_default_and_off_only_with_off() {
    // changed from "off unless on": the default is now on, refused on the production host
    for mode in [None, Some(""), Some("on"), Some("ON"), Some("anything")] {
        assert!(ReviewGate::from_values(mode, None).is_on(), "{mode:?} is on");
    }
    for mode in [Some("off"), Some(" OFF "), Some("Off")] {
        assert!(!ReviewGate::from_values(mode, None).is_on(), "{mode:?} is off");
    }
    assert_eq!(DEFAULT_DENY_HOSTS, "doc.bibleineverylanguage.org");
    // an unset or blank deny list is the default, never an empty list
    assert_eq!(ReviewGate::from_values(None, None), ReviewGate::new(true, DEFAULT_DENY_HOSTS));
    assert_eq!(ReviewGate::from_values(None, Some("  ")), ReviewGate::new(true, DEFAULT_DENY_HOSTS));
    assert_ne!(ReviewGate::from_values(None, Some("a.example")), ReviewGate::new(true, DEFAULT_DENY_HOSTS));
}

#[tokio::test]
async fn with_review_off_the_existing_routes_answer_byte_for_byte_as_without_the_module_and_the_review_routes_do_not_exist() {
    let plain = serve(required_routes()).await;
    // DOC_REVIEW_MODE=off: no review route on any host, whatever the deny list holds
    let with_module = serve(required_routes().merge(review_routes(ReviewGate::new(false, DEFAULT_DENY_HOSTS)))).await;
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
        for origin in ["http://localhost:8001", "http://127.0.0.1:8001", "https://doc-dev.walink.org", "https://doc.bibleineverylanguage.org.example.net"] {
            let r = get(&with_module, path, Some(origin)).await;
            assert_eq!(r.status(), 404, "{path} from {origin}: no route when review mode is off");
            assert!(r.bytes().await.unwrap().is_empty());
        }
        assert_eq!(get(&with_module, path, None).await.status(), 404, "{path}: off without an origin too");
    }
}

/// A request with chosen `Origin` and `Host` headers (reqwest sets `Host` from the URL, so a request to the loopback address is sent as `127.0.0.1:port` unless it is replaced).
async fn get_with(base: &str, path: &str, origin: Option<&str>, host: Option<&str>) -> reqwest::Response {
    let mut request = reqwest::Client::new().get(format!("{base}{path}"));
    if let Some(o) = origin {
        request = request.header("Origin", o);
    }
    if let Some(h) = host {
        request = request.header("Host", h);
    }
    request.send().await.unwrap()
}

#[tokio::test]
async fn review_mode_answers_by_default_on_localhost_with_the_default_settings() {
    // the gate of unset settings: on, production refused
    let base = serve(review_routes(ReviewGate::from_values(None, None))).await;
    for origin in ["http://localhost:8001", "http://127.0.0.1:8001", "https://doc-dev.walink.org", "https://anything.example"] {
        let status: Value = get(&base, "/l10n/review/status", Some(origin)).await.json().await.unwrap();
        assert_eq!(status["review"], "on", "{origin}");
    }
    // no Origin: the Host is this server's own address (127.0.0.1:port), which is not refused
    assert_eq!(get(&base, "/l10n/review/status", None).await.status(), 200);
    let words: Value = get(&base, "/l10n/review/words/fr", Some("http://localhost:8001")).await.json().await.unwrap();
    assert!(words["words"].as_array().unwrap().len() > 300);
}

#[tokio::test]
async fn the_api_refuses_a_deny_listed_host_by_itself_with_the_gateway_bypassed_and_a_look_alike_is_not_refused() {
    // no gateway here: this router is the api's own gate
    let base = serve(review_routes(ReviewGate::from_values(None, None))).await;
    let production = "doc.bibleineverylanguage.org";
    for path in ["/l10n/review/status", "/l10n/review/words/fr"] {
        for origin in [
            "https://doc.bibleineverylanguage.org",
            "https://DOC.BibleInEveryLanguage.org",
            "https://doc.bibleineverylanguage.org:8443",
            "https://doc.bibleineverylanguage.org.",
            "http://user@doc.bibleineverylanguage.org",
        ] {
            let r = get(&base, path, Some(origin)).await;
            assert_eq!(r.status(), 404, "{path} from {origin}");
            assert!(r.bytes().await.unwrap().is_empty(), "{path} from {origin}: nothing is sent");
        }
        // no Origin (a same-site GET): the Host names production
        for host in [production, "DOC.bibleineverylanguage.org:443", "doc.bibleineverylanguage.org."] {
            let r = get_with(&base, path, None, Some(host)).await;
            assert_eq!(r.status(), 404, "{path} with Host {host}");
            assert!(r.bytes().await.unwrap().is_empty(), "{path} with Host {host}: nothing is sent");
        }
        // an allowed-looking Origin does not hide a Host that names production
        assert_eq!(get_with(&base, path, Some("http://localhost:8001"), Some(production)).await.status(), 404, "{path}: Host production, Origin localhost");
        // and an Origin of production is refused whatever the Host says
        assert_eq!(get_with(&base, path, Some("https://doc.bibleineverylanguage.org"), Some("localhost:5005")).await.status(), 404, "{path}: Origin production, Host localhost");
        // look-alikes are not refused: a longer name, a name that only starts with it, a name that only ends with it, a sibling
        for origin in [
            "https://doc.bibleineverylanguage.org.example.net",
            "https://doc.bibleineverylanguage.org.attacker.net",
            "https://not-doc.bibleineverylanguage.org",
            "https://xdoc.bibleineverylanguage.org",
            "https://bibleineverylanguage.org",
            "https://stet.bibleineverylanguage.org",
            "https://doc-dev.walink.org",
        ] {
            assert_eq!(get(&base, path, Some(origin)).await.status(), 200, "{path} from {origin}");
        }
        for host in ["doc.bibleineverylanguage.org.example.net", "doc.bibleineverylanguage.org.example.net:8001"] {
            assert_eq!(get_with(&base, path, None, Some(host)).await.status(), 200, "{path} with Host {host}");
        }
        // no readable host: an unreadable Origin and no Host that can be read
        assert_eq!(get_with(&base, path, Some("null"), Some("")).await.status(), 404, "{path}: Origin null and an empty Host");
    }
    // `null` as the Origin falls back to the Host, which is readable here
    assert_eq!(get(&base, "/l10n/review/status", Some("null")).await.status(), 200);
    assert_eq!(get_with(&base, "/l10n/review/status", Some("null"), Some(production)).await.status(), 404);
    // X-Forwarded-Host is not read: a client cannot name a host with it, in either direction
    let client = reqwest::Client::new();
    let r = client.get(format!("{base}/l10n/review/status")).header("X-Forwarded-Host", production).send().await.unwrap();
    assert_eq!(r.status(), 200, "X-Forwarded-Host naming production changes nothing");
    let r = client.get(format!("{base}/l10n/review/status")).header("Origin", "https://doc.bibleineverylanguage.org").header("X-Forwarded-Host", "localhost").send().await.unwrap();
    assert_eq!(r.status(), 404, "X-Forwarded-Host naming localhost does not rescue production");
    // an allowed host with a bad tag is a not found too
    assert_eq!(get(&base, "/l10n/review/words/fr%2F..", Some("http://localhost:8001")).await.status(), 404);
}

#[tokio::test]
async fn a_second_production_name_is_refused_when_the_deny_list_names_it_and_a_blank_list_is_the_default() {
    let base = serve(review_routes(ReviewGate::from_values(None, Some("doc.bibleineverylanguage.org, Other.Example.org")))).await;
    for origin in ["https://doc.bibleineverylanguage.org", "https://other.example.org", "https://OTHER.example.org:9"] {
        assert_eq!(get(&base, "/l10n/review/status", Some(origin)).await.status(), 404, "{origin}");
    }
    assert_eq!(get(&base, "/l10n/review/status", Some("https://other.example.org.net")).await.status(), 200);
    let blank = serve(review_routes(ReviewGate::from_values(None, Some("")))).await;
    assert_eq!(get(&blank, "/l10n/review/status", Some("https://doc.bibleineverylanguage.org")).await.status(), 404);
    assert_eq!(get(&blank, "/l10n/review/status", Some("http://localhost:8001")).await.status(), 200);
}

#[tokio::test]
async fn the_words_of_a_language_are_its_drafts_and_the_global_switch_stays_required() {
    // one server: the ordinary routes under `required` and the review routes
    let router = required_routes().merge(review_routes(ReviewGate::new(true, DEFAULT_DENY_HOSTS)));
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
    // each word says which text it is: the hash of its English and of its draft, 8 hex digits, the catalog's own hash (the first 8 hex digits of the SHA-256 of the text)
    assert_eq!(doc_l10n::source_hash(""), "e3b0c442", "the hash is the start of the SHA-256");
    for w in list {
        let id = w["id"].as_str().unwrap();
        for (text, hash) in [("english", "english_hash"), ("draft", "draft_hash")] {
            let sent = w[hash].as_str().unwrap_or_else(|| panic!("{id} has no {hash}"));
            assert!(sent.len() == 8 && sent.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)), "{id} {hash}: {sent}");
            assert_eq!(sent, doc_l10n::source_hash(w[text].as_str().unwrap()), "{id}: {hash} is the hash of {text}");
        }
    }
    // the separator's English is a comma and a space: its hash is of the text with its space
    let separator = list.iter().find(|w| w["id"] == "common_list_separator").expect("fr drafts the list separator");
    assert_eq!(separator["english"], ", ");
    assert_eq!(separator["english_hash"], "0a07f659", "the SHA-256 of a comma and a space starts with 0a07f659");
    // the ordinary route of the same process still serves no draft: the switch is not touched
    let ordinary: Value = get(&base, "/l10n/web/catalog/fr", None).await.json().await.unwrap();
    assert_eq!(ordinary["approval"], "required");
    assert!(ordinary["messages"].as_object().unwrap().is_empty());
    // a language with no drafts has no words
    let none: Value = get(&base, "/l10n/review/words/xx", Some("http://localhost:8001")).await.json().await.unwrap();
    assert!(none["words"].as_array().unwrap().is_empty());
}
