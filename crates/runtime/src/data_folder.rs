use rustix::fs::{Mode, OFlags, mkdirat, open, openat};
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

fn check_private(entry: &fs::Metadata, name: &str, uid: u32) -> io::Result<()> {
    if entry.uid() != uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("wrong owner of {name}"),
        ));
    }
    if entry.mode() & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{name} is writable by group or others"),
        ));
    }
    Ok(())
}

pub(crate) fn check_private_file(file: &fs::File, name: &str) -> io::Result<()> {
    check_private(
        &file.metadata()?,
        name,
        nix::unistd::Uid::effective().as_raw(),
    )?;
    #[cfg(target_os = "macos")]
    {
        use exacl::Perm;
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let path = rustix::fs::getpath(file)?;
        let acl = exacl::getfacl(OsStr::from_bytes(path.to_bytes()), None)?;
        let writes = Perm::WRITE
            | Perm::APPEND
            | Perm::DELETE
            | Perm::DELETE_CHILD
            | Perm::WRITEATTR
            | Perm::WRITEEXTATTR
            | Perm::WRITESECURITY
            | Perm::CHOWN;
        if acl
            .iter()
            .any(|entry| entry.allow && entry.perms.intersects(writes))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{name} has a write-granting ACL"),
            ));
        }
    }
    Ok(())
}

