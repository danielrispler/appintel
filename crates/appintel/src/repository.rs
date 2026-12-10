//! The repository's natural key (model section 1): the host and path of its
//! git remote, or `local:<folder name>-<hash of the absolute path>` without
//! one. The key is the repository's identity in the store and in exports, so
//! no absolute local path is stored as identity or exported.

use appintel_model::content_sha256;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// Git configuration above this size is not read.
const CONFIG_LIMIT: u64 = 1 << 20;

/// The natural key of the repository at `root`, a canonical path. The remote
/// is `origin`, else the first remote by name. Only `.git/config` is read, as
/// data: git is never run in the analysed repository.
pub fn key(root: &Path) -> io::Result<String> {
    if let Some(key) = config(root)?
        .as_deref()
        .and_then(remote_url)
        .and_then(host_and_path)
    {
        return Ok(key);
    }
    let text = |path: &Path| {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 repository path"))
    };
    let name = text(Path::new(root.file_name().unwrap_or_default()))?;
    let hash = content_sha256(text(root)?.as_bytes());
    Ok(format!("local:{name}-{}", &hash[..16]))
}

/// The text of the repository's git configuration, if it has one. `.git` is
/// a directory, or a file naming the git directory (a worktree or a
/// submodule), whose `commondir` names the directory holding the config.
fn config(root: &Path) -> io::Result<Option<String>> {
    let dot_git = root.join(".git");
    let Ok(metadata) = fs::symlink_metadata(&dot_git) else {
        return Ok(None);
    };
    let mut git_dir = dot_git;
    if metadata.is_file() {
        let Some(target) = read(&git_dir)? else {
            return Ok(None);
        };
        let Some(target) = target.trim().strip_prefix("gitdir:") else {
            return Ok(None);
        };
        git_dir = root.join(target.trim());
    }
    if let Some(common) = read(&git_dir.join("commondir"))? {
        git_dir = git_dir.join(PathBuf::from(common.trim()));
    }
    read(&git_dir.join("config"))
}

/// A small regular file as text; None when it is missing, too large or not text.
fn read(path: &Path) -> io::Result<Option<String>> {
    let Ok(file) = fs::File::open(path) else {
        return Ok(None);
    };
    if !file.metadata()?.is_file() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(CONFIG_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > CONFIG_LIMIT {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

/// The first `url` of `[remote "origin"]`, else of the first remote by name.
fn remote_url(config: &str) -> Option<String> {
    let mut remotes = Vec::new();
    let mut section: Option<String> = None;
    for line in config.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            section = header
                .split_once(']')
                .map(|(header, _)| header.trim())
                .and_then(|header| {
                    let (kind, name) = header.split_once(char::is_whitespace)?;
                    let name = name.trim().strip_prefix('"')?.strip_suffix('"')?;
                    kind.eq_ignore_ascii_case("remote").then(|| name.to_owned())
                });
        } else if let (Some(name), Some((field, value))) = (&section, line.split_once('='))
            && field.trim().eq_ignore_ascii_case("url")
            && !remotes.iter().any(|(remote, _)| remote == name)
        {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            remotes.push((name.clone(), value.to_owned()));
        }
    }
    remotes.sort_by_key(|(name, _)| (name != "origin", name.clone()));
    remotes.into_iter().next().map(|(_, url)| url)
}

/// `host/path` of a remote URL (`scheme://[user@]host[:port]/path` or
/// `[user@]host:path`), without credentials, port or `.git` suffix. None for
/// a local path or `file://` remote: it names a local path, not a host.
fn host_and_path(url: String) -> Option<String> {
    let (authority, path) = match url.split_once("://") {
        Some((scheme, _)) if scheme.eq_ignore_ascii_case("file") => return None,
        Some((_, rest)) => rest.split_once('/')?,
        // scp-like syntax: a colon before any slash.
        None => url
            .split_once(':')
            .filter(|(host, _)| !host.contains('/'))?,
    };
    let host = authority.rsplit('@').next()?;
    let host = match host.strip_prefix('[') {
        Some(ipv6) => ipv6.split(']').next()?,
        None => host.split(':').next()?,
    }
    .to_ascii_lowercase();
    let path = path.split(['?', '#']).next()?.trim_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    (!host.is_empty() && !path.is_empty()).then(|| format!("{host}/{path}"))
}
