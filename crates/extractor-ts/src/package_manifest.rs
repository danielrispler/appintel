//! npm package declarations, with evidence anchored to the manifest section.
use crate::walker::{ARTIFACT_LIMIT, is_hidden, read_limited};
use appintel_model::{
    Capability, CapabilityDeclaration, Extraction, Extractor, Fact, FactKey, Locator,
    ParseManifestRecord, ParseStatus, SupportLevel,
};
use serde_json::value::RawValue;
use std::{collections::BTreeMap, io, path::Path};

/// The npm `package.json` parser (an artifact extractor).
pub struct PackageManifest;

pub(crate) const DEPENDENCY_FIELDS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

impl Extractor for PackageManifest {
    fn name(&self) -> &str {
        "package-json"
    }

    fn fingerprint(&self) -> String {
        crate::VERSION.into()
    }

    fn declaration(&self) -> CapabilityDeclaration {
        CapabilityDeclaration {
            languages: vec!["json".into()],
            frameworks: vec![],
            support: BTreeMap::from([(
                Capability::Configuration,
                SupportLevel::Partial {
                    gaps: vec!["package.json declarations only; lockfiles are not read".into()],
                },
            )]),
        }
    }

    fn extract(&self, root: &Path, repository: &str) -> io::Result<Extraction> {
        let mut extraction = Extraction {
            facts: vec![],
            manifest: vec![],
        };
        crate::walk_files(root, |path, file| {
            if path.file_name().is_none_or(|name| name != "package.json") || is_hidden(path) {
                return Ok(());
            }
            let path = path
                .to_str()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 path"))?;
            let status = match read_limited(file, ARTIFACT_LIMIT) {
                Err(_) => ParseStatus::ParseError,
                // Too large to read (threat model section 11).
                Ok(None) => ParseStatus::Excluded,
                Ok(Some(source)) => {
                    match serde_json::from_str::<BTreeMap<String, &RawValue>>(&source) {
                        Ok(fields) => {
                            record_manifest(
                                repository,
                                path,
                                &source,
                                &fields,
                                &mut extraction.facts,
                            );
                            ParseStatus::Parsed
                        }
                        Err(_) => ParseStatus::ParseError,
                    }
                }
            };
            extraction.manifest.push(ParseManifestRecord {
                repo: repository.into(),
                path: path.into(),
                status,
            });
            Ok(())
        })?;
        Ok(extraction)
    }
}

fn record_manifest(
    repository: &str,
    path: &str,
    source: &str,
    fields: &BTreeMap<String, &RawValue>,
    facts: &mut Vec<Fact>,
) {
    let mut record = |fragment: &str, keys: Vec<FactKey>| {
        // RawValue borrows the original JSON, so this locates the exact fragment.
        let start = fragment.as_ptr() as usize - source.as_ptr() as usize;
        if let Some(unit) = Locator::from_source(path, source, start..start + fragment.len()) {
            facts.extend(keys.into_iter().map(|key| Fact {
                repo: repository.into(),
                unit: unit.clone(),
                function: None,
                key,
                attrs: Default::default(),
            }));
        }
    };

    // A nested package root is a service even without a name (spec #110);
    // the repository's root manifest is one only when it names a package.
    let name = fields
        .get("name")
        .and_then(|raw| serde_json::from_str::<String>(raw.get()).ok())
        .filter(|name| npm_name(name).is_some());
    if name.is_some() || path.contains('/') {
        record(
            source,
            vec![FactKey::WorkspacePackage {
                name: name.unwrap_or_default().into(),
            }],
        );
    }

    for field in DEPENDENCY_FIELDS {
        let Some(section) = fields.get(field).map(|raw| raw.get()) else {
            continue;
        };
        let Ok(dependencies) = serde_json::from_str::<BTreeMap<String, &RawValue>>(section) else {
            continue;
        };
        let keys = dependencies
            .into_iter()
            .filter_map(|(name, raw)| {
                let specifier = serde_json::from_str::<String>(raw.get()).ok()?;
                let purl = npm_purl(&name, &specifier)?;
                Some(FactKey::PackageDependency { purl: purl.into() })
            })
            .collect();
        record(section, keys);
    }
}

fn npm_name(name: &str) -> Option<String> {
    fn valid(part: &str) -> bool {
        !part.is_empty()
            && !part.starts_with(['.', '_'])
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
    }

    if let Some(scoped) = name.strip_prefix('@') {
        let (scope, package) = scoped.split_once('/')?;
        if !valid(scope) || !valid(package) {
            return None;
        }
        Some(format!("%40{scope}/{package}"))
    } else {
        if !valid(name) {
            return None;
        }
        Some(name.into())
    }
}

fn npm_purl(name: &str, specifier: &str) -> Option<String> {
    let mut purl = format!("pkg:npm/{}", npm_name(name)?);
    // A manifest range, tag, path or URL does not tell us the installed version.
    if let Ok(version) = semver::Version::parse(specifier.trim()) {
        purl.push('@');
        purl.push_str(&version.to_string().replace('+', "%2B"));
    }
    Some(purl)
}
