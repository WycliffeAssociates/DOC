//! The clone lock: an advisory `flock` on `<cache>/<key>.lock`, one file per repository.
//!
//! Every process that shares a cache directory (workers, the API, the shell, containers on one volume) takes the
//! lock before it clones a repository, so one clones and the others wait, then find the finished copy. The kernel
//! drops the lock when the holder's last descriptor closes, including when the holder is killed, so there is no
//! lease, no renewal and no stale lock to clean up. The descriptor is opened close-on-exec: a `git` child (or an
//! orphan of a killed holder) does not keep the lock alive.
//!
//! The lock file is never deleted (deleting it would let two processes lock two different files of one name).
//! Locking is polled with `try_lock`, not a blocking `flock` call: a blocking call occupies a thread and cannot
//! be cancelled when a request's deadline passes.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// The held lock; dropping it releases it.
#[derive(Debug)]
pub struct CloneLock {
    _file: File,
}

/// A lock file that was opened but not yet locked.
#[derive(Debug)]
pub struct LockFile {
    file: File,
}

impl LockFile {
    /// Open (and create when missing) the lock file. An error here means the directory cannot hold lock files.
    pub fn open(path: &Path) -> io::Result<LockFile> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        Ok(LockFile { file })
    }

    /// Take the lock if nobody holds it. `Ok(Err(self))`: held by another descriptor, try again later.
    /// `Err`: the file system does not do locking.
    pub fn try_lock(self) -> io::Result<Result<CloneLock, LockFile>> {
        match self.file.try_lock() {
            Ok(()) => Ok(Ok(CloneLock { _file: self.file })),
            Err(TryLockError::WouldBlock) => Ok(Err(self)),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("doc-acquire-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_second_descriptor_waits_until_the_first_is_dropped() {
        let p = dir("excl").join("k.lock");
        let Ok(held) = LockFile::open(&p).and_then(LockFile::try_lock) else { panic!("first open") };
        let Ok(first) = held else { panic!("a free lock is granted") };
        let second = LockFile::open(&p).and_then(LockFile::try_lock);
        let Ok(Err(waiting)) = second else { panic!("a held lock is not granted") };
        drop(first);
        let Ok(Ok(_)) = waiting.try_lock() else { panic!("released: granted") };
    }
}
