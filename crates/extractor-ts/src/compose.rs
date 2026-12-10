//! Static observations from standard Compose manifests.
use crate::walker::{ARTIFACT_LIMIT, is_hidden, read_limited};
use appintel_model::{
    Capability, CapabilityDeclaration, DatastoreType, Extraction, Extractor, Fact, FactKey,
    KeyField, Locator, ParseManifestRecord, ParseStatus, SupportLevel,
};
use saphyr::{LoadableYamlNode, MarkedYaml, SafelyIndex};
use serde_json::{Map, Value};
use std::{io, net::IpAddr, path::Path};

/// The docker-compose parser (an artifact extractor).
pub struct Compose;

pub fn is_compose_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            matches!(
                name,
                "compose.yaml" | "compose.yml" | "docker-compose.yaml" | "docker-compose.yml"
            )
        })
}

impl Extractor for Compose {
    fn name(&self) -> &str {
        "docker-compose"
    }

    fn fingerprint(&self) -> String {
        crate::VERSION.into()
    }

    fn declaration(&self) -> CapabilityDeclaration {
        CapabilityDeclaration {
            languages: vec!["yaml".into()],
            frameworks: vec![],
            support: [(
                Capability::Configuration,
                SupportLevel::Partial {
                    gaps: vec![
                        "Compose reads literal service declarations and ports from individual files; includes, merges and variable interpolation are not resolved".into(),
                        "Compose datastore types cover recognised image repositories".into(),
                    ],
                },
            )].into(),
        }
    }

    fn extract(&self, root: &Path, repository: &str) -> io::Result<Extraction> {
        let mut extraction = Extraction {
            facts: vec![],
            manifest: vec![],
        };
        crate::walk_files(root, |path, file| {
            if !is_compose_file(path) || is_hidden(path) {
                return Ok(());
            }
            let path = path
                .to_str()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 path"))?;
            let status = match read_limited(file, ARTIFACT_LIMIT) {
                // Too large to read (threat model section 11).
                Ok(None) => ParseStatus::Excluded,
                Ok(Some(source)) => match MarkedYaml::load_from_str(&source) {
                    Ok(documents) => {
                        for document in &documents {
                            record_services(
                                path,
                                repository,
                                &source,
                                document,
                                &mut extraction.facts,
                            );
                        }
                        ParseStatus::Parsed
                    }
                    Err(_) => ParseStatus::ParseError,
                },
                Err(_) => ParseStatus::ParseError,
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

fn record_services(
    path: &str,
    repository: &str,
    source: &str,
    document: &MarkedYaml<'_>,
    facts: &mut Vec<Fact>,
) {
    let Some(services) = document
        .get("services")
        .and_then(|node| node.data.as_mapping())
    else {
        return;
    };
    // YAML markers count Unicode characters. Locators use UTF-8 byte offsets.
    let offsets: Vec<_> = source
        .char_indices()
        .map(|(byte, _)| byte)
        .chain([source.len()])
        .collect();
    for (key, service) in services {
        let Some(name) = key.data.as_str().filter(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        }) else {
            continue;
        };
        if !service.data.is_mapping() {
            continue;
        }
        let Some((&start, &end)) = offsets
            .get(key.span.start.index())
            .zip(offsets.get(service.span.end.index()))
        else {
            continue;
        };
        let Some(unit) = Locator::from_source(path, source, start..end) else {
            continue;
        };
        let image = match service.get("image") {
            None => "".into(),
            Some(node) => node
                .data
                .as_str()
                .filter(|image| {
                    !image.is_empty()
                        && !image.starts_with('/')
                        && !image.contains("://")
                        && image
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"/:._-@".contains(&byte))
                })
                .map_or_else(KeyField::unresolved, KeyField::from),
        };
        let mut attrs = Map::new();
        if let Some(kind) = image.value().and_then(image_type) {
            attrs.insert("datastore_type".into(), kind.as_str().into());
        }
        if let Some(ports) = service
            .get("ports")
            .and_then(|node| node.data.as_sequence())
        {
            attrs.insert(
                "compose_ports".into(),
                Value::Array(ports.iter().filter_map(compose_port).collect()),
            );
        }
        facts.push(Fact {
            repo: repository.into(),
            unit,
            function: None,
            key: FactKey::ComposeService {
                name: name.into(),
                image,
            },
            attrs,
        });
    }
}

fn image_type(image: &str) -> Option<DatastoreType> {
    let repository = image.split('@').next()?;
    let tag = repository.rsplit('/').next()?.split_once(':');
    let repository = tag.map_or(repository, |(_, tag)| {
        &repository[..repository.len() - tag.len() - 1]
    });
    let repository = repository.strip_prefix("docker.io/").unwrap_or(repository);
    let repository = repository.strip_prefix("library/").unwrap_or(repository);
    Some(match repository {
        "postgres" | "mysql" | "mariadb" | "mcr.microsoft.com/mssql/server" => {
            DatastoreType::Relational
        }
        "mongo" => DatastoreType::Document,
        "redis" | "valkey/valkey" | "memcached" => DatastoreType::KeyValue,
        "minio/minio" | "quay.io/minio/minio" => DatastoreType::ObjectStore,
        "elasticsearch"
        | "docker.elastic.co/elasticsearch/elasticsearch"
        | "opensearchproject/opensearch" => DatastoreType::SearchIndex,
        _ => return None,
    })
}

fn port_number(text: &str) -> Option<Value> {
    if let Some((first, last)) = text.split_once('-') {
        let first = first.parse::<u16>().ok()?;
        let last = last.parse::<u16>().ok()?;
        return (first != 0 && first <= last).then(|| format!("{first}-{last}").into());
    }
    let number = text.parse::<u16>().ok()?;
    (number != 0).then(|| number.into())
}

fn yaml_port(node: &MarkedYaml<'_>) -> Option<Value> {
    if let Some(number) = node.data.as_integer() {
        let number = u16::try_from(number).ok()?;
        return (number != 0).then(|| number.into());
    }
    port_number(node.data.as_str()?)
}

fn compose_port(node: &MarkedYaml<'_>) -> Option<Value> {
    let (target, published, host, protocol) = if node.data.is_mapping() {
        (
            yaml_port(node.get("target")?)?,
            node.get("published").and_then(yaml_port),
            node.get("host_ip").and_then(|node| node.data.as_str()),
            node.get("protocol")
                .and_then(|node| node.data.as_str())
                .unwrap_or("tcp"),
        )
    } else if let Some(short) = node.data.as_str() {
        let (address, protocol) = short.split_once('/').unwrap_or((short, "tcp"));
        let mut parts = address.rsplitn(3, ':');
        (
            port_number(parts.next()?)?,
            parts.next().and_then(port_number),
            parts.next(),
            protocol,
        )
    } else {
        (yaml_port(node)?, None, None, "tcp")
    };
    if !matches!(protocol, "tcp" | "udp" | "sctp") {
        return None;
    }
    let mut port = Map::from_iter([
        ("target".into(), target),
        ("protocol".into(), protocol.into()),
    ]);
    if let Some(published) = published {
        port.insert("published".into(), published);
    }
    if let Some(host) = host {
        let host: IpAddr = host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse()
            .ok()?;
        port.insert("host_ip".into(), host.to_string().into());
    }
    Some(Value::Object(port))
}
