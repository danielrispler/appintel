use serde::{Deserialize, Serialize};

/// The kinds of entity the analysis produces (model section 1). Stored and
/// exported as text, so a new kind needs no migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    File,
    /// A declaration in the repository that a call edge or import names.
    Symbol,
    /// A declaration in a package outside the repository.
    ExternalSymbol,
    Flow,
    /// A flow's destination operation built at run time (model section 4).
    SinkSite,
    Function,
    Endpoint,
    Service,
    /// A datastore, whose `DatastoreType` is stated separately.
    Datastore,
    ExternalHost,
    Package,
    DataField,
}

impl EntityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Symbol => "symbol",
            Self::ExternalSymbol => "external_symbol",
            Self::Flow => "flow",
            Self::SinkSite => "sink_site",
            Self::Function => "function",
            Self::Endpoint => "endpoint",
            Self::Service => "service",
            Self::Datastore => "datastore",
            Self::ExternalHost => "external_host",
            Self::Package => "package",
            Self::DataField => "data_field",
        }
    }
}

/// The type of a datastore (model section 1): "storage resource" is a
/// datastore with a type, not a kind of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatastoreType {
    Relational,
    Document,
    KeyValue,
    ObjectStore,
    FileVolume,
    SearchIndex,
}

impl DatastoreType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Relational => "relational",
            Self::Document => "document",
            Self::KeyValue => "key_value",
            Self::ObjectStore => "object_store",
            Self::FileVolume => "file_volume",
            Self::SearchIndex => "search_index",
        }
    }
}
