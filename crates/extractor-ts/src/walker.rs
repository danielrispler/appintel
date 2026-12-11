use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, open, openat, statat};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    os::unix::ffi::OsStrExt,
    path::Path,
};

/// Artifact files (package manifests, Compose files) above this size are not
/// read (threat model section 11: per-file size limits). The same limit as
/// the repository's git configuration.
pub(crate) const ARTIFACT_LIMIT: u64 = 1 << 20;

/// Whether a repository-relative path is hidden: any of its components
/// starts with `.`. Extraction and the snapshot manifest skip hidden paths.
pub fn is_hidden(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
}

/// The file's text when it is at most `limit` bytes: `Ok(None)` when it is
/// larger, an error when it cannot be read or is not UTF-8. Reads at most
/// `limit + 1` bytes, and checks the size before decoding: the limit may
/// fall inside a multi-byte character.
pub(crate) fn read_limited(file: File, limit: u64) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Ok(None);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Visit regular files in name order, passing repository-relative paths and
/// already-open files. Symlinks, including directory links, are skipped.
pub fn walk_files(root: &Path, visit: impl FnMut(&Path, File) -> io::Result<()>) -> io::Result<()> {
    walk_files_and_links(root, visit, |_| Ok(()))
}

/// [`walk_files`], also passing the repository-relative path of each
/// symlink met to `link`. Directory links are not followed.
pub fn walk_files_and_links(
    root: &Path,
    mut visit: impl FnMut(&Path, File) -> io::Result<()>,
    mut link: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let root = open(
        root,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY,
        Mode::empty(),
    )?;
    walk_directory(&root.into(), Path::new(""), &mut visit, &mut link)
}

fn walk_directory(
    directory: &File,
    relative: &Path,
    visit: &mut impl FnMut(&Path, File) -> io::Result<()>,
    link: &mut impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let mut names = Vec::new();
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name != "." && name != ".." {
            names.push(name.to_owned());
        }
    }
    names.sort_unstable();
    for name in names {
        let stat = statat(directory, &name, AtFlags::SYMLINK_NOFOLLOW)?;
        let kind = FileType::from_raw_mode(stat.st_mode);
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let flags = match kind {
            FileType::Directory => flags | OFlags::DIRECTORY,
            FileType::RegularFile => flags,
            FileType::Symlink => {
                link(&relative.join(name))?;
                continue;
            }
            _ => continue,
        };
        let file = File::from(openat(directory, &name, flags, Mode::empty())?);
        let path = relative.join(name);
        if kind == FileType::Directory {
            walk_directory(&file, &path, visit, link)?;
        } else if file.metadata()?.is_file() {
            visit(&path, file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::read_limited;
    use std::{fs, fs::File};

    fn read(bytes: &[u8], limit: u64) -> std::io::Result<Option<String>> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.json");
        fs::write(&path, bytes).unwrap();
        read_limited(File::open(&path).unwrap(), limit)
    }

    /// The limit can fall inside a multi-byte character of a valid UTF-8 file:
    /// the file is still too large, not undecodable.
    #[test]
    fn a_file_over_the_limit_with_a_character_across_it_is_too_large() {
        // `é` is two bytes; the limit falls between them.
        let result = read("abcdé".as_bytes(), 4);
        assert!(matches!(result, Ok(None)), "{result:?}");
    }

    #[test]
    fn a_file_within_the_limit_is_read_and_invalid_utf8_is_an_error() {
        assert_eq!(read("abcé".as_bytes(), 5).unwrap().as_deref(), Some("abcé"));
        assert!(read(b"ab\xff", 5).is_err());
    }
}
