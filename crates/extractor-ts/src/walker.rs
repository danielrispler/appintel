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
/// `limit + 1` bytes.
pub(crate) fn read_limited(file: File, limit: u64) -> io::Result<Option<String>> {
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    Ok((text.len() as u64 <= limit).then_some(text))
}

/// Visit regular files in name order, passing repository-relative paths and
/// already-open files. Symlinks, including directory links, are skipped.
pub fn walk_files(
    root: &Path,
    mut visit: impl FnMut(&Path, File) -> io::Result<()>,
) -> io::Result<()> {
    let root = open(
        root,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY,
        Mode::empty(),
    )?;
    walk_directory(&root.into(), Path::new(""), &mut visit)
}

fn walk_directory(
    directory: &File,
    relative: &Path,
    visit: &mut impl FnMut(&Path, File) -> io::Result<()>,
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
            _ => continue,
        };
        let file = File::from(openat(directory, &name, flags, Mode::empty())?);
        let path = relative.join(name);
        if kind == FileType::Directory {
            walk_directory(&file, &path, visit)?;
        } else if file.metadata()?.is_file() {
            visit(&path, file)?;
        }
    }
    Ok(())
}
