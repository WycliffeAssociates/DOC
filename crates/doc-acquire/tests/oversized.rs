//! The largest source file a document reads from a repository (LKP-23). A repository is other people's data: one file of any size was read whole into memory, as many
//! times as there were jobs reading it. A file above the limit (`DOC_MAX_SOURCE_FILE_MIB`, 64 MiB unless a deployment says otherwise; the largest file of the pinned
//! repositories is under 4 MiB) is not listed and not read: its size is asked of the file system first. The document is made without it and the reader says which
//! file it was, how large it is and what the limit is.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use doc_acquire::DiskRepo;
use doc_lookup::reader::RepoReader;

const MIB: u64 = 1024 * 1024;

fn scratch(name: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("doc-oversized-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A file of `bytes` bytes that takes no room on the disk (a hole).
fn sparse(path: &Path, bytes: u64) {
    fs::File::create(path).unwrap().set_len(bytes).unwrap();
}

#[test]
fn a_file_above_64_mib_is_not_listed_and_not_read_and_one_of_64_mib_is() {
    let dir = scratch("default");
    fs::write(dir.join("51-JUD.usfm"), "\\id JUD\n\\c 1\n\\v 1 text\n").unwrap();
    sparse(&dir.join("66-REV.usfm"), 64 * MIB + 1);
    sparse(&dir.join("65-3JN.usfm"), 64 * MIB);
    let repo = DiskRepo::new(dir.clone());
    assert_eq!(repo.files(), vec!["51-JUD.usfm".to_string(), "65-3JN.usfm".to_string()], "the file above the limit is not listed, the one at the limit is");
    assert_eq!(repo.read_text("66-REV.usfm").unwrap(), None, "the file above the limit is not read");
    assert_eq!(repo.read_text("51-JUD.usfm").unwrap().as_deref(), Some("\\id JUD\n\\c 1\n\\v 1 text\n"));
    assert_eq!(repo.read_text("65-3JN.usfm").unwrap().map(|t| t.len() as u64), Some(64 * MIB), "a file of exactly the limit is read");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_reader_says_which_files_it_left_out_their_size_and_the_limit() {
    let dir = scratch("report");
    fs::create_dir_all(dir.join("content")).unwrap();
    fs::write(dir.join("51-JUD.usfm"), "\\id JUD\n").unwrap();
    fs::write(dir.join("66-REV.usfm"), "x".repeat(101)).unwrap();
    fs::write(dir.join("content/BIG.MD"), "y".repeat(500)).unwrap();
    fs::write(dir.join("exact.txt"), "z".repeat(100)).unwrap();
    let repo = DiskRepo::with_limit(dir.clone(), 100);
    assert_eq!(repo.max_file_bytes(), Some(100));
    assert_eq!(repo.files(), vec!["51-JUD.usfm".to_string(), "exact.txt".to_string()]);
    let left_out: Vec<(String, u64, u64)> = repo.oversized().into_iter().map(|f| (f.path, f.bytes, f.limit)).collect();
    assert_eq!(left_out, vec![("66-REV.usfm".to_string(), 101, 100), ("content/BIG.MD".to_string(), 500, 100)]);
    assert_eq!(repo.read_text("exact.txt").unwrap().map(|t| t.len()), Some(100));
    // asked for by name, it is still not read, and it is reported once
    assert_eq!(repo.read_text("66-REV.usfm").unwrap(), None);
    assert_eq!(repo.read_text("./66-REV.usfm").unwrap(), None);
    assert_eq!(repo.oversized().len(), 2);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_report_does_not_wait_for_a_listing_and_a_repository_within_the_limit_has_none() {
    let dir = scratch("first");
    fs::write(dir.join("66-REV.usfm"), "x".repeat(101)).unwrap();
    let repo = DiskRepo::with_limit(dir.clone(), 100);
    assert_eq!(repo.oversized().len(), 1, "asked before anyone listed the repository");
    let roomy = DiskRepo::with_limit(dir.clone(), 101);
    assert_eq!(roomy.files(), vec!["66-REV.usfm".to_string()]);
    assert!(roomy.oversized().is_empty());
    assert!(DiskRepo::new(dir.clone()).oversized().is_empty());
    assert_eq!(DiskRepo::new(dir.clone()).max_file_bytes(), Some(64 * MIB));
    let _ = fs::remove_dir_all(dir);
}

/// A large file of a kind no document is made from (a picture, a recording) stays in the listing as it was and is no finding: nothing reads it. Read by name it is
/// still not read, and then it is reported.
#[test]
fn a_large_file_of_another_kind_is_listed_as_before_and_not_reported_until_it_is_asked_for() {
    let dir = scratch("other");
    fs::write(dir.join("cover.png"), vec![0u8; 300]).unwrap();
    fs::write(dir.join("51-JUD.usfm"), "\\id JUD\n").unwrap();
    let repo = DiskRepo::with_limit(dir.clone(), 100);
    assert_eq!(repo.files(), vec!["51-JUD.usfm".to_string(), "cover.png".to_string()]);
    assert!(repo.oversized().is_empty());
    assert_eq!(repo.read_text("cover.png").unwrap(), None, "its bytes do not enter the process");
    assert_eq!(repo.oversized().iter().map(|f| (f.path.as_str(), f.bytes)).collect::<Vec<_>>(), vec![("cover.png", 300)]);
    let _ = fs::remove_dir_all(dir);
}
