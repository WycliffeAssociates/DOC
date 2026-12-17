//! Review mode (a spike, `docs/REVIEW-MODE.md`): the machine-drafted words of one language, served to a review session only.
//!
//! The platform's approval switch (`DOC_L10N_APPROVAL`) is global and stays as it is: these routes do not read it and do not change what any other route serves. They are
//! mounted only when the setting `DOC_REVIEW_MODE=on` is present (default off: no route exists, every other answer is byte for byte what it was), and each request is
//! answered only when the host of the page that asks is on the list `DOC_REVIEW_HOSTS` (comma separated host names, no port). The page's host is read from `Origin` (a browser
//! sends it on a call from the page to this API) and, when there is none, from `Host`. On any other host the answer is `404` with an empty body, the answer of a route
//! that does not exist. Nothing is stored and nothing is logged about a reviewer.
//!
//! | route | what |
//! |---|---|
//! | `GET /l10n/review/status` | `{"review":"on"}` when review mode is on for this host; else `404` |
//! | `GET /l10n/review/words/{lang}` | `{"language", "words": [{"id", "kind": "web" or "document", "english", "draft"}]}`: every message of `lang` that exists only as a machine draft and could be read now (its English has not changed since) |

use std::sync::{Arc, OnceLock};

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use doc_l10n::{Approval, Store, WebStore};

/// The setting that turns review mode on: `on` (any case); anything else, or nothing, is off.
pub const MODE_ENV: &str = "DOC_REVIEW_MODE";
/// The host names review mode is allowed on, comma separated, without a port (for example `doc-dev.walink.org`, or `localhost,127.0.0.1` on a development machine).
pub const HOSTS_ENV: &str = "DOC_REVIEW_HOSTS";

/// The longest language tag read (as the web catalog route).
const MAX_TAG: usize = 35;

/// Whether review mode is on and for which hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewGate {
    on: bool,
    hosts: Vec<String>,
}

impl ReviewGate {
    pub fn new(on: bool, hosts: &str) -> ReviewGate {
        let hosts = hosts.split(',').map(|h| h.trim().to_ascii_lowercase()).filter(|h| !h.is_empty()).collect();
        ReviewGate { on, hosts }
    }

    /// The gate of the environment: off unless `DOC_REVIEW_MODE` is `on`; no host is allowed unless `DOC_REVIEW_HOSTS` lists it.
    pub fn from_env() -> ReviewGate {
        let on = std::env::var(MODE_ENV).map(|v| v.trim().eq_ignore_ascii_case("on")).unwrap_or(false);
        let hosts = std::env::var(HOSTS_ENV).unwrap_or_default();
        ReviewGate::new(on, &hosts)
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Whether a request that carries these headers comes from a page on an allowed host.
    pub fn allows(&self, headers: &HeaderMap) -> bool {
        if !self.on {
            return false;
        }
        let raw = headers.get(header::ORIGIN).or_else(|| headers.get(header::HOST)).and_then(|v| v.to_str().ok());
        raw.and_then(host_name).is_some_and(|h| self.hosts.contains(&h))
    }
}

/// The host name of an `Origin` (`http://localhost:8001`) or `Host` (`localhost:5005`) value, lower case, without scheme, user, port or path.
pub fn host_name(raw: &str) -> Option<String> {
    let rest = raw.trim().rsplit("://").next()?;
    let authority = rest.split('/').next()?;
    let authority = authority.rsplit('@').next()?;
    let host = match authority.strip_prefix('[') {
        Some(inner) => inner.split(']').next()?,
        None => authority.split(':').next()?,
    };
    let host = host.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn not_found() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

struct Stores {
    web: WebStore,
    labels: Store,
}

static STORES: OnceLock<Stores> = OnceLock::new();

/// The catalogs read with drafts on, for review only: built the first time a review session asks, never consulted by any other route.
fn stores() -> &'static Stores {
    STORES.get_or_init(|| Stores { web: WebStore::new(Approval::Draft), labels: doc_l10n::shipped_store(Approval::Draft) })
}

/// The words of `lang` that exist only as a draft, web page words first, then the words of documents, each group in the catalog's id order.
pub fn draft_words(lang: &str) -> Vec<serde_json::Value> {
    let s = stores();
    let mut out = Vec::new();
    for (kind, store) in [("web", s.web.store()), ("document", &s.labels)] {
        for id in store.english().ids() {
            if let Some((entry, true)) = store.readable_kind(lang, id) {
                let english = store.english().get(id).map(|e| e.message.source().to_string()).unwrap_or_default();
                out.push(serde_json::json!({ "id": id, "kind": kind, "english": english, "draft": entry.message.source() }));
            }
        }
    }
    out
}

fn clean_tag(raw: &str) -> Option<String> {
    let tag = raw.replace('_', "-");
    (!tag.is_empty() && tag.len() <= MAX_TAG && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(tag)
}

fn json(body: &serde_json::Value) -> Response {
    let mut out = (StatusCode::OK, [(header::CONTENT_TYPE, "application/json")], body.to_string()).into_response();
    out.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    out
}

async fn status(State(gate): State<Arc<ReviewGate>>, headers: HeaderMap) -> Response {
    if gate.allows(&headers) {
        json(&serde_json::json!({ "review": "on" }))
    } else {
        not_found()
    }
}

async fn words(State(gate): State<Arc<ReviewGate>>, Path(lang): Path<String>, headers: HeaderMap) -> Response {
    if !gate.allows(&headers) {
        return not_found();
    }
    let Some(tag) = clean_tag(&lang) else { return not_found() };
    json(&serde_json::json!({ "language": tag, "words": draft_words(&tag) }))
}

/// The routes for a gate. With the gate off there are none (an empty router): the process answers exactly as it did without this module.
pub fn review_routes(gate: ReviewGate) -> Router {
    if !gate.is_on() {
        return Router::new();
    }
    Router::new().route("/l10n/review/status", get(status)).route("/l10n/review/words/{lang}", get(words)).with_state(Arc::new(gate))
}

/// The routes of this process, from `DOC_REVIEW_MODE` and `DOC_REVIEW_HOSTS`.
pub fn review_routes_from_env() -> Router {
    review_routes(ReviewGate::from_env())
}
