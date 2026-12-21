#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The clone lock, with real processes and a fake `git` that can be held. Nothing here depends on timing:
//! while the fake `git` is held no clone can finish, so the processes under test overlap for as long as the test
//! wants, and the test only lets go once it has seen (through a counter, not a sleep) what it is checking.
//!
//! The processes are this test binary run again with `DOC_ACQ_TEST_CACHE` set: the test `child` acquires one
//! repository and reports on stdout.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use doc_acquire::{GitAcquirer, GitConfig};
use doc_ports::{Acquirer, Deadline, RepoRequest};

const URL: &str = "https://git.example.org/acme/en_ulb";

fn config(cache: &Path, git: &Path, lock: bool) -> GitConfig {
    let mut c = GitConfig::new(cache.to_path_buf());
    c.git_bin = git.to_path_buf();
    c.cross_process_lock = lock;
    c.max_attempts = 1;
    c
}

/// The child process: acquire one repository, say when it is waiting for another process's clone, then report.
#[tokio::test(flavor = "multi_thread")]
async fn child() {
    let Ok(cache) = std::env::var("DOC_ACQ_TEST_CACHE") else { return };
    let git = std::env::var("DOC_ACQ_TEST_GIT").unwrap();
    let lock = std::env::var("DOC_ACQ_TEST_LOCK").unwrap() == "1";
    let acquirer = Arc::new(GitAcquirer::new(config(Path::new(&cache), Path::new(&git), lock)));
    let waits = acquirer.lock_waits();
    let worker = acquirer.clone();
    let task = tokio::spawn(async move { worker.acquire(&[RepoRequest { url: URL.into(), segment: "en_ulb".into() }], Deadline::after(Duration::from_secs(120))).await });
    let mut said = false;
    while !task.is_finished() {
        if !said && waits() > 0 {
            println!("WAITING");
            said = true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let out = task.await.unwrap();
    match out.acquired.first() {
        Some(a) => println!("RESULT freshness={:?} root={}", a.freshness, a.root.as_ref().map(|r| r.display().to_string()).unwrap_or_default()),
        None => println!("FAILED {:?}", out.failed),
    }
}

struct Rig {
    dir: PathBuf,
    cache: PathBuf,
    state: PathBuf,
    git: PathBuf,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("clone-lock-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (cache, state) = (dir.join("cache"), dir.join("state"));
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        let git = dir.join("fake-git.sh");
        // while `hold` exists the clone is half built (a marker file) and does not finish
        let script = format!(
            r#"#!/usr/bin/env bash
state="{state}"
dest="${{@: -1}}"
echo "$dest" >> "$state/calls.log"
if [ -f "$state/hold" ]; then
  mkdir -p "$dest/.git/objects"; echo half > "$dest/HALF-BUILT"
  echo $$ >> "$state/held.pids"
  while [ -f "$state/hold" ]; do sleep 0.05; done
fi
mkdir -p "$dest/.git/objects"; echo "[core]" > "$dest/.git/config"; echo "ref: refs/heads/master" > "$dest/.git/HEAD"
echo complete > "$dest/content.txt"; rm -f "$dest/HALF-BUILT"
"#,
            state = state.display()
        );
        std::fs::write(&git, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        Rig { dir, cache, state, git }
    }
    fn calls(&self) -> usize {
        std::fs::read_to_string(self.state.join("calls.log")).map(|s| s.lines().count()).unwrap_or(0)
    }
    fn hold(&self) {
        std::fs::write(self.state.join("hold"), "").unwrap();
    }
    fn release(&self) {
        std::fs::remove_file(self.state.join("hold")).unwrap();
    }
    fn repo_dir(&self) -> PathBuf {
        GitAcquirer::new(config(&self.cache, &self.git, true)).repo_dir(URL)
    }
    fn tmp_dirs(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(self.repo_dir())
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("tmp-"))).collect())
            .unwrap_or_default();
        v.sort();
        v
    }
    fn spawn(&self, name: &str, lock: bool) -> Child {
        let out = std::fs::File::create(self.dir.join(format!("{name}.out"))).unwrap();
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child", "--nocapture", "--test-threads=1"])
            .env("DOC_ACQ_TEST_CACHE", &self.cache)
            .env("DOC_ACQ_TEST_GIT", &self.git)
            .env("DOC_ACQ_TEST_LOCK", if lock { "1" } else { "0" })
            .stdin(Stdio::null())
            .stdout(Stdio::from(out))
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap()
    }
    fn out(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(format!("{name}.out"))).unwrap_or_default()
    }
    /// What a finished child reported: its `RESULT` line.
    fn result(&self, name: &str) -> String {
        let out = self.out(name);
        // the test harness's own "test child ... " prefix may share the line
        let at = out.find("RESULT ").or_else(|| out.find("FAILED ")).unwrap_or_else(|| panic!("{name} reported nothing:\n{out}"));
        out[at..].lines().next().unwrap_or_default().to_string()
    }
    /// The tree a result names: complete, and never a half-built one.
    fn assert_complete(&self, result: &str) {
        let root = PathBuf::from(result.split("root=").nth(1).unwrap_or_else(|| panic!("no root in {result}")));
        assert_eq!(std::fs::read_to_string(root.join("content.txt")).unwrap().trim(), "complete", "{result}");
        assert!(root.join(".git/config").exists() && root.join(".git/HEAD").exists(), "{result}");
        assert!(!root.join("HALF-BUILT").exists(), "a half-built clone was served: {result}");
    }
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn finish(what: &str, mut child: Child) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "{what} exited with {status}");
            return;
        }
        assert!(Instant::now() < end, "{what} did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_second_process_waits_for_the_clone_in_progress_and_reuses_it() {
    let rig = Rig::new("wait");
    rig.hold();
    let first = rig.spawn("one", true);
    wait_for("the first process to start its clone", || rig.calls() == 1);
    let second = rig.spawn("two", true);
    wait_for("the second process to wait for the lock", || rig.out("two").contains("WAITING"));
    assert_eq!(rig.calls(), 1, "while the first clone runs the second process does not start one");
    rig.release();
    finish("one", first);
    finish("two", second);
    let (one, two) = (rig.result("one"), rig.result("two"));
    assert!(one.contains("freshness=Fetched"), "{one}");
    assert!(two.contains("freshness=Cached"), "the waiter reuses the finished clone: {two}");
    rig.assert_complete(&one);
    rig.assert_complete(&two);
    assert_eq!(rig.calls(), 1, "exactly one clone");
    assert!(rig.tmp_dirs().is_empty(), "no unfinished clone is left: {:?}", rig.tmp_dirs());
}

