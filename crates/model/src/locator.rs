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
