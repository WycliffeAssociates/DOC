//! A cloned repository on disk as a `RepoReader`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use doc_lookup::reader::{py_decode, OversizedFile, ReadError, RepoReader};

/// The largest file a document reads from a repository unless the deployment says otherwise (`DOC_MAX_SOURCE_FILE_MIB`): 64 MiB. The largest file of the pinned
/// repositories is under 4 MiB (the Translation Words of the Old Testament in one file).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// The kinds of file a document is made from (by extension, any case): one of these above the limit is left out of the listing, so a reader of the repository finds the
/// book or the article absent, as it finds one the repository does not have. A large file of another kind (a picture, a recording) stays listed as it was: no document
/// reads it, and it is no finding.
const SOURCE_EXTENSIONS: [&str; 7] = ["usfm", "txt", "md", "yaml", "yml", "json", "tsv"];

fn is_source(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| SOURCE_EXTENSIONS.iter().any(|s| ext.eq_ignore_ascii_case(s)))
}

/// Files up to three levels deep and directories up to two, `.git` excluded: the deepest DOC's
/// globs (`<dir>**/**/*.txt`, `<dir>/**/manifest.yaml`) and `scandir` calls reach.
///
/// A file larger than `max_file_bytes` is not read: its size is asked of the file system (metadata) before any of it is read, in the listing and at each read.
pub struct DiskRepo {
    root: PathBuf,
    max_file_bytes: u64,
    /// The listing is computed once per version directory: a version never changes after the swap.
    listing: OnceLock<(Vec<String>, Vec<String>)>,
    /// path -> size of each file that was left out of the listing or not read because it is above the limit
    oversized: Mutex<BTreeMap<String, u64>>,
}

impl DiskRepo {
    /// A repository read with the default limit ([`DEFAULT_MAX_FILE_BYTES`]).
    pub fn new(root: PathBuf) -> DiskRepo {
        DiskRepo::with_limit(root, DEFAULT_MAX_FILE_BYTES)
    }

    /// A repository of which no file larger than `max_file_bytes` is read.
    pub fn with_limit(root: PathBuf, max_file_bytes: u64) -> DiskRepo {
        DiskRepo { root, max_file_bytes, listing: OnceLock::new(), oversized: Mutex::new(BTreeMap::new()) }
    }

    fn note_oversized(&self, rel: &str, bytes: u64) {
        let mut map = match self.oversized.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        map.insert(rel.to_string(), bytes);
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn walk(&self) -> (Vec<String>, Vec<String>) {
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        let mut stack: Vec<(PathBuf, String, usize)> = vec![(self.root.clone(), String::new(), 0)];
        while let Some((dir, rel, depth)) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == ".git" {
                    continue;
                }
                let rel_path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                let Ok(kind) = entry.file_type() else { continue };
                // a symbolic link is neither a directory nor a file here (`file_type` does not follow it): a repository can hold one (git stores them) that points outside of it
                if kind.is_dir() {
                    if depth < 2 {
                        dirs.push(rel_path.clone());
                        stack.push((entry.path(), rel_path, depth + 1));
                    }
                } else if kind.is_file() && depth < 3 {
                    // the size comes from the directory entry's metadata: nothing of the file is read
                    match entry.metadata() {
                        Ok(m) if m.len() > self.max_file_bytes && is_source(&name) => self.note_oversized(&rel_path, m.len()),
                        _ => files.push(rel_path),
                    }
                }
            }
        }
        files.sort();
        dirs.sort();
        (files, dirs)
    }
}

