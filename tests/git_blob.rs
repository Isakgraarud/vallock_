//! Blob IDs from vallock must match real Git's, byte for byte, in an SHA-256 repository.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;
use vallock::object::hash_blob;
use vallock::storage::{DiskStorage, Storage};

/// An empty Git repository that uses SHA-256 object IDs.
fn sha256_repo() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let status = Command::new("git")
        .args(["init", "-q", "--object-format=sha256"])
        .arg(dir.path())
        .status()
        .expect("git must be installed to run these tests");
    assert!(status.success(), "git init failed");
    dir
}

/// The ID `git hash-object --no-filters` gives a file in `repo`.
fn git_hash(repo: &Path, file: &str) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["hash-object", "--no-filters", file])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git hash-object failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The ID vallock gives a file, streamed through `Storage` the way vallock will read it.
fn vallock_hash(repo: &Path, file: &str) -> String {
    let storage = DiskStorage::new(repo);
    let path = Path::new(file);
    let size = storage.size_of(path).unwrap();
    hash_blob(storage.open(path).unwrap(), size)
        .unwrap()
        .to_hex()
}

/// Write `data` to a file in a fresh SHA-256 repo and compare both IDs.
fn assert_matches_git(name: &str, data: &[u8]) {
    let repo = sha256_repo();
    std::fs::write(repo.path().join(name), data).unwrap();
    let git = git_hash(repo.path(), name);
    assert_eq!(git.len(), 64, "git did not give a SHA-256 ID: {git}");
    assert_eq!(vallock_hash(repo.path(), name), git, "{name}");
}

/// Deterministic test bytes, so a failure always reproduces.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

#[test]
fn empty_file() {
    assert_matches_git("empty", b"");
}

#[test]
fn text_file() {
    assert_matches_git("hello.txt", b"hello\n");
}

#[test]
fn text_with_windows_line_endings() {
    // --no-filters: Git must hash the \r\n as it is, and so must we
    assert_matches_git("crlf.txt", b"line one\r\nline two\r\n");
}

#[test]
fn binary_file_with_every_byte_value() {
    let every_byte: Vec<u8> = (0..=255).collect();
    assert_matches_git("bytes.bin", &every_byte);
}

#[test]
fn file_larger_than_one_megabyte() {
    // 3 MiB + 7 bytes: many 64 KiB chunks, and a short one at the end
    assert_matches_git("big.bin", &pattern(3 * 1024 * 1024 + 7));
}
