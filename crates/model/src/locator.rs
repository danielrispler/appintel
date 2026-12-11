use serde::{Deserialize, Serialize};

/// Repository-relative POSIX path and half-open UTF-8 byte range. E2 line and
/// column coordinates are one-based, with columns counted in Unicode scalars.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locator {
    pub path: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub sl: usize,
    pub sc: usize,
    pub el: usize,
    pub ec: usize,
    /// Lowercase SHA-256 of the exact bytes in the range.
    pub content_sha256: String,
}

use sha2::{Digest, Sha256};
use std::ops::Range;

pub fn content_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn line_column(text: &str, (line, column): (usize, usize)) -> (usize, usize) {
    text.chars().fold((line, column), |(line, column), ch| {
        if ch == '\n' {
            (line + 1, 1)
        } else {
            (line, column + 1)
        }
    })
}

pub(crate) fn is_repository_path(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\0'))
}

impl Locator {
    pub fn from_source(path: &str, source: &str, range: Range<usize>) -> Option<Self> {
        let text = source.get(range.clone())?;
        if text.is_empty() || !is_repository_path(path) {
            return None;
        }
        let (sl, sc) = line_column(&source[..range.start], (1, 1));
        let (el, ec) = line_column(text, (sl, sc));
        Some(Self {
            path: path.into(),
            start_byte: range.start,
            end_byte: range.end,
            sl,
            sc,
            el,
            ec,
            content_sha256: content_sha256(text.as_bytes()),
        })
    }
}

/// Every file under `entries` (files or folders, relative to `root`), by
/// relative POSIX path, with its path.
fn files_under(
    root: &std::path::Path,
    entries: &[&str],
) -> std::io::Result<Vec<(String, std::path::PathBuf)>> {
    let mut files = Vec::new();
    let mut pending: Vec<std::path::PathBuf> = entries.iter().map(|e| root.join(e)).collect();
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            for entry in std::fs::read_dir(&path)? {
                pending.push(entry?.path());
            }
        } else {
            let name = path
                .strip_prefix(root)
                .expect("under the root")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            files.push((name, path));
        }
    }
    Ok(files)
}

/// The SHA-256 of every file under `entries` (files or folders, relative to
/// `root`), each named by its relative POSIX path, in path order.
pub fn tree_sha256(root: &std::path::Path, entries: &[&str]) -> std::io::Result<String> {
    let mut files = Vec::new();
    for (name, path) in files_under(root, entries)? {
        files.push((name, std::fs::read(&path)?));
    }
    Ok(hash_files(files))
}