/// The control: the same overlap with the lock off. The race really happens, and happens every time, because
/// neither clone can finish before both have started.
#[test]
fn without_the_lock_two_processes_clone_the_same_repository_twice() {
    let rig = Rig::new("control");
    rig.hold();
    let first = rig.spawn("one", false);
    let second = rig.spawn("two", false);
    wait_for("both processes to be cloning", || rig.calls() == 2);
    assert_eq!(rig.tmp_dirs().len(), 2, "two clones into two directories at once");
    rig.release();
    finish("one", first);
    finish("two", second);
    for name in ["one", "two"] {
        let r = rig.result(name);
        assert!(r.contains("freshness=Fetched"), "{r}");
        rig.assert_complete(&r);
    }
    assert_eq!(rig.calls(), 2, "without the lock each process cloned");
}

#[test]
fn a_holder_killed_mid_clone_leaves_nothing_served_and_the_next_process_recovers() {
    let rig = Rig::new("crash");
    rig.hold();
    let mut holder = rig.spawn("one", true);
    wait_for("the holder to start its clone", || rig.calls() == 1);
    wait_for("the half-built clone to exist", || rig.tmp_dirs().len() == 1 && rig.tmp_dirs()[0].join("HALF-BUILT").exists());
    wait_for("the holder's git to record itself", || std::fs::read_to_string(rig.state.join("held.pids")).is_ok_and(|s| s.lines().count() == 1));
    let dead_tmp = rig.tmp_dirs()[0].clone();
    // the holder dies with its clone half built, and takes its git with it (a container stop does both)
    holder.kill().unwrap();
    holder.wait().unwrap();
    for pid in std::fs::read_to_string(rig.state.join("held.pids")).unwrap().lines() {
        let _ = Command::new("kill").args(["-KILL", pid]).status();
    }
    assert!(dead_tmp.join("HALF-BUILT").exists(), "the dead holder's half-built clone is still on disk");
    assert!(!rig.repo_dir().join("current").exists(), "a half-built clone is not served");

    let second = rig.spawn("two", true);
    wait_for("the next process to start its own clone", || rig.calls() == 2);
    assert!(!rig.out("two").contains("WAITING"), "the kernel released the dead holder's lock: no waiting for a lease");
    assert!(!dead_tmp.exists(), "the next holder removed what the dead one left");
    assert!(!rig.repo_dir().join("current").exists(), "still nothing served while the clone is unfinished");
    rig.release();
    finish("two", second);
    let two = rig.result("two");
    assert!(two.contains("freshness=Fetched"), "{two}");
    rig.assert_complete(&two);
    assert!(rig.tmp_dirs().is_empty(), "{:?}", rig.tmp_dirs());
    assert_eq!(rig.calls(), 2, "the dead holder's clone was repeated once");
}
