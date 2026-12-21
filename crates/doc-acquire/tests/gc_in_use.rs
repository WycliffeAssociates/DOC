#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A superseded repository version is removed after the grace period, but not while a job still holds it: a job
//! can run for longer than the grace, and it reads the version it was handed to the end.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use doc_acquire::{GitAcquirer, GitConfig};
use doc_ports::{Acquired, Acquirer, Deadline, Freshness, RepoRequest};

const URL: &str = "https://git.example.org/acme/en_ulb";

fn fake_git(dir: &Path) -> PathBuf {
    let git = dir.join("fake-git.sh");
    let script = r#"#!/usr/bin/env bash
dest="${@: -1}"
mkdir -p "$dest/.git/objects"; echo "[core]" > "$dest/.git/config"; echo "ref: refs/heads/master" > "$dest/.git/HEAD"
echo complete > "$dest/content.txt"
"#;
    std::fs::write(&git, script).unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    git
}

fn acquirer(tag: &str) -> GitAcquirer {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("gc-in-use-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let mut c = GitConfig::new(cache);
    c.git_bin = fake_git(&dir);
    c.max_attempts = 1;
    c.stale_after = Duration::from_millis(100);
    c.gc_grace = Duration::from_millis(300);
    GitAcquirer::new(c)
}

async fn acquire(a: &GitAcquirer) -> Acquired {
    let mut out = a.acquire(&[RepoRequest { url: URL.into(), segment: "en_ulb".into() }], Deadline::after(Duration::from_secs(30))).await;
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    out.acquired.remove(0)
}

async fn wait_gone(dir: &Path, within: Duration) -> bool {
    let end = Instant::now() + within;
    while dir.exists() {
        if Instant::now() >= end {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    true
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_a_job_holds_is_not_removed_after_the_grace_and_goes_when_the_job_ends() {
    let acq = acquirer("held");
    let held = acquire(&acq).await;
    let old = held.root.clone().unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await; // the copy is now stale: the next request fetches a new version
    let newer = acquire(&acq).await;
    assert_eq!(newer.freshness, Freshness::Fetched);
    let new_root = newer.root.clone().unwrap();
    assert_ne!(old, new_root);
    // three grace periods and more pass while the first job is still running
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(old.exists(), "the version a running job holds is still there");
    assert_eq!(held.reader.read_text("content.txt").unwrap().as_deref(), Some("complete\n"), "and it reads");
    drop(held);
    assert!(wait_gone(&old, Duration::from_secs(10)).await, "the version is removed once no job holds it");
    assert!(new_root.exists(), "the current version stays");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_no_job_holds_is_removed_after_the_grace() {
    let acq = acquirer("free");
    let first = acquire(&acq).await;
    let old = first.root.clone().unwrap();
    drop(first);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let newer = acquire(&acq).await;
    assert!(wait_gone(&old, Duration::from_secs(10)).await, "a superseded version nobody holds is removed");
    assert!(newer.root.unwrap().exists());
}
