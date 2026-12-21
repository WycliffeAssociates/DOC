#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! One contract, two stores: the same scenarios run against the in-memory store and against Redis.
//! What the memory store passes here is what its single-process mode can promise; what only Redis can
//! show (a second process, a SIGKILL, a restart) is in `faults.rs`.

mod support;
use std::time::Duration;

use doc_jobs::mem_store::MemStore;
use doc_jobs::model::{JobFailure, FAILURE, PENDING, SUCCESS};
use doc_jobs::redis_store::RedisStore;
use doc_jobs::store::{JobStore, NewJob};
use support::*;

const TTL: Duration = Duration::from_secs(60);

fn job(id: &str, dedup: &str) -> NewJob {
    NewJob { task_id: id.into(), dedup_key: dedup.into(), kind: "docx".into(), payload: "{}".into(), request_id: "req-test".into() }
}

async fn contract<S: JobStore>(s: &S, label: &str) {
    // enqueue, coalesce, claim
    let a = s.enqueue(job("t1", "k1"), TTL).await.unwrap();
    let b = s.enqueue(job("t2", "k1"), TTL).await.unwrap();
    assert_eq!((a.task_id.as_str(), a.coalesced, b.task_id.as_str(), b.coalesced), ("t1", false, "t1", true), "{label}: coalesce onto the in-flight job");
    assert_eq!(s.status("t1").await.unwrap().unwrap().state, PENDING);
    assert!(s.status("nope").await.unwrap().is_none());
    let c1 = s.next("w", 1, Duration::from_millis(200), Duration::from_millis(300)).await.unwrap().expect("claimed");
    assert_eq!((c1.task_id.as_str(), c1.attempt), ("t1", 1), "{label}");
    assert!(s.next("w", 2, Duration::from_millis(100), TTL).await.unwrap().is_none(), "{label}: nothing else queued");

    // progress is ordered state; the lease holder may write, a stranger may not
    assert!(s.set_progress(&c1.lease, "Locating assets").await.unwrap());
    assert_eq!(s.status("t1").await.unwrap().unwrap().state, "Locating assets");
    let mut stranger = c1.lease.clone();
    stranger.owner = "someone-else#9".into();
    assert!(!s.set_progress(&stranger, "evil").await.unwrap(), "{label}: fencing on progress");
    assert!(!s.complete(&stranger, "evil", TTL).await.unwrap(), "{label}: fencing on complete");

    // the lease lapses (worker died): the job is taken back and a second claim gets attempt 2; the first
    // owner is fenced out of every later write
    tokio::time::sleep(Duration::from_millis(500)).await;
    let n = s.reap_stalled("other", &[], Duration::from_millis(100), 10).await.unwrap();
    // redis' heartbeat may re-take a lapsed lease nobody else claimed (that is a feature); only in that
    // case nothing is re-queued
    if n == 0 {
        assert!(s.heartbeat(&c1.lease, TTL).await.unwrap());
        assert!(s.complete(&c1.lease, "k1-result", TTL).await.unwrap());
    } else {
        assert_eq!(n, 1, "{label}");
        let c2 = s.next("w2", 3, Duration::from_millis(500), TTL).await.unwrap().expect("re-claimed");
        assert_eq!(c2.attempt, 2, "{label}");
        assert!(!s.complete(&c1.lease, "stale", TTL).await.unwrap(), "{label}: the first owner is fenced");
        assert!(!s.heartbeat(&c1.lease, TTL).await.unwrap(), "{label}: and its heartbeat says so");
        assert!(s.complete(&c2.lease, "k1-result", TTL).await.unwrap());
    }
    let v = s.status("t1").await.unwrap().unwrap();
    assert_eq!((v.state.as_str(), v.result.as_deref()), (SUCCESS, Some("k1-result")), "{label}");
    assert_eq!(v.body(), serde_json::json!({"state": "SUCCESS", "result": "k1-result"}), "{label}: legacy body");

    // completion frees the in-flight claim: the same key is a new job
    let again = s.enqueue(job("t3", "k1"), TTL).await.unwrap();
    assert_eq!((again.task_id.as_str(), again.coalesced), ("t3", false), "{label}");
    let c3 = s.next("w", 4, Duration::from_millis(300), TTL).await.unwrap().unwrap();

    // transient failure: parked, then promoted after its delay, attempt counted
    let last = JobFailure { code: "repo_unavailable".into(), message: "x".into(), retryable: true };
    assert!(s.retry_later(&c3.lease, Duration::from_millis(400), &last).await.unwrap());
    let v = s.status("t3").await.unwrap().unwrap();
    assert!(v.retrying, "{label}");
    assert_eq!(s.promote_due(10).await.unwrap(), 0, "{label}: not due yet");
    assert!(s.next("w", 5, Duration::from_millis(100), TTL).await.unwrap().is_none());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(s.promote_due(10).await.unwrap(), 1, "{label}");
    let c4 = s.next("w", 6, Duration::from_millis(500), TTL).await.unwrap().unwrap();
    assert_eq!(c4.attempt, 2, "{label}");

    // release (graceful shutdown) does not count the attempt
    assert!(s.release(&c4.lease).await.unwrap());
    let c5 = s.next("w", 7, Duration::from_millis(500), TTL).await.unwrap().unwrap();
    assert_eq!(c5.attempt, 2, "{label}: released, not counted");

    // permanent failure: legacy FAILURE state, extended result
    let f = JobFailure { code: "resource_not_found".into(), message: "m".into(), retryable: false };
    assert!(s.fail(&c5.lease, &f, TTL).await.unwrap());
    let v = s.status("t3").await.unwrap().unwrap();
    assert_eq!(v.state, FAILURE);
    assert_eq!(v.body(), serde_json::json!({"state": "FAILURE", "result": {"code": "resource_not_found", "message": "m", "retryable": false}}), "{label}");
    let h = s.health().await.unwrap();
    assert_eq!((h.running, h.delayed), (0, 0), "{label}");
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_store_contract() {
    contract(&MemStore::new(), "memory").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn redis_store_contract() {
    let dir = TempDir::new("contract");
    let redis = Redis::start(&dir.path().join("redis"), false).await;
    let store = RedisStore::connect(&redis.url(), "c").await.unwrap();
    contract(&store, "redis").await;
}

/// A claim whose reply did not reach the worker: the store says the job is running and owned by the worker, and the worker does not run it, so it beats no heart for it. The
/// worker's own reaper takes it back once the lease has lapsed (it is the only worker of its lane: nobody else would). A job the worker says it is running is left alone, lapsed
/// lease or not: its own heartbeat takes the lease back.
async fn lost_claim<S: JobStore>(s: &S, label: &str) {
    s.enqueue(job("t1", "k1"), TTL).await.unwrap();
    // the claim ran in the store; the worker did not see the reply
    let lost = s.next("w", 1, Duration::from_millis(200), Duration::from_millis(300)).await.unwrap().expect("claimed");
    tokio::time::sleep(Duration::from_millis(500)).await; // the lease lapses
    assert_eq!(s.reap_stalled("w", &["t1".to_string()], Duration::from_millis(100), 10).await.unwrap(), 0, "{label}: a job this process is running is not taken from it");
    assert_eq!(s.status("t1").await.unwrap().unwrap().attempt, 1, "{label}: and it is still the first attempt");
    assert_eq!(s.reap_stalled("w", &[], Duration::from_millis(100), 10).await.unwrap(), 1, "{label}: the job the worker does not run comes back to the queue");
    let again = s.next("w", 2, Duration::from_millis(500), TTL).await.unwrap().expect("claimed again by the same worker");
    assert_eq!((again.task_id.as_str(), again.attempt), ("t1", 2), "{label}");
    assert!(!s.complete(&lost.lease, "stale", TTL).await.unwrap(), "{label}: the lost claim is fenced");
    assert!(s.complete(&again.lease, "k1-result", TTL).await.unwrap(), "{label}");
    assert_eq!(s.status("t1").await.unwrap().unwrap().state, SUCCESS, "{label}");
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_store_takes_back_a_claim_whose_reply_was_lost() {
    lost_claim(&MemStore::new(), "memory").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn redis_store_takes_back_a_claim_whose_reply_was_lost() {
    let dir = TempDir::new("lostclaim");
    let redis = Redis::start(&dir.path().join("redis"), false).await;
    let store = RedisStore::connect(&redis.url(), "lc").await.unwrap();
    lost_claim(&store, "redis").await;
}

/// The findings of one request (the notes about its email) are kept with the job and answered with its status; a job without any answers as it always did.
async fn request_findings<S: JobStore>(s: &S, label: &str) {
    s.enqueue(job("t1", "k1"), TTL).await.unwrap();
    let c = s.next("w", 1, Duration::from_millis(200), TTL).await.unwrap().expect("claimed");
    let mut stranger = c.lease.clone();
    stranger.owner = "someone-else#9".into();
    let notes = r#"[{"code":"email_not_sent","severity":"warning","message":"RCPT TO answered 550 <address> no such user"}]"#;
    assert!(!s.complete_with(&stranger, "evil", notes, TTL).await.unwrap(), "{label}: fencing");
    assert!(s.complete_with(&c.lease, "the-key", notes, TTL).await.unwrap(), "{label}");
    let v = s.status("t1").await.unwrap().unwrap();
    assert_eq!(v.body(), serde_json::json!({"state": "SUCCESS", "result": "the-key", "findings": [{"code": "email_not_sent", "severity": "warning", "message": "RCPT TO answered 550 <address> no such user"}]}), "{label}");
    // the next request for the same document is another job: nothing of the first one's is in its answer
    s.enqueue(job("t2", "k1"), TTL).await.unwrap();
    let c2 = s.next("w", 2, Duration::from_millis(200), TTL).await.unwrap().expect("claimed");
    assert!(s.complete(&c2.lease, "the-key", TTL).await.unwrap(), "{label}");
    assert_eq!(s.status("t2").await.unwrap().unwrap().body(), serde_json::json!({"state": "SUCCESS", "result": "the-key"}), "{label}");
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_store_keeps_the_findings_of_a_request_with_its_job() {
    request_findings(&MemStore::new(), "memory").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn redis_store_keeps_the_findings_of_a_request_with_its_job() {
    let dir = TempDir::new("reqfindings");
    let redis = Redis::start(&dir.path().join("redis"), false).await;
    let store = RedisStore::connect(&redis.url(), "rf").await.unwrap();
    request_findings(&store, "redis").await;
}

fn app_job(id: &str, kind: &str) -> NewJob {
    NewJob { task_id: id.into(), dedup_key: format!("{kind}:{id}"), kind: kind.into(), payload: "{}".into(), request_id: "req-test".into() }
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_store_claims_only_its_kinds() {
    let unrestricted = MemStore::new();
    unrestricted.enqueue(app_job("a0", "passages.docx"), TTL).await.unwrap();
    assert!(unrestricted.next("w", 0, Duration::from_millis(100), TTL).await.unwrap().is_none(), "unrestricted means DOC's kinds only");
    let s = MemStore::new().with_kinds(&["docx".to_string()]);
    s.enqueue(app_job("a1", "stet.docx"), TTL).await.unwrap();
    s.enqueue(job("d1", "kd"), TTL).await.unwrap();
    let c = s.next("w", 1, Duration::from_millis(200), TTL).await.unwrap().expect("the docx job");
    assert_eq!(c.task_id, "d1");
    assert!(s.next("w", 2, Duration::from_millis(100), TTL).await.unwrap().is_none(), "the stet job is not this worker's");
    assert_eq!(s.status("a1").await.unwrap().unwrap().state, PENDING, "and it stays queued");
}

/// Lanes: DOC's kinds on DOC's stream, each app kind on its own; a worker restricted to some kinds reads only those streams, so a worker of
/// the other group never sees (and so never has to hand back) a job that is not its own; retry, release, promotion, health and recovery follow the lane.
#[tokio::test(flavor = "multi_thread")]
async fn redis_lanes_keep_each_workers_kinds_apart() {
    let dir = TempDir::new("lanes");
    let redis = Redis::start(&dir.path().join("redis"), false).await;
    let kinds = |l: &[&str]| l.iter().map(|k| (*k).to_string()).collect::<Vec<_>>();
    let doc = RedisStore::connect(&redis.url(), "l").await.unwrap().with_kinds(&kinds(&["docx", "html"])).unwrap();
    let apps = RedisStore::connect(&redis.url(), "l").await.unwrap().with_kinds(&kinds(&["stet.docx", "passages.docx"])).unwrap();
    let everything = RedisStore::connect(&redis.url(), "l").await.unwrap();
    assert!(RedisStore::connect(&redis.url(), "l").await.unwrap().with_kinds(&kinds(&["stet.doc"])).is_err(), "a typo is an error, not a worker that serves nothing");

    // enqueue from a node that serves nothing in particular
    everything.enqueue(app_job("s1", "stet.docx"), TTL).await.unwrap();
    everything.enqueue(app_job("p1", "passages.docx"), TTL).await.unwrap();
    everything.enqueue(job("d1", "kd"), TTL).await.unwrap();
    assert_eq!(everything.health().await.unwrap().queued, 3, "health counts every lane");

    let d = doc.next("doc", 1, Duration::from_millis(300), TTL).await.unwrap().expect("the DOC worker gets the docx job");
    assert_eq!(d.task_id, "d1");
    assert!(doc.next("doc", 2, Duration::from_millis(200), TTL).await.unwrap().is_none(), "and nothing of the apps");
    let a1 = apps.next("apps", 1, Duration::from_millis(300), TTL).await.unwrap().expect("the apps worker gets an app job");
    let a2 = apps.next("apps", 2, Duration::from_millis(300), TTL).await.unwrap().expect("and the other");
    let mut ids = vec![a1.task_id.clone(), a2.task_id.clone()];
    ids.sort();
    assert_eq!(ids, ["p1", "s1"]);
    assert!(apps.next("apps", 3, Duration::from_millis(200), TTL).await.unwrap().is_none(), "and nothing of DOC's");

    // retry: parked, promoted onto the job's own lane, claimed by its own worker again
    let last = JobFailure { code: "repo_unavailable".into(), message: "x".into(), retryable: true };
    assert!(apps.retry_later(&a1.lease, Duration::from_millis(200), &last).await.unwrap());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(apps.promote_due(10).await.unwrap(), 1);
    assert!(doc.next("doc", 3, Duration::from_millis(200), TTL).await.unwrap().is_none(), "the promoted app job is not on DOC's lane");
    let again = apps.next("apps", 4, Duration::from_millis(500), TTL).await.unwrap().expect("promoted onto the app lane");
    assert_eq!((again.task_id.as_str(), again.attempt), (a1.task_id.as_str(), 2));

    // release goes back to the lane; completion clears it
    assert!(apps.release(&again.lease).await.unwrap());
    let third = apps.next("apps", 5, Duration::from_millis(500), TTL).await.unwrap().expect("released onto the app lane");
    assert!(apps.complete(&third.lease, "r", TTL).await.unwrap());
    assert!(apps.complete(&a2.lease, "r", TTL).await.unwrap());
    assert!(doc.complete(&d.lease, "r", TTL).await.unwrap());
    let h = everything.health().await.unwrap();
    assert_eq!((h.queued, h.running, h.delayed), (0, 0, 0), "every lane is empty");

    // a worker of the apps group that died: its job is recovered onto its lane by a live worker of that group
    everything.enqueue(app_job("s2", "stet.docx"), TTL).await.unwrap();
    let lost = apps.next("apps", 6, Duration::from_millis(500), Duration::from_millis(200)).await.unwrap().expect("claimed");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(apps.reap_stalled("apps-2", &[], Duration::from_millis(100), 10).await.unwrap(), 1, "recovered");
    let back = apps.next("apps-2", 7, Duration::from_millis(500), TTL).await.unwrap().expect("re-claimed on the app lane");
    assert_eq!((back.task_id.as_str(), back.attempt), (lost.task_id.as_str(), 2));
}

/// The queue lag is the age of the oldest job still WAITING, not of the oldest entry in the stream: a job a worker has taken stays in the stream
/// until it ends, and one long job must not make an empty queue look 20 minutes behind.
#[tokio::test(flavor = "multi_thread")]
async fn redis_queue_lag_measures_the_waiting_job_not_the_running_one() {
    let dir = TempDir::new("lag");
    let redis = Redis::start(&dir.path().join("redis"), false).await;
    let store = RedisStore::connect(&redis.url(), "g").await.unwrap();
    assert_eq!(store.health().await.unwrap().oldest_queued_age_ms, 0, "an empty queue has no lag");

    store.enqueue(job("r1", "kr1"), TTL).await.unwrap();
    let running = store.next("w", 1, Duration::from_millis(500), TTL).await.unwrap().expect("claimed");
    tokio::time::sleep(Duration::from_millis(700)).await;
    let h = store.health().await.unwrap();
    assert_eq!((h.queued, h.running), (0, 1));
    assert_eq!(h.oldest_queued_age_ms, 0, "nothing waits: the running job is not lag (it is 700 ms old)");

    store.enqueue(job("q1", "kq1"), TTL).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let h = store.health().await.unwrap();
    assert_eq!((h.queued, h.running), (1, 1));
    assert!(h.oldest_queued_age_ms >= 250, "the waiting job's age counts: {}", h.oldest_queued_age_ms);
    assert!(h.oldest_queued_age_ms < 700, "not the running job's (about 1000 ms): {}", h.oldest_queued_age_ms);
    assert!(store.complete(&running.lease, "done", TTL).await.unwrap());
}
