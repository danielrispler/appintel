use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::PathBuf,
};

use crate::DataFolder;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TrustedFile {
    repositories: BTreeMap<PathBuf, TrustedSettings>,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrustedSettings {
    pub egress_provider: Option<String>,
    pub allow_unsandboxed_engine: bool,
    pub approved_context_hash: Option<String>,
    pub approved_decision_hashes: Vec<String>,
    /// An absolute path to a provider catalogue that replaces the embedded one.
    pub provider_catalogue: Option<PathBuf>,
    /// Days after retrieval when a catalogue entry goes stale (default 365).
    pub catalogue_freshness_days: Option<u32>,
    /// The declarations file, when it is not in the repository's folder in
    /// the data folder (`business-context.md` section 7). An absolute path.
    pub declarations_file: Option<PathBuf>,
}

#[derive(Debug, Default)]
pub struct Configuration {
    pub trusted: TrustedSettings,
    pub ignored_repository_settings: Vec<&'static str>,
}

fn read_config(dir: &fs::File, name: &str, trusted: bool) -> io::Result<Option<String>> {
    use rustix::fs::{Mode, OFlags, openat};
    use std::{io::Read, os::unix::fs::MetadataExt};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fs::File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(error) => {
            return Err(io::Error::new(
                io::Error::from(error).kind(),
                format!("cannot open {name}: {error}"),
            ));
        }
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{name} must be a regular file with a single link"),
        ));
    }
    if trusted {
        crate::data_folder::check_private_file(&file, name)?;
    }
    let mut text = String::new();
    file.take(1024 * 1024 + 1).read_to_string(&mut text)?;
    if text.len() > 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{name} exceeds 1 MiB"),
        ));
    }
    Ok(Some(text))
}

impl DataFolder {
    /// Read the user's `config.toml` in the macOS data folder. Each table is
    /// named `[repositories."/absolute/canonical/repository/path"]`. Its optional
    /// keys are `egress_provider`, `allow_unsandboxed_engine`, `approved_context_hash`,
    /// `approved_decision_hashes`, `provider_catalogue` (an absolute path),
    /// `catalogue_freshness_days` and `declarations_file` (an absolute path).
    /// A missing table grants nothing.
    ///
    /// The repository's `.appintel.toml` can never populate these fields or pin
    /// a tool release (a `tools` key). Report
    /// only the recognized key names so untrusted values stay out of diagnostics.
    pub fn configuration(&self) -> io::Result<Configuration> {
        self.path()?;
        let trusted = match read_config(&self.directory, "config.toml", true)? {
            Some(text) => {
                let mut file: TrustedFile = toml::from_str(&text).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid trusted config.toml")
                })?;
                file.repositories
                    .remove(&self.repository)
                    .unwrap_or_default()
            }
            None => TrustedSettings::default(),
        };
        if trusted
            .egress_provider
            .as_ref()
            .is_some_and(|provider| provider.trim().is_empty())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "egress requires a named provider",
            ));
        }
        for (key, path) in [
            ("provider_catalogue", &trusted.provider_catalogue),
            ("declarations_file", &trusted.declarations_file),
        ] {
            if path.as_ref().is_some_and(|path| !path.is_absolute()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{key} must be an absolute path"),
                ));
            }
        }
        let mut ignored = BTreeSet::new();
        if let Some(text) = read_config(&self.repository_directory, ".appintel.toml", false)? {
            let table: toml::Table = toml::from_str(&text).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid repository .appintel.toml",
                )
            })?;
            collect_ignored(&toml::Value::Table(table), &mut ignored);
        }
        Ok(Configuration {
            trusted,
            ignored_repository_settings: ignored.into_iter().collect(),
        })
    }
}