/// The SHA-256 of the source and data files under `entries` that can affect
/// results, for build scripts that version the code and data an evaluation
/// rests on. Only files with one of `extensions` count; anything under a
/// dotfile or dot-folder, and test code (`tests.rs`, `*_tests.rs`, any
/// `tests` folder), is left out; CRLF is read as LF. So a CRLF checkout,
/// stray editor or system files and test-only edits keep the hash of a
/// commit.
pub fn sources_sha256(
    root: &std::path::Path,
    entries: &[&str],
    extensions: &[&str],
) -> std::io::Result<String> {
    let mut files = Vec::new();
    for (name, path) in files_under(root, entries)? {
        let parts: Vec<&str> = name.split('/').collect();
        let file = parts.last().copied().unwrap_or_default();
        let hidden = parts.iter().any(|part| part.starts_with('.'));
        let test = file == "tests.rs"
            || file.ends_with("_tests.rs")
            || parts[..parts.len() - 1].contains(&"tests");
        let kind = file.rsplit_once('.').map(|(_, extension)| extension);
        if hidden || test || !kind.is_some_and(|kind| extensions.contains(&kind)) {
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let mut normalised = Vec::with_capacity(bytes.len());
        for (index, byte) in bytes.iter().enumerate() {
            if !(*byte == b'\r' && bytes.get(index + 1) == Some(&b'\n')) {
                normalised.push(*byte);
            }
        }
        files.push((name, normalised));
    }
    Ok(hash_files(files))
}

fn hash_files(mut files: Vec<(String, Vec<u8>)>) -> String {
    files.sort();
    let mut hasher = Sha256::new();
    for (name, bytes) in files {
        hasher.update(format!("\n--- {name} {}\n", bytes.len()));
        hasher.update(bytes);
    }
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tree_tests {
    use super::tree_sha256;

    #[test]
    fn a_tree_hash_changes_with_any_file_under_its_entries_and_only_those() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        std::fs::create_dir_all(path.join("src/nested")).unwrap();
        std::fs::write(path.join("src/nested/check.rs"), "fn check() {}\n").unwrap();
        std::fs::write(path.join("table.json"), "{}").unwrap();
        std::fs::write(path.join("other.txt"), "x").unwrap();
        let entries = ["src", "table.json"];
        let first = tree_sha256(path, &entries).unwrap();
        assert_eq!(tree_sha256(path, &entries).unwrap(), first);

        std::fs::write(path.join("other.txt"), "y").unwrap();
        assert_eq!(tree_sha256(path, &entries).unwrap(), first);

        std::fs::write(path.join("src/nested/check.rs"), "fn check() { }\n").unwrap();
        let edited = tree_sha256(path, &entries).unwrap();
        assert_ne!(edited, first);

        std::fs::write(path.join("table.json"), "[]").unwrap();
        assert_ne!(tree_sha256(path, &entries).unwrap(), edited);

        // A renamed file changes it too.
        let renamed = tree_sha256(path, &entries).unwrap();
        std::fs::rename(path.join("src/nested/check.rs"), path.join("src/check.rs")).unwrap();
        assert_ne!(tree_sha256(path, &entries).unwrap(), renamed);
    }

    #[test]
    fn a_sources_hash_ignores_line_endings_dotfiles_and_tests_but_not_source_edits() {
        use super::sources_sha256;
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        std::fs::create_dir_all(path.join("src/nested")).unwrap();
        std::fs::create_dir_all(path.join("data")).unwrap();
        std::fs::write(
            path.join("src/nested/check.rs"),
            "fn check() {}\nfn more() {}\n",
        )
        .unwrap();
        std::fs::write(path.join("src/check_tests.rs"), "#[test]\nfn t() {}\n").unwrap();
        std::fs::write(path.join("data/table.csv"), "a,b\n1,2\n").unwrap();
        let entries = ["src", "data"];
        let extensions = ["rs", "csv"];
        let first = sources_sha256(path, &entries, &extensions).unwrap();

        // A CRLF checkout of the same commit.
        std::fs::write(
            path.join("src/nested/check.rs"),
            "fn check() {}\r\nfn more() {}\r\n",
        )
        .unwrap();
        std::fs::write(path.join("data/table.csv"), "a,b\r\n1,2\r\n").unwrap();
        // Stray editor and system files, and files of other kinds.
        std::fs::write(path.join("src/.DS_Store"), "x").unwrap();
        std::fs::write(path.join("src/.check.rs.swp"), "x").unwrap();
        std::fs::create_dir_all(path.join("src/.cache")).unwrap();
        std::fs::write(path.join("src/.cache/x.rs"), "x").unwrap();
        std::fs::write(path.join("src/notes.txt"), "x").unwrap();
        // Test-only code.
        std::fs::write(path.join("src/check_tests.rs"), "#[test]\nfn u() {}\n").unwrap();
        std::fs::write(path.join("src/tests.rs"), "#[test]\nfn v() {}\n").unwrap();
        std::fs::create_dir_all(path.join("src/tests")).unwrap();
        std::fs::write(path.join("src/tests/more.rs"), "fn w() {}\n").unwrap();
        assert_eq!(sources_sha256(path, &entries, &extensions).unwrap(), first);

        std::fs::write(path.join("src/nested/check.rs"), "fn check() { }\n").unwrap();
        let edited = sources_sha256(path, &entries, &extensions).unwrap();
        assert_ne!(edited, first);
        std::fs::write(path.join("data/table.csv"), "a,b\n1,3\n").unwrap();
        assert_ne!(sources_sha256(path, &entries, &extensions).unwrap(), edited);
    }
}
