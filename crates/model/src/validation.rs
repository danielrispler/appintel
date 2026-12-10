use crate::{Locator, content_sha256, locator::is_repository_path};
use rustix::fs::{Mode, OFlags, open, openat};
use rustix::io::Errno;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::Path,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropReason {
    UnsafePath,
    NotInManifest,
    InvalidRange,
    HashMismatch,
    UnreadableFile,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DroppedLocator {
    pub locator: Locator,
    pub reason: DropReason,
}

/// Reads against one trusted snapshot manifest (relative path -> file SHA-256).
/// The opened repository directory anchors all subsequent lookups.
pub struct LocatorValidator<'a> {
    root: File,
    manifest: &'a BTreeMap<String, String>,
    dropped: Vec<DroppedLocator>,
}

impl<'a> LocatorValidator<'a> {
    pub fn new(root: &Path, manifest: &'a BTreeMap<String, String>) -> io::Result<Self> {
        let root = open(
            root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Self {
            root: root.into(),
            manifest,
            dropped: Vec::new(),
        })
    }

    pub fn dropped(&self) -> &[DroppedLocator] {
        &self.dropped
    }

    /// Only returns the exact text that passed validation, from the same read.
    pub fn read(&mut self, locator: &Locator) -> Option<String> {
        match self.checked_text(locator) {
            Ok(text) => Some(text),
            Err(reason) => {
                self.dropped.push(DroppedLocator {
                    locator: locator.clone(),
                    reason,
                });
                None
            }
        }
    }

    /// The whole text of a manifest unit, read through the path, manifest and
    /// unit-hash checks of `read`. Engine adapters build locators from it for
    /// the byte ranges an engine reports. A failure is returned, not recorded.
    pub fn unit_source(&self, path: &str) -> Result<String, DropReason> {
        if !is_repository_path(path) {
            return Err(DropReason::UnsafePath);
        }
        let unit_hash = self.manifest.get(path).ok_or(DropReason::NotInManifest)?;
        let mut file = self.open_file(path)?;
        let mut source = String::new();
        file.read_to_string(&mut source)
            .map_err(|_| DropReason::UnreadableFile)?;
        if content_sha256(source.as_bytes()) != *unit_hash {
            return Err(DropReason::HashMismatch);
        }
        Ok(source)
    }

    fn checked_text(&self, locator: &Locator) -> Result<String, DropReason> {
        let source = self.unit_source(&locator.path)?;
        let range = locator.start_byte..locator.end_byte;
        let actual = Locator::from_source(&locator.path, &source, range.clone())
            .ok_or(DropReason::InvalidRange)?;
        if (actual.sl, actual.sc, actual.el, actual.ec)
            != (locator.sl, locator.sc, locator.el, locator.ec)
        {
            return Err(DropReason::InvalidRange);
        }
        if actual.content_sha256 != locator.content_sha256 {
            return Err(DropReason::HashMismatch);
        }
        Ok(source[range].to_owned())
    }

    // Open each component relative to an already-open directory. A path swap
    // between a filesystem check and the read cannot redirect it via a symlink.
    fn open_file(&self, path: &str) -> Result<File, DropReason> {
        let mut parent = None;
        let mut parts = path.split('/').peekable();
        while let Some(name) = parts.next() {
            let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
            if parts.peek().is_some() {
                flags |= OFlags::DIRECTORY;
            }
            let file = File::from(
                openat(
                    parent.as_ref().unwrap_or(&self.root),
                    name,
                    flags,
                    Mode::empty(),
                )
                .map_err(|err| match err {
                    Errno::LOOP | Errno::NOTDIR => DropReason::UnsafePath,
                    _ => DropReason::UnreadableFile,
                })?,
            );
            parent = Some(file);
        }
        let file = parent.ok_or(DropReason::UnsafePath)?;
        if !file
            .metadata()
            .map_err(|_| DropReason::UnreadableFile)?
            .is_file()
        {
            return Err(DropReason::UnreadableFile);
        }
        Ok(file)
    }
}
