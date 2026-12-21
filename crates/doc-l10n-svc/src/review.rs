//! Review mode (`docs/REVIEW-MODE.md`): the machine-drafted words of one language, served to a review session only.
//!
//! The platform's approval switch (`DOC_L10N_APPROVAL`) is global and stays as it is: these routes do not read it and do not change what any other route serves. Review mode is on
//! unless the setting `DOC_REVIEW_MODE=off` says otherwise (off: no route exists, every other answer is byte for byte what it was), and each request is refused when the host of the
//! page that asks is on the deny list `DOC_REVIEW_DENY_HOSTS` (comma separated host names, no port; default `doc.bibleineverylanguage.org`), or when no host can be read. The page's
//! host is read from `Origin` (a browser sends it on a call from the page to this API) and, when there is none that can be read, from `Host`; when both are present and either one is
//! on the deny list the request is refused. `X-Forwarded-Host` is not read: a client can send it. A refused request gets `404` with an empty body, the answer of a route that does
//! not exist. Nothing is stored and nothing is logged about a reviewer.
//!
//! | route | what |
//! |---|---|
//! | `GET /l10n/review/status` | `{"review":"on"}` when review mode is on for this host; else `404` |
//! | `GET /l10n/review/words/{lang}` | `{"language", "words": [{"id", "kind": "web" or "document", "english", "draft", "english_hash", "draft_hash"}]}`: every message of `lang` that exists only as a machine draft and could be read now (its English has not changed since). The two hashes are [`doc_l10n::source_hash`] of the two texts (8 hex digits): the review page keeps them with a reviewer's answer, so that an answer is not read later as an answer to another text of the same id |

use std::sync::{Arc, OnceLock};

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use doc_l10n::{Approval, Store, WebStore};

/// The setting that turns review mode off: `off` (any case) is off; anything else, or nothing, is on.
pub const MODE_ENV: &str = "DOC_REVIEW_MODE";
/// The host names review mode is refused on, comma separated, without a port. Unset or blank means [`DEFAULT_DENY_HOSTS`].
pub const DENY_HOSTS_ENV: &str = "DOC_REVIEW_DENY_HOSTS";
/// The production site, which serves DOC, STET and Passages as paths on one host.
pub const DEFAULT_DENY_HOSTS: &str = "doc.bibleineverylanguage.org";

/// The longest language tag read (as the web catalog route).
const MAX_TAG: usize = 35;

/// Whether review mode is on and for which hosts it is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewGate {
    on: bool,
    deny: Vec<String>,
}

impl ReviewGate {
    pub fn new(on: bool, deny_hosts: &str) -> ReviewGate {
        let deny = deny_hosts.split(',').filter_map(host_name).collect();
        ReviewGate { on, deny }
    }

    /// The gate of the environment: on unless `DOC_REVIEW_MODE` is `off`; refused on the hosts of `DOC_REVIEW_DENY_HOSTS`, or on the production host when it is unset or blank.
    pub fn from_env() -> ReviewGate {
        ReviewGate::from_values(std::env::var(MODE_ENV).ok().as_deref(), std::env::var(DENY_HOSTS_ENV).ok().as_deref())
    }

    /// The gate of the two setting values (`None` is a setting that is not set).
    pub fn from_values(mode: Option<&str>, deny_hosts: Option<&str>) -> ReviewGate {
        let off = mode.is_some_and(|v| v.trim().eq_ignore_ascii_case("off"));
        let deny = deny_hosts.filter(|d| !d.trim().is_empty()).unwrap_or(DEFAULT_DENY_HOSTS);
        ReviewGate::new(!off, deny)
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Whether a request that carries these headers comes from a page on a host that is not refused. `Origin` is read first and `Host` when `Origin` has no readable host (it is
    /// absent or `null`); a host that is neither readable nor on the deny list is still refused, and so is a request whose `Origin` or `Host` is on the deny list.
    pub fn allows(&self, headers: &HeaderMap) -> bool {
        if !self.on {
            return false;
        }
        let read = |name| headers.get(name).and_then(|v| v.to_str().ok()).and_then(host_name);
        let (origin, host) = (read(header::ORIGIN), read(header::HOST));
        if origin.is_none() && host.is_none() {
            return false;
        }
        ![origin, host].iter().flatten().any(|h| self.deny.contains(h))
    }
}

/// The host name of an `Origin` (`http://localhost:8001`) or `Host` (`localhost:5005`) value, lower case, without scheme, user, port, path or the final dot of a fully qualified
/// name (`doc.bibleineverylanguage.org.` is the same host). The opaque origin `null` has no host.
pub fn host_name(raw: &str) -> Option<String> {
    let rest = raw.trim().rsplit("://").next()?;
    let authority = rest.split('/').next()?;
    let authority = authority.rsplit('@').next()?;
    let host = match authority.strip_prefix('[') {
        Some(inner) => inner.split(']').next()?,
        None => authority.split(':').next()?,
    };
    let host = host.to_ascii_lowercase();
    let host = host.strip_suffix('.').unwrap_or(&host);
    (!host.is_empty() && host != "null").then(|| host.to_string())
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

/// The words of `lang` that exist only as a draft, web page words first, then the words of documents, each group in the catalog's id order. Each word carries the hash of its English
/// and of its draft ([`doc_l10n::source_hash`], the hash the catalog's states files and `ci/approve_labels.py` use).
pub fn draft_words(lang: &str) -> Vec<serde_json::Value> {
    let s = stores();
    let mut out = Vec::new();
    for (kind, store) in [("web", s.web.store()), ("document", &s.labels)] {
        for id in store.english().ids() {
            if let Some((entry, true)) = store.readable_kind(lang, id) {
                let english = store.english().get(id).map(|e| e.message.source().to_string()).unwrap_or_default();
                let draft = entry.message.source();
                out.push(serde_json::json!({ "id": id, "kind": kind, "english": english, "draft": draft, "english_hash": doc_l10n::source_hash(&english), "draft_hash": doc_l10n::source_hash(draft) }));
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

/// The routes of this process, from `DOC_REVIEW_MODE` and `DOC_REVIEW_DENY_HOSTS`.
pub fn review_routes_from_env() -> Router {
    review_routes(ReviewGate::from_env())
}
