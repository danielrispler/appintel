// Resolve only entries enumerated in this checkout. In particular, automatic
// tsconfig discovery must stop at its root, even for a broken relative import.
use oxc_resolver::{FileMetadata, FileSystem, ResolveError};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};
#[derive(Default)]
pub struct Checkout(HashMap<PathBuf, bool>);
impl Checkout {
    pub fn from_files(root: &Path, files: &[String]) -> Self {
        let mut entries = HashMap::new();
        entries.insert(root.to_owned(), false);
        for f in files {
            let path = root.join(f);
            entries.insert(path.clone(), true);
            for p in path.ancestors().skip(1) {
                if entries.insert(p.to_owned(), false).is_some() {
                    break;
                }
            }
        }
        Self(entries)
    }
    fn file(&self, p: &Path) -> io::Result<&Path> {
        self.0
            .get_key_value(p)
            .filter(|(_, is_file)| **is_file)
            .map(|(path, _)| path.as_path())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}
impl FileSystem for Checkout {
    fn new() -> Self {
        Self::default()
    }
    fn read(&self, p: &Path) -> io::Result<Vec<u8>> {
        fs::read(self.file(p)?)
    }
    fn read_to_string(&self, p: &Path) -> io::Result<String> {
        fs::read_to_string(self.file(p)?)
    }
    fn metadata(&self, p: &Path) -> io::Result<FileMetadata> {
        self.0
            .get(p)
            .map(|f| FileMetadata::new(*f, !f, false))
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
    fn symlink_metadata(&self, p: &Path) -> io::Result<FileMetadata> {
        self.metadata(p)
    }
    fn read_link(&self, _: &Path) -> Result<PathBuf, ResolveError> {
        Err(io::Error::from(io::ErrorKind::NotFound).into())
    }
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        self.0
            .get_key_value(p)
            .map(|(k, _)| k.clone())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}