impl RepoReader for DiskRepo {
    fn files(&self) -> Vec<String> {
        self.listing.get_or_init(|| self.walk()).0.clone()
    }
    fn dirs(&self) -> Vec<String> {
        self.listing.get_or_init(|| self.walk()).1.clone()
    }
    fn read_text(&self, rel: &str) -> Result<Option<String>, ReadError> {
        // only a path inside the repository is read: not an absolute one (`join` would replace the root with it), not one with `..`, and not a file that is, or is reached through,
        // a link that leaves the repository (a link inside the repository to a file inside it is the same file). The text is the repository's, never another file's of the host
        if !Path::new(rel).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Ok(None);
        }
        let path = self.root.join(rel);
        let inside = match (fs::canonicalize(&path), fs::canonicalize(&self.root)) {
            (Ok(real), Ok(root)) => real.starts_with(root),
            (Err(e), _) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            _ => false,
        };
        if !inside {
            return Ok(None);
        }
        // the size before the bytes: a file above the limit is not opened (whatever its kind: this is the one place a file's content enters the process)
        if let Ok(m) = fs::metadata(&path) {
            if m.is_file() && m.len() > self.max_file_bytes {
                self.note_oversized(rel.trim_start_matches("./"), m.len());
                return Ok(None);
            }
        }
        match fs::read(&path) {
            Ok(bytes) => py_decode(&bytes).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Io(format!("{rel}: {e}"))),
        }
    }
    fn oversized(&self) -> Vec<OversizedFile> {
        // the listing is what finds the files of a repository nobody asked for by name yet
        self.listing.get_or_init(|| self.walk());
        let map = match self.oversized.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        map.iter().map(|(path, bytes)| OversizedFile { path: path.clone(), bytes: *bytes, limit: self.max_file_bytes }).collect()
    }
    fn max_file_bytes(&self) -> Option<u64> {
        Some(self.max_file_bytes)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A scratch directory of its own with a repository directory in it and a file outside of the repository.
    fn scratch() -> (PathBuf, PathBuf) {
        static N: AtomicU32 = AtomicU32::new(0);
        let base = std::env::temp_dir().join(format!("doc-disk-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&base);
        let repo = base.join("repo");
        fs::create_dir_all(repo.join("content")).unwrap();
        fs::write(base.join("secret.txt"), "outside").unwrap();
        fs::write(repo.join("content/01-GEN.usfm"), "\\id GEN").unwrap();
        (base, repo)
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_repository_is_not_listed_and_not_read() {
        use std::os::unix::fs::symlink;
        let (base, repo) = scratch();
        symlink(base.join("secret.txt"), repo.join("luk.usfm")).unwrap();
        symlink(&base, repo.join("content/up")).unwrap();
        symlink("content/01-GEN.usfm", repo.join("same.usfm")).unwrap();
        let disk = DiskRepo::new(repo.clone());
        assert_eq!(disk.files(), vec!["content/01-GEN.usfm".to_string()], "only regular files are listed");
        assert_eq!(disk.read_text("luk.usfm").unwrap(), None, "a link to a file outside");
        assert_eq!(disk.read_text("content/up/secret.txt").unwrap(), None, "a path through a link to a directory outside");
        assert_eq!(disk.read_text("same.usfm").unwrap().as_deref(), Some("\\id GEN"), "a link to a file inside the repository is that file");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn an_absolute_path_and_a_path_with_dots_are_not_read() {
        let (base, repo) = scratch();
        let disk = DiskRepo::new(repo.clone());
        let secret = base.join("secret.txt");
        assert_eq!(disk.read_text(secret.to_str().unwrap()).unwrap(), None);
        assert_eq!(disk.read_text("../secret.txt").unwrap(), None);
        assert_eq!(disk.read_text("content/../../secret.txt").unwrap(), None);
        assert_eq!(disk.read_text("content/01-GEN.usfm").unwrap().as_deref(), Some("\\id GEN"));
        assert_eq!(disk.read_text("./content/01-GEN.usfm").unwrap().as_deref(), Some("\\id GEN"));
        assert_eq!(disk.read_text("content/missing.usfm").unwrap(), None);
        let _ = fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn a_repository_root_that_is_a_link_still_reads() {
        use std::os::unix::fs::symlink;
        let (base, repo) = scratch();
        symlink(&repo, base.join("current")).unwrap();
        let disk = DiskRepo::new(base.join("current"));
        assert_eq!(disk.read_text("content/01-GEN.usfm").unwrap().as_deref(), Some("\\id GEN"));
        assert_eq!(disk.files(), vec!["content/01-GEN.usfm".to_string()]);
        let _ = fs::remove_dir_all(base);
    }
}