fn ensure_outside_repository(path: &Path, root: &fs::Metadata) -> io::Result<()> {
    // Compare directory identities as macOS volumes can be case-insensitive.
    for ancestor in path.ancestors() {
        match fs::metadata(ancestor) {
            Ok(item) if (item.dev(), item.ino()) == (root.dev(), root.ino()) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "data folder inside analysed repository",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct DataFolder {
    path: PathBuf,
    pub(crate) repository: PathBuf,
    pub(crate) directory: fs::File,
    pub(crate) repository_directory: fs::File,
}

impl DataFolder {
    /// Open or initialize the M1 macOS data folder for one analysed repository.
    pub fn open(repository: &Path) -> io::Result<Self> {
        // HOME can be set by the invoking command. Only the account database
        // selects the location from which AppIntel accepts grants.
        let home = nix::unistd::User::from_uid(nix::unistd::Uid::effective())?
            .map(|account| account.dir)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "no absolute user home directory")
            })?;
        Self::open_in(&home.join("Library/Application Support"), repository)
    }

    /// Open in a platform directory supplied by the trusted host. CLI entry points use `open`.
    pub fn open_in(platform: &Path, repository: &Path) -> io::Result<Self> {
        let dir_flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let repository = repository.canonicalize()?;
        let repository_directory = fs::File::from(open(&repository, dir_flags, Mode::empty())?);
        let root = repository_directory.metadata()?;
        let path = platform.join("appintel");
        ensure_outside_repository(&path, &root)?;
        for component in platform.ancestors() {
            if component.is_symlink() {
                ensure_outside_repository(&component.canonicalize()?, &root)?;
            }
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(platform)?;
        let platform = platform.canonicalize()?;
        ensure_outside_repository(&platform, &root)?;
        let parent = open(&platform, dir_flags, Mode::empty())?;
        let created = match mkdirat(&parent, "appintel", Mode::RWXU) {
            Ok(()) => true,
            Err(rustix::io::Errno::EXIST) => false,
            Err(error) => return Err(error.into()),
        };
        let path = platform.join("appintel");
        let file = fs::File::from(openat(&parent, "appintel", dir_flags, Mode::empty())?);
        let folder = Self {
            path,
            directory: file,
            repository,
            repository_directory,
        };
        folder.validate(created)?;
        Ok(folder)
    }

    fn validate(&self, create_marker: bool) -> io::Result<()> {
        let file = &self.directory;
        let opened = file.metadata()?;
        let current = fs::symlink_metadata(&self.path)?;
        if (opened.dev(), opened.ino()) != (current.dev(), current.ino()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "data folder was replaced",
            ));
        }
        check_private_file(file, "data folder")?;
        if opened.mode() & 0o777 != 0o700 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "data folder requires mode 0700",
            ));
        }
        let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        if create_marker {
            flags |= OFlags::CREATE | OFlags::EXCL;
        }
        let marker_file = fs::File::from(
            openat(file, ".appintel-data", flags, Mode::RUSR | Mode::WUSR).map_err(|error| {
                io::Error::new(
                    io::Error::from(error).kind(),
                    format!("data folder marker: {error}"),
                )
            })?,
        );
        let marker = marker_file.metadata()?;
        check_private_file(&marker_file, "marker")?;
        if !marker.is_file() || marker.nlink() != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid data folder marker",
            ));
        }
        Ok(())
    }

    /// The canonical analysed repository root, as engines are given it.
    pub fn repository(&self) -> &Path {
        &self.repository
    }

    /// Revalidate the directory immediately before opening store or scratch files.
    pub fn path(&self) -> io::Result<&Path> {
        self.validate(false)?;
        Ok(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn refuses_data_inside_repository_through_platform_alias_before_creating_it() {
        use std::os::unix::fs::symlink;
        let repository = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let alias = outside.path().join("alias");
        symlink(repository.path(), &alias).unwrap();
        assert_eq!(
            DataFolder::open_in(&alias, repository.path())
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!repository.path().join("appintel").exists());
    }

    #[test]
    fn refuses_existing_folder_without_marker_without_repair() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let path = platform.path().join("appintel");
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let error = DataFolder::open_in(platform.path(), repository.path()).unwrap_err();
        assert!(error.to_string().contains("marker"), "{error}");
        assert!(!path.join(".appintel-data").exists());
    }

    #[test]
    fn refuses_group_or_other_write_on_folder_or_marker() {
        use std::os::unix::fs::PermissionsExt;
        let repository = tempdir().unwrap();
        for (entry, mode) in [
            ("", 0o720),
            ("", 0o702),
            (".appintel-data", 0o620),
            (".appintel-data", 0o602),
        ] {
            let platform = tempdir().unwrap();
            let open = || DataFolder::open_in(platform.path(), repository.path());
            let folder = open().unwrap();
            fs::set_permissions(
                folder.path().unwrap().join(entry),
                fs::Permissions::from_mode(mode),
            )
            .unwrap();
            assert_eq!(open().unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn refuses_foreign_owner_for_directory_and_marker() {
        // System-owned fixtures exercise the ownership check without privileged chown.
        let uid = nix::unistd::Uid::effective().as_raw();
        for (name, path) in [("data folder", "/"), ("marker", "/bin/sh")] {
            let metadata = fs::metadata(path).unwrap();
            let other_user = if metadata.uid() == uid { uid + 1 } else { uid };
            let error = check_private(&metadata, name, other_user).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            assert!(error.to_string().contains("owner"));
        }
    }

    #[test]
    fn refuses_linked_data_folder_and_linked_marker() {
        use std::os::unix::fs::symlink;
        let repository = tempdir().unwrap();
        let platform = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let other_platform = tempdir().unwrap();
        symlink(
            folder.path().unwrap(),
            other_platform.path().join("appintel"),
        )
        .unwrap();
        assert!(DataFolder::open_in(other_platform.path(), repository.path()).is_err());

        let marker = folder.path().unwrap().join(".appintel-data");
        let linked = repository.path().join("linked");
        fs::hard_link(&marker, &linked).unwrap();
        assert!(DataFolder::open_in(platform.path(), repository.path()).is_err());
        fs::remove_file(&marker).unwrap();
        symlink(&linked, &marker).unwrap();
        assert!(DataFolder::open_in(platform.path(), repository.path()).is_err());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn refuses_write_granted_by_acl_on_folder_or_marker() {
        use std::process::Command;
        let repository = tempdir().unwrap();
        for entry in ["", ".appintel-data"] {
            let platform = tempdir().unwrap();
            let open = || DataFolder::open_in(platform.path(), repository.path());
            let folder = open().unwrap();
            let status = Command::new("/bin/chmod")
                .args(["+a", "group:everyone allow write"])
                .arg(folder.path().unwrap().join(entry))
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(open().unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn rechecks_the_marker_before_loading_trusted_configuration() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        fs::remove_file(folder.path().unwrap().join(".appintel-data")).unwrap();
        assert!(folder.configuration().is_err());
    }

    #[test]
    fn refuses_a_replaced_data_folder_before_returning_the_store_path() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let original = platform.path().join("appintel");
        fs::rename(&original, repository.path().join("moved")).unwrap();
        fs::create_dir(&original).unwrap();
        assert!(folder.path().is_err());
        assert!(folder.configuration().is_err());
    }

    #[test]
    fn refuses_data_folder_that_is_no_longer_private() {
        use std::os::unix::fs::PermissionsExt;
        let repository = tempdir().unwrap();
        let platform = tempdir().unwrap();
        let open = || DataFolder::open_in(platform.path(), repository.path());
        let folder = open().unwrap();
        fs::set_permissions(folder.path().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(open().unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn refuses_repository_controlled_platform_link_to_an_external_directory() {
        use std::os::unix::fs::symlink;
        let repository = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let alias = repository.path().join("data");
        symlink(outside.path(), &alias).unwrap();
        assert!(DataFolder::open_in(&alias, repository.path()).is_err());
        assert!(!outside.path().join("appintel").exists());
    }

    #[test]
    fn creates_and_reopens_a_private_marked_data_folder() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let open = || DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let folder = open();
        assert_eq!(
            fs::metadata(folder.path().unwrap()).unwrap().mode() & 0o777,
            0o700
        );
        assert!(folder.path().unwrap().join(".appintel-data").is_file());
        assert_eq!(open().path().unwrap(), folder.path().unwrap());
    }
}
