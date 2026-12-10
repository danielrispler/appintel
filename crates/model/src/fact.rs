use crate::Locator;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One stored E2 prediction. The class determines the required fields of its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub repo: String,
    pub unit: Locator,
    /// The function the fact's site lies in, or none for module-level code.
    /// Absent from the stored form when none, as M1 wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<FunctionKey>,
    #[serde(flatten)]
    pub key: FactKey,
    /// Supplementary extractor attributes, e.g. an outbound call's target route.
    pub attrs: Map<String, Value>,
}

/// A function's natural key (model section 1): repository, repository-relative
/// path and symbol path, the dotted path of the declaration inside its module
/// as the extractor names call-edge targets (`repo:<path>#<symbol>`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FunctionKey {
    pub repo: String,
    pub path: String,
    pub symbol: String,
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
    /// A declaration, by its dotted symbol path inside its module and its
    /// kind (`function`, `method`, `class`, `variable`, ...). It feeds the
    /// structural index only (model section 5) and never becomes a claim.
    Definition {
        symbol: KeyField,
        kind: KeyField,
    },
    /// A log or telemetry call that may receive data: `console`, pino, or an
    /// OpenTelemetry span or log attribute.
    LogSink {
        library: LogLibrary,
        operation: KeyField,
    },
    /// Request middleware with the route matchers it runs on. Next.js runs
    /// middleware without a matcher on every route, so `matchers` is empty
    /// then; a matcher not known statically is `unresolved`.
    Middleware {
        framework: Framework,
        matchers: Vec<KeyField>,
    },
    /// An authentication or authorisation check in front of an endpoint: the
    /// auth library's package and the call made.
    AccessGuard {
        package: KeyField,
        operation: KeyField,
    },
    /// A field a schema defines (model section 1): its container (a Prisma
    /// model or Drizzle table) and its path inside it, such as `$.email`.
    DataField {
        orm: Orm,
        container: KeyField,
        path: KeyField,
    },
    /// A value the redaction pass removed, by kind only (a secret rule's id or
    /// a personal-value kind such as `email`); the value is never kept.
    Redaction {
        kind: KeyField,
    },
    /// A docker-compose service. `image` is empty for a service that only
    /// builds from a context.
    ComposeService {
        name: KeyField,
        image: KeyField,
    },
    /// A database client definition: a Prisma `datasource` block or a Drizzle
    /// configuration. `provider` is its database provider or dialect as
    /// written, and `env` the environment variable holding the connection,
    /// empty when there is none.
    Datasource {
        orm: Orm,
        name: KeyField,
        provider: KeyField,
        env: KeyField,
    },
    /// A package manifest inside the repository, by its package name; empty
    /// for a nested package root whose manifest names no package.
    WorkspacePackage {
        name: KeyField,
    },
    /// A dependency a package manifest declares, by its purl.
    PackageDependency {
        purl: KeyField,
    },
    /// A relation whose rows are deleted with the row they reference: Prisma
    /// `onDelete: Cascade`, Drizzle `onDelete: 'cascade'`. `container` holds
    /// the relation `field` (`$.author`), and `references` is the container
    /// whose deletion cascades into it.
    CascadeRelation {
        orm: Orm,
        container: KeyField,
        field: KeyField,
        references: KeyField,
    },
    /// TLS certificate verification turned off in code, by the setting
    /// written: `rejectUnauthorized` (as `false`) or
    /// `NODE_TLS_REJECT_UNAUTHORIZED` (set to `0`).
    TlsVerificationDisabled {
        setting: KeyField,
    },
    /// A data field accessed directly in a log sink's arguments, such as
    /// `user.email` in `logger.info(user.email)`: the sink's library and
    /// operation, and the accessed property's path (`$.email`).
    LogFieldAccess {
        library: LogLibrary,
        operation: KeyField,
        path: KeyField,
    },
    /// A scheduled job: its schedule expression as written and what it runs,
    /// a route path for a Vercel cron, else the handler's call-edge target
    /// (`repo:<path>#<symbol>`).
    Schedule {
        scheduler: Scheduler,
        expression: KeyField,
        target: KeyField,
    },
    /// An expiry set on stored data, such as Redis `set(..., "EX", n)` or
    /// `expire(key, n)`: the client package, the call, and the expiry in
    /// seconds as a static value.
    ExpirySetting {
        package: KeyField,
        operation: KeyField,
        seconds: KeyField,
    },
    /// A static region literal passed to a catalogue client's constructor,
    /// such as `new S3Client({ region: "eu-central-1" })`. A region read from
    /// the environment is `unresolved`.
    ClientRegion {
        package: KeyField,
        region: KeyField,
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
pub enum LogLibrary {
    Console,
    Pino,
    Opentelemetry,
    Unresolved,
}

/// What runs a scheduled job: `vercel.json` crons, the `node-cron` or the
/// `cron` package.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheduler {
    VercelCron,
    NodeCron,
    Cron,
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
            Self::Definition { symbol, kind } => symbol.has_text() && kind.has_text(),
            Self::LogSink { library, operation } => {
                *library != LogLibrary::Unresolved && operation.has_text()
            }
            Self::Middleware {
                framework,
                matchers,
            } => *framework != Framework::Unresolved && matchers.iter().all(KeyField::has_text),
            Self::AccessGuard { package, operation } => package.has_text() && operation.has_text(),
            Self::DataField {
                orm,
                container,
                path,
            } => *orm != Orm::Unresolved && container.has_text() && path.has_text(),
            Self::Redaction { kind } => kind.has_text(),
            Self::ComposeService { name, image } => name.has_text() && image.value().is_some(),
            Self::Datasource {
                orm,
                name,
                provider,
                env,
            } => {
                *orm != Orm::Unresolved
                    && name.has_text()
                    && provider.has_text()
                    && env.value().is_some()
            }
            Self::WorkspacePackage { name } => name.value().is_some(),
            Self::PackageDependency { purl } => purl.has_text(),
            Self::CascadeRelation {
                orm,
                container,
                field,
                references,
            } => {
                *orm != Orm::Unresolved
                    && container.has_text()
                    && field.has_text()
                    && references.has_text()
            }
            Self::TlsVerificationDisabled { setting } => setting.has_text(),
            Self::LogFieldAccess {
                library,
                operation,
                path,
            } => *library != LogLibrary::Unresolved && operation.has_text() && path.has_text(),
            Self::Schedule {
                scheduler,
                expression,
                target,
            } => *scheduler != Scheduler::Unresolved && expression.has_text() && target.has_text(),
            Self::ExpirySetting {
                package,
                operation,
                seconds,
            } => package.has_text() && operation.has_text() && seconds.has_text(),
            Self::ClientRegion { package, region } => package.has_text() && region.has_text(),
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