fn collect_ignored(value: &toml::Value, ignored: &mut BTreeSet<&'static str>) {
    match value {
        toml::Value::Table(table) => {
            for key in [
                "allow_unsandboxed_engine",
                "approved_context_hash",
                "approved_decision_hashes",
                "catalogue_freshness_days",
                "declarations_file",
                "egress_provider",
                "provider_catalogue",
                // Tool pins are compiled into AppIntel (`OPENGREP`).
                "tools",
            ] {
                if table.contains_key(key) {
                    ignored.insert(key);
                }
            }
            for child in table.values() {
                collect_ignored(child, ignored);
            }
        }
        toml::Value::Array(items) => {
            for item in items {
                collect_ignored(item, ignored);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn missing_configuration_defaults_to_no_grants() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let config = folder.configuration().unwrap();
        assert!(config.trusted.egress_provider.is_none());
        assert!(!config.trusted.allow_unsandboxed_engine);
        assert!(config.trusted.approved_context_hash.is_none());
        assert!(config.trusted.approved_decision_hashes.is_empty());
        assert!(config.ignored_repository_settings.is_empty());
        assert!(!folder.path().unwrap().join("config.toml").exists());
    }

    #[test]
    fn loads_every_trusted_setting_only_for_the_named_repository() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let other = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let config = format!(
            r#"[repositories."{}"]
egress_provider = "anthropic"
allow_unsandboxed_engine = true
approved_context_hash = "context-digest"
approved_decision_hashes = ["decision-digest"]
declarations_file = "/private/context/shop.yaml"
"#,
            repository.path().canonicalize().unwrap().display()
        );
        fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
        let settings = folder.configuration().unwrap().trusted;
        assert_eq!(settings.egress_provider.as_deref(), Some("anthropic"));
        assert!(settings.allow_unsandboxed_engine);
        assert_eq!(
            settings.approved_context_hash.as_deref(),
            Some("context-digest")
        );
        assert_eq!(settings.approved_decision_hashes, ["decision-digest"]);
        assert_eq!(
            settings.declarations_file.as_deref(),
            Some(Path::new("/private/context/shop.yaml"))
        );
        let other = DataFolder::open_in(platform.path(), other.path()).unwrap();
        assert_eq!(
            other.configuration().unwrap().trusted,
            crate::TrustedSettings::default()
        );
    }

    #[test]
    fn repository_cannot_widen_any_trusted_setting_and_each_attempt_is_reported() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let keys = [
            "allow_unsandboxed_engine",
            "approved_context_hash",
            "approved_decision_hashes",
            "declarations_file",
            "egress_provider",
        ];
        let requests = r#"egress_provider = "anthropic"
declarations_file = "/elsewhere/context.yaml"
allow_unsandboxed_engine = true
approved_context_hash = "unapproved-context"
approved_decision_hashes = ["unapproved-decision"]"#;
        for header in ["", "[repositories.target]"] {
            fs::write(
                repository.path().join(".appintel.toml"),
                format!("{header}\n{requests}"),
            )
            .unwrap();
            let config = folder.configuration().unwrap();
            assert_eq!(config.trusted, crate::TrustedSettings::default());
            assert_eq!(config.ignored_repository_settings, keys);
        }
    }

    #[test]
    fn repository_cannot_replace_existing_grants_or_append_decision_hashes() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let approved = "a".repeat(64);
        let proposed = "b".repeat(64);
        let trusted = format!(
            r#"[repositories."{}"]
egress_provider = "anthropic"
approved_context_hash = "{approved}"
approved_decision_hashes = ["{approved}"]
"#,
            repository.path().canonicalize().unwrap().display()
        );
        fs::write(folder.path().unwrap().join("config.toml"), trusted).unwrap();
        let requests = format!(
            r#"egress_provider = "another-provider"
approved_context_hash = "{proposed}"
approved_decision_hashes = ["{approved}", "{proposed}"]
allow_unsandboxed_engine = true"#
        );
        fs::write(repository.path().join(".appintel.toml"), requests).unwrap();
        let config = folder.configuration().unwrap();
        assert_eq!(config.trusted.egress_provider.as_deref(), Some("anthropic"));
        assert!(!config.trusted.allow_unsandboxed_engine);
        assert_eq!(
            config.trusted.approved_context_hash.as_ref(),
            Some(&approved)
        );
        assert_eq!(config.trusted.approved_decision_hashes, [approved]);
    }

    #[test]
    fn refuses_links_between_trusted_and_repository_configuration() {
        use std::os::unix::fs::symlink;
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let trusted = folder.path().unwrap().join("config.toml");
        let repo = repository.path().join(".appintel.toml");
        fs::write(&repo, "").unwrap();
        symlink(&repo, &trusted).unwrap();
        assert!(folder.configuration().is_err());
        fs::remove_file(&trusted).unwrap();
        fs::hard_link(&repo, &trusted).unwrap();
        assert!(folder.configuration().is_err());
        fs::remove_file(&repo).unwrap();
        symlink(&trusted, &repo).unwrap();
        assert!(folder.configuration().is_err());
    }

    #[test]
    fn repository_cannot_pin_a_tool_release_and_the_attempt_is_reported() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        fs::write(
            repository.path().join(".appintel.toml"),
            r#"[tools.opengrep]
version = "9.9.9"
url = "https://example.invalid/opengrep"
sha256 = "502665b114336487520c74cf167b5412bed1f6f6bdf07b1679975282611ba489"
"#,
        )
        .unwrap();
        let config = folder.configuration().unwrap();
        assert_eq!(config.ignored_repository_settings, ["tools"]);
    }

    #[test]
    fn the_catalogue_path_and_freshness_come_from_trusted_configuration_only() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        fs::write(
            repository.path().join(".appintel.toml"),
            "provider_catalogue = \"/repository/catalogue.json\"\ncatalogue_freshness_days = 9999\n",
        )
        .unwrap();
        let config = folder.configuration().unwrap();
        assert_eq!(config.trusted, crate::TrustedSettings::default());
        assert_eq!(
            config.ignored_repository_settings,
            ["catalogue_freshness_days", "provider_catalogue"]
        );
        let stanza = format!(
            r#"[repositories."{}"]
provider_catalogue = "/trusted/catalogue.json"
catalogue_freshness_days = 30
"#,
            repository.path().canonicalize().unwrap().display()
        );
        fs::write(folder.path().unwrap().join("config.toml"), stanza).unwrap();
        let trusted = folder.configuration().unwrap().trusted;
        assert_eq!(
            trusted.provider_catalogue.as_deref(),
            Some(std::path::Path::new("/trusted/catalogue.json"))
        );
        assert_eq!(trusted.catalogue_freshness_days, Some(30));
    }

    #[test]
    fn a_relative_catalogue_path_is_refused() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let stanza = format!(
            r#"[repositories."{}"]
provider_catalogue = "catalogue.json"
"#,
            repository.path().canonicalize().unwrap().display()
        );
        fs::write(folder.path().unwrap().join("config.toml"), stanza).unwrap();
        assert_eq!(
            folder.configuration().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn a_trusted_declarations_file_must_be_an_absolute_path() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let stanza = format!(
            r#"[repositories."{}"]
declarations_file = "context.yaml"
"#,
            repository.path().canonicalize().unwrap().display()
        );
        fs::write(folder.path().unwrap().join("config.toml"), stanza).unwrap();
        assert_eq!(
            folder.configuration().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn trusted_egress_requires_a_named_provider() {
        let platform = tempdir().unwrap();
        let repository = tempdir().unwrap();
        let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
        let stanza = format!(
            r#"[repositories."{}"]
egress_provider = "  "
"#,
            repository.path().canonicalize().unwrap().display()
        );
        fs::write(folder.path().unwrap().join("config.toml"), stanza).unwrap();
        assert_eq!(
            folder.configuration().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
