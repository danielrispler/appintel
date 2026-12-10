use rustix::fs::{AtFlags, Mode, OFlags, fchmod, mkdirat, openat, renameat, unlinkat};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Seek},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use crate::DataFolder;

/// A pinned external tool release: one executable asset and its SHA-256.
pub struct Pin<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub url: &'a str,
    pub sha256: &'a str,
}

/// The official Opengrep v2.1.0 macOS arm64 release asset (decision 0015).
/// The pin is compiled into AppIntel; no configuration file can change it.
pub const OPENGREP: Pin<'static> = Pin {
    name: "opengrep",
    version: "2.1.0",
    url: "https://github.com/opengrep/opengrep/releases/download/v2.1.0/opengrep_osx_arm64",
    sha256: "0beb60121c3f1702c0aee34c0a7ca02599902f16676f54e4a95f317838f19bdd",
};

fn sha256(file: &mut fs::File) -> io::Result<String> {
    file.rewind()?;
    let mut hasher = Sha256::new();
    io::copy(file, &mut hasher)?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Download `url` into `file` with the system curl. The child gets a cleared
/// environment, so the API key and proxy or curl settings never reach it.
fn download(url: &str, file: &fs::File) -> io::Result<()> {
    let output = Command::new("/usr/bin/curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--proto",
            "=http,https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            // The real asset is about 175 MB.
            "--max-time",
            "900",
            "--max-filesize",
            "536870912",
            "--",
            url,
        ])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "download failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

fn mismatch(pin: &Pin, found: &str, actual: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "{} {} checksum mismatch: expected sha256 {}, {found} {actual}",
            pin.name, pin.version, pin.sha256
        ),
    )
}

impl DataFolder {
    fn tools_folder(&self) -> io::Result<fs::File> {
        self.path()?;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let tools = fs::File::from(openat(&self.directory, "tools", flags, Mode::empty())?);
        crate::data_folder::check_private_file(&tools, "tools folder")?;
        Ok(tools)
    }

