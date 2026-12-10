//! Evidence locators beside the code locator, and how each reads back
//! (`docs/knowledge/verification.md` section 6.1).
use crate::{Locator, content_sha256};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use std::{fmt, str::FromStr};

/// The origin of one evidence item: decision 0002's five, no combined origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    StaticObservation,
    RuntimeObservation,
    UserDeclaration,
    Documented,
    AiInference,
}

impl Origin {
    pub const ALL: [Origin; 5] = [
        Origin::StaticObservation,
        Origin::RuntimeObservation,
        Origin::UserDeclaration,
        Origin::Documented,
        Origin::AiInference,
    ];

    /// The stored and exported name.
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::StaticObservation => "static_observation",
            Origin::RuntimeObservation => "runtime_observation",
            Origin::UserDeclaration => "user_declaration",
            Origin::Documented => "documented",
            Origin::AiInference => "ai_inference",
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownOrigin(pub String);

impl fmt::Display for UnknownOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown evidence origin `{}`", self.0)
    }
}

impl std::error::Error for UnknownOrigin {}

impl FromStr for Origin {
    type Err = UnknownOrigin;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        (Origin::ALL.into_iter())
            .find(|origin| origin.as_str() == name)
            .ok_or_else(|| UnknownOrigin(name.into()))
    }
}

/// Where one evidence item points (`verification.md` section 6.1). Evidence
/// stores locators and hashes, never copies of what they point at.
///
/// A code locator keeps the wire shape M1 and M2 stored and exported, the
/// bare [`Locator`] object, so their stores and exports still read. Every
/// other variant is an object tagged by `kind`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvidenceLocator {
    Code(Locator),
    Declaration(DeclarationLocator),
    Document(DocumentLocator),
    Catalogue(CatalogueLocator),
}

impl EvidenceLocator {
    pub fn as_code(&self) -> Option<&Locator> {
        match self {
            EvidenceLocator::Code(locator) => Some(locator),
            _ => None,
        }
    }
}

impl From<Locator> for EvidenceLocator {
    fn from(locator: Locator) -> Self {
        EvidenceLocator::Code(locator)
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TaggedRef<'a> {
    Declaration(&'a DeclarationLocator),
    Document(&'a DocumentLocator),
    Catalogue(&'a CatalogueLocator),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Tagged {
    Declaration(DeclarationLocator),
    Document(DocumentLocator),
    Catalogue(CatalogueLocator),
}

impl Serialize for EvidenceLocator {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            EvidenceLocator::Code(locator) => locator.serialize(serializer),
            EvidenceLocator::Declaration(l) => TaggedRef::Declaration(l).serialize(serializer),
            EvidenceLocator::Document(l) => TaggedRef::Document(l).serialize(serializer),
            EvidenceLocator::Catalogue(l) => TaggedRef::Catalogue(l).serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for EvidenceLocator {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.get("kind").is_none() {
            return serde_json::from_value(value)
                .map(EvidenceLocator::Code)
                .map_err(D::Error::custom);
        }
        Ok(
            match serde_json::from_value(value).map_err(D::Error::custom)? {
                Tagged::Declaration(l) => EvidenceLocator::Declaration(l),
                Tagged::Document(l) => EvidenceLocator::Document(l),
                Tagged::Catalogue(l) => EvidenceLocator::Catalogue(l),
            },
        )
    }
}

/// Why a locator did not read back.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropReason {
    UnsafePath,
    NotInManifest,
    InvalidRange,
    HashMismatch,
    UnreadableFile,
    /// The source the locator names is not held: no supplied document with
    /// that hash, no stored context version or item.
    SourceUnavailable,
}

/// One item of an ingested business-context version (`business-context.md`
/// section 5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarationLocator {
    /// The item's hash, the key its redacted content is stored under.
    pub item_hash: String,
    /// The hash of the context version whose manifest lists the item.
    pub context_version: String,
}

impl DeclarationLocator {
    /// Reads the item back from the store: `manifest` is the stored item list
    /// of `context_version` and `content` the stored content under
    /// `item_hash`, each `None` when the store does not hold it. How the item
    /// hash is computed is the ingest's; this rule only requires that the
    /// version lists the item and that its content is still held.
    pub fn read_back(
        &self,
        manifest: Option<&[String]>,
        content: Option<&str>,
    ) -> Result<String, DropReason> {
        let manifest = manifest.ok_or(DropReason::SourceUnavailable)?;
        if !manifest.contains(&self.item_hash) {
            return Err(DropReason::NotInManifest);
        }
        content
            .map(str::to_owned)
            .ok_or(DropReason::SourceUnavailable)
    }
}

/// One entry of the provider catalogue that was loaded for the evaluation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogueLocator {
    /// Lowercase SHA-256 of the loaded catalogue.
    pub catalogue_sha256: String,
    pub entry_id: String,
}

impl CatalogueLocator {
    /// Reads the entry back from the loaded catalogue: `loaded_sha256` is its
    /// hash and `entry` what it holds under `entry_id`. A different catalogue
    /// never stands in, even when it holds the same id.
    pub fn read_back<'e, E>(
        &self,
        loaded_sha256: &str,
        entry: Option<&'e E>,
    ) -> Result<&'e E, DropReason> {
        if loaded_sha256 != self.catalogue_sha256 {
            return Err(DropReason::HashMismatch);
        }
        entry.ok_or(DropReason::NotInManifest)
    }
}

/// A quoted passage of a supplied document, such as the privacy notice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentLocator {
    /// Lowercase SHA-256 of the whole supplied file.
    pub document_sha256: String,
    /// Half-open UTF-8 byte range of the passage in the file.
    pub start_byte: usize,
    pub end_byte: usize,
    /// Lowercase SHA-256 of the passage's bytes.
    pub quote_sha256: String,
}

impl DocumentLocator {
    /// Reads the passage back from the supplied file the caller found by
    /// `document_sha256`. Returns only the exact passage that passed.
    pub fn read_back(&self, document: Option<&[u8]>) -> Result<String, DropReason> {
        let document = document.ok_or(DropReason::SourceUnavailable)?;
        if content_sha256(document) != self.document_sha256 {
            return Err(DropReason::HashMismatch);
        }
        // A range that splits a character is not valid UTF-8 at its edge.
        let passage = (document.get(self.start_byte..self.end_byte))
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .filter(|passage| !passage.is_empty())
            .ok_or(DropReason::InvalidRange)?;
        if content_sha256(passage.as_bytes()) != self.quote_sha256 {
            return Err(DropReason::HashMismatch);
        }
        Ok(passage.to_owned())
    }
}
