//! The repository's natural key (model section 1): the host and path of its
//! git remote, or `local:<folder name>-<hash of the absolute path>` without
//! one. The key is the repository's identity in the store and in exports, so
//! no absolute local path is stored as identity or exported.

use appintel_model::content_sha256;
use rustix::fs::{Mode, OFlags, open};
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
/// The repository is untrusted (threat model section 4), so no symlink is
/// followed and only regular files are read. A git directory outside the
/// checkout counts only when it names this checkout back, and `commondir`
/// only when the git directory lies inside it: an outside remote never
/// becomes this repository's identity.
fn config(root: &Path) -> io::Result<Option<String>> {
    let dot_git = root.join(".git");
    let Ok(metadata) = fs::symlink_metadata(&dot_git) else {
        return Ok(None);
    };
    let git_dir = if metadata.is_dir() {
        dot_git
    } else if metadata.is_file()
        && let Some(git_dir) = linked_git_dir(root, &dot_git)?
    {
        git_dir
    } else {
        return Ok(None);
    };
    let mut config_dir = git_dir.clone();
    if let Some(common) = read(&git_dir.join("commondir"))? {
        config_dir = git_dir.join(common.trim());
        if !within(&git_dir, &config_dir) {
            return Ok(None);
        }
    }
    read(&config_dir.join("config"))
}

/// The git directory a `.git` file names, when it names this checkout back
/// as git records it: a worktree's `gitdir` file names the `.git` file, a
/// submodule's `core.worktree` names the checkout, both relative to the git
/// directory.
fn linked_git_dir(root: &Path, dot_git: &Path) -> io::Result<Option<PathBuf>> {
    let Some(text) = read(dot_git)? else {
        return Ok(None);
    };
    let Some(target) = text.trim().strip_prefix("gitdir:") else {
        return Ok(None);
    };
    let git_dir = root.join(target.trim());
    let names = |link: Option<String>, expected: &Path| {
        let link = link.map(|link| git_dir.join(link.trim()).canonicalize());
        matches!((link, expected.canonicalize()), (Some(Ok(link)), Ok(expected)) if link == expected)
    };
    let worktree = read(&git_dir.join("gitdir"))?;
    let submodule = read(&git_dir.join("config"))?
        .as_deref()
        .and_then(core_worktree);
    Ok((names(worktree, dot_git) || names(submodule, root)).then_some(git_dir))
}

/// Whether `path` lies inside `directory` (or is it), once both resolve.
fn within(path: &Path, directory: &Path) -> bool {
    match (path.canonicalize(), directory.canonicalize()) {
        (Ok(path), Ok(directory)) => path.starts_with(directory),
        _ => false,
    }
}

/// A small regular file as text; None when it is missing, a symlink, not a
/// regular file, too large or not text. Opening never blocks on a FIFO.
fn read(path: &Path) -> io::Result<Option<String>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let Ok(file) = open(path, flags, Mode::empty()) else {
        return Ok(None);
    };
    let file = fs::File::from(file);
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

/// The first `worktree` of `[core]`.
fn core_worktree(config: &str) -> Option<String> {
    let mut core = false;
    for line in config.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            core = header
                .split_once(']')
                .is_some_and(|(header, _)| header.trim().eq_ignore_ascii_case("core"));
        } else if let Some((field, value)) = line.split_once('=')
            && core
            && field.trim().eq_ignore_ascii_case("worktree")
        {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            return Some(value.to_owned());
        }
    }
    None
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

#[cfg(test)]
mod tests {
    use super::key;
    use std::{fs, os::unix::fs::symlink, path::Path, sync::mpsc, thread, time::Duration};

    const OTHER_REMOTE: &str =
        "[remote \"origin\"]\n\turl = https://example.test/private/other.git\n";

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A canonical parent directory holding `repo` and an `outside` git
    /// directory whose remote must never become `repo`'s identity.
    fn parent() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().canonicalize().unwrap();
        write(&parent.join("outside/.git/config"), OTHER_REMOTE);
        fs::create_dir_all(parent.join("repo")).unwrap();
        (dir, parent)
    }

    fn assert_local(key: String) {
        assert!(key.starts_with("local:repo-"), "{key}");
    }

    #[test]
    fn a_symlinked_git_config_is_not_read() {
        let (_dir, parent) = parent();
        let root = parent.join("repo");
        fs::create_dir(root.join(".git")).unwrap();
        symlink(parent.join("outside/.git/config"), root.join(".git/config")).unwrap();
        assert_local(key(&root).unwrap());
    }

    #[test]
    fn a_symlinked_git_directory_is_not_followed() {
        let (_dir, parent) = parent();
        let root = parent.join("repo");
        symlink(parent.join("outside/.git"), root.join(".git")).unwrap();
        assert_local(key(&root).unwrap());
    }

    #[test]
    fn a_fifo_as_git_config_does_not_block() {
        let (_dir, parent) = parent();
        let root = parent.join("repo");
        fs::create_dir(root.join(".git")).unwrap();
        let status = std::process::Command::new("mkfifo")
            .arg(root.join(".git/config"))
            .status()
            .unwrap();
        assert!(status.success());
        let (sender, receiver) = mpsc::channel();
        let probe = root.clone();
        thread::spawn(move || sender.send(key(&probe).map_err(|e| e.to_string())));
        let key = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("reading the repository key blocked on a FIFO");
        assert_local(key.unwrap());
    }

    /// A `.git` file may name a git directory outside the checkout (worktrees
    /// and submodules do), but only one that names this checkout back.
    #[test]
    fn a_git_file_naming_an_unrelated_git_directory_is_not_followed() {
        let (_dir, parent) = parent();
        let root = parent.join("repo");
        write(&root.join(".git"), "gitdir: ../outside/.git\n");
        assert_local(key(&root).unwrap());
    }

    #[test]
    fn a_commondir_the_git_directory_is_not_inside_is_not_followed() {
        let (_dir, parent) = parent();
        let root = parent.join("repo");
        write(&root.join(".git/commondir"), "../../outside/.git\n");
        assert_local(key(&root).unwrap());
    }

    /// Git's own layout: the submodule's git directory lives in the
    /// superproject, and its `core.worktree` names the submodule checkout.
    #[test]
    fn a_submodule_checkout_is_keyed_by_its_remote() {
        let (_dir, parent) = parent();
        write(
            &parent.join("super/.git/modules/sub/config"),
            "[core]\n\tbare = false\n\tworktree = ../../../sub\n\
             [remote \"origin\"]\n\turl = https://example.test/team/sub.git\n",
        );
        let root = parent.join("super/sub");
        write(&root.join(".git"), "gitdir: ../.git/modules/sub\n");
        assert_eq!(key(&root).unwrap(), "example.test/team/sub");
    }
}
