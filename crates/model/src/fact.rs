use crate::Locator;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One stored E2 prediction. The class determines the required fields of its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub repo: String,
    pub unit: Locator,
    #[serde(flatten)]
    pub key: FactKey,
    /// Supplementary extractor attributes, e.g. an outbound call's target route.
    pub attrs: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", content = "key", rename_all = "snake_case")]
pub enum FactKey {
    RouteHandler {
        framework: Framework,
        method: KeyField,
        path: KeyField,
    },
    ServerAction {
        name: KeyField,
    },
    OrmSite {
        orm: Orm,
        model: KeyField,
        op: OrmOperation,
    },
    EnvKey {
        name: KeyField,
    },
    OutboundCall {
        client: Client,
        package: KeyField,
        operation: KeyField,
    },
    CallEdge {
        target: KeyField,
    },
    ImportResolution {
        target: KeyField,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KeyField(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Framework {
    NextApp,
    Express,
    Unresolved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orm {
    Prisma,
    Drizzle,
    Unresolved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrmOperation {
    Create,
    Read,
    Update,
    Delete,
    Upsert,
    Raw,
    Unresolved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Client {
    Fetch,
    Axios,
    Sdk,
    Unresolved,
}

impl KeyField {
    const UNRESOLVED: &str = "unresolved";

    pub fn unresolved() -> Self {
        Self::UNRESOLVED.into()
    }

    pub fn value(&self) -> Option<&str> {
        (self.0 != Self::UNRESOLVED).then_some(self.0.as_str())
    }

    fn has_text(&self) -> bool {
        self.value().is_some_and(|s| !s.is_empty())
    }
}

impl<T: Into<String>> From<T> for KeyField {
    fn from(value: T) -> Self {
        Self(value.into())
    }
}

impl FactKey {
    /// Matches the E2 scorer's key eligibility, including the two fields where
    /// the empty string is meaningful for fetch.
    pub fn is_resolved(&self) -> bool {
        match self {
            Self::RouteHandler {
                framework,
                method,
                path,
            } => *framework != Framework::Unresolved && method.has_text() && path.has_text(),
            Self::ServerAction { name } | Self::EnvKey { name } => name.has_text(),
            Self::OrmSite { orm, model, op } => {
                *orm != Orm::Unresolved && model.has_text() && *op != OrmOperation::Unresolved
            }
            Self::OutboundCall {
                client,
                package,
                operation,
            } => {
                *client != Client::Unresolved
                    && package.value().is_some()
                    && operation.value().is_some()
            }
            Self::CallEdge { target } | Self::ImportResolution { target } => target.has_text(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeScope {
    SameFile,
    CrossFile,
    External,
}

impl FactKey {
    pub fn edge_scope(&self, caller_path: &str) -> Option<EdgeScope> {
        let Self::CallEdge { target } = self else {
            return None;
        };
        let target = target.value()?;
        if target.starts_with("ext:") {
            return Some(EdgeScope::External);
        }
        let path = target.strip_prefix("repo:")?.split('#').next()?;
        Some(if path == caller_path {
            EdgeScope::SameFile
        } else {
            EdgeScope::CrossFile
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseManifestRecord {
    pub repo: String,
    pub path: String,
    pub status: ParseStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParseStatus {
    Parsed,
    ParseError,
    Excluded,
}