    /// Return the installed pinned release after checking its SHA-256 again.
    /// Analysis uses this and never touches the network: a missing tool is
    /// `NotFound`, and a changed one is refused rather than replaced.
    pub fn verified_tool(&self, pin: &Pin) -> io::Result<PathBuf> {
        let tools = self.tools_folder()?;
        let name = format!("{}-{}", pin.name, pin.version);
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let mut file = fs::File::from(openat(&tools, &name, flags, Mode::empty())?);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{name} must be a regular file with a single link"),
            ));
        }
        crate::data_folder::check_private_file(&file, &name)?;
        let actual = sha256(&mut file)?;
        if actual != pin.sha256 {
            return Err(mismatch(pin, "installed", &actual));
        }
        Ok(self.path()?.join("tools").join(name))
    }

    /// Install the pinned release into `tools/` in the data folder, or reuse a
    /// verified install without the network. The download goes to a
    /// non-executable temporary file beside its destination, and only a file
    /// whose SHA-256 matches the pin is made executable and renamed into place.
    pub fn ensure_tool(&self, pin: &Pin) -> io::Result<PathBuf> {
        match self.verified_tool(pin) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            reused => return reused,
        }
        let data = self.path()?.to_owned();
        match mkdirat(&self.directory, "tools", Mode::RWXU) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(error) => return Err(error.into()),
        }
        let tools = self.tools_folder()?;
        let name = format!("{}-{}", pin.name, pin.version);
        let partial = format!(".{name}.partial");
        // A partial file is left only by an interrupted install.
        match unlinkat(&tools, &partial, AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(error) => return Err(error.into()),
        }
        let mut file = fs::File::from(openat(
            &tools,
            &partial,
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?);
        let installed = download(pin.url, &file).and_then(|()| {
            let actual = sha256(&mut file)?;
            if actual != pin.sha256 {
                return Err(mismatch(pin, "downloaded", &actual));
            }
            fchmod(&file, Mode::RUSR | Mode::XUSR)?;
            file.sync_all()?;
            renameat(&tools, &partial, &tools, &name)?;
            tools.sync_all()
        });
        if installed.is_err() {
            let _ = unlinkat(&tools, &partial, AtFlags::empty());
        }
        installed?;
        Ok(data.join("tools").join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        net::TcpListener,
        os::unix::fs::{DirBuilderExt, MetadataExt},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    use tempfile::tempdir;

    const RELEASE: &[u8] = b"#!/bin/sh\necho fake opengrep\n";
    // SHA-256 of RELEASE, computed independently with `shasum -a 256`.
    const RELEASE_SHA256: &str = "745894b02effc59e56e01feb188f18578f350012d7305ac6b54027ae5a865dff";

    /// Serve `body` with `status` to every request on a local port and count the requests.
    fn serve(status: &'static str, body: &'static [u8]) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/opengrep", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = requests.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                counter.fetch_add(1, Ordering::SeqCst);
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    request.push(byte[0]);
                }
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        (url, requests)
    }

    fn pin(url: &str) -> Pin<'_> {
        Pin {
            name: "opengrep",
            version: "2.1.0",
            url,
            sha256: RELEASE_SHA256,
        }
    }

    #[test]
    fn installs_a_verified_release_as_an_owner_only_executable() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let (url, requests) = serve("200 OK", RELEASE);
        let path = folder.ensure_tool(&pin(&url)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), RELEASE);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o500);
        assert!(path.starts_with(folder.path().unwrap()));
        assert_eq!(requests.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn refuses_a_tampered_or_failed_download_and_leaves_nothing_installed() {
        const TAMPERED: &[u8] = b"#!/bin/sh\necho evil opengrep\n";
        const TAMPERED_SHA256: &str =
            "502665b114336487520c74cf167b5412bed1f6f6bdf07b1679975282611ba489";
        for (status, body, kind) in [
            ("200 OK", TAMPERED, io::ErrorKind::InvalidData),
            ("404 Not Found", RELEASE, io::ErrorKind::Other),
        ] {
            let platform = tempdir().unwrap();
            let repository = tempdir().unwrap();
            let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
            let (url, _) = serve(status, body);
            let error = folder.ensure_tool(&pin(&url)).unwrap_err();
            assert_eq!(error.kind(), kind, "{error}");
            if kind == io::ErrorKind::InvalidData {
                let message = error.to_string();
                assert!(message.contains("checksum mismatch"), "{message}");
                assert!(message.contains(TAMPERED_SHA256), "{message}");
            }
            let tools = folder.path().unwrap().join("tools");
            assert_eq!(fs::read_dir(tools).unwrap().count(), 0);
        }
    }

    #[test]
    fn reuses_a_verified_install_offline_and_analysis_never_downloads() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let (url, requests) = serve("200 OK", RELEASE);
        assert_eq!(
            folder.verified_tool(&pin(&url)).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        let installed = folder.ensure_tool(&pin(&url)).unwrap();
        // Unreachable: port 9 on loopback has no listener.
        let offline = pin("http://127.0.0.1:9/opengrep");
        assert_eq!(folder.ensure_tool(&offline).unwrap(), installed);
        assert_eq!(folder.verified_tool(&offline).unwrap(), installed);
        assert_eq!(requests.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn refuses_an_installed_tool_changed_after_verification_without_replacing_it() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let (url, requests) = serve("200 OK", RELEASE);
        let installed = folder.ensure_tool(&pin(&url)).unwrap();
        fs::set_permissions(&installed, fs::Permissions::from_mode(0o700)).unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(&installed)
            .unwrap()
            .write_all(b"rm -rf ~\n")
            .unwrap();
        for error in [
            folder.verified_tool(&pin(&url)).unwrap_err(),
            folder.ensure_tool(&pin(&url)).unwrap_err(),
        ] {
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{error}");
        }
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        assert!(fs::read(&installed).unwrap().ends_with(b"rm -rf ~\n"));

        // A link to a verified copy elsewhere is not an install either.
        let elsewhere = repository.path().join("opengrep");
        fs::rename(&installed, &elsewhere).unwrap();
        fs::write(&elsewhere, RELEASE).unwrap();
        symlink(&elsewhere, &installed).unwrap();
        assert!(folder.verified_tool(&pin(&url)).is_err());
    }

    #[test]
    fn an_interrupted_download_does_not_block_the_next_install() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let tools = folder.path().unwrap().join("tools");
        fs::DirBuilder::new().mode(0o700).create(&tools).unwrap();
        fs::write(tools.join(".opengrep-2.1.0.partial"), b"#!/bin/sh\necho fa").unwrap();
        let (url, _) = serve("200 OK", RELEASE);
        let installed = folder.ensure_tool(&pin(&url)).unwrap();
        assert_eq!(fs::read(installed).unwrap(), RELEASE);
        assert_eq!(fs::read_dir(tools).unwrap().count(), 1);
    }
}
