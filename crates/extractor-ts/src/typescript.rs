//! The TypeScript extractor behind the extractor interface (decision 0010),
//! with its capability declaration (`extractors-and-language-coverage.md`
//! section 3). The artifact parsers ([`crate::PackageManifest`],
//! [`crate::Compose`]) are separate extractors that analysis drives itself.
use appintel_model::{
    Capability, CapabilityDeclaration, Extraction, Extractor, FrameworkSupport, SupportLevel,
};
use std::{io, path::Path};

/// Extracts TypeScript and JavaScript. `excludes` are regular expressions
/// over repository-relative paths, as for [`crate::extract`]; `providers` is
/// the loaded provider catalogue's package list.
#[derive(Default)]
pub struct TypeScript {
    pub excludes: Vec<String>,
    pub providers: crate::ProviderPackages,
}

/// Not yet measured on held-out framework patterns (decision 0010 rule 4),
/// so no capability is supported yet.
const HELD_OUT: &str = "not yet evaluated on held-out framework patterns";

impl Extractor for TypeScript {
    fn name(&self) -> &str {
        crate::NAME
    }

    fn fingerprint(&self) -> String {
        crate::analysis_fingerprint(&self.excludes, &self.providers)
    }

    fn declaration(&self) -> CapabilityDeclaration {
        let partial = |gaps: &[&str]| SupportLevel::Partial {
            gaps: gaps
                .iter()
                .chain([&HELD_OUT])
                .map(|g| g.to_string())
                .collect(),
        };
        // The version ranges the tuning repositories use; `*` where none uses
        // the framework.
        let frameworks = [
            ("next", ">=15.4 <17"),
            ("express", "*"),
            ("@prisma/client", ">=6.8 <7"),
            ("drizzle-orm", ">=0.45 <0.46"),
        ];
        let configuration = partial(&[
            "a key read with a computed name is recorded as unresolved",
            "datastore bindings require a Prisma datasource or a literal Drizzle Kit default config",
        ]);
        CapabilityDeclaration {
            languages: vec!["typescript".into(), "javascript".into()],
            frameworks: frameworks
                .into_iter()
                .map(|(package, versions)| FrameworkSupport {
                    package: package.into(),
                    versions: versions.into(),
                })
                .collect(),
            support: [
                (
                    Capability::EntryPoints,
                    partial(&[
                        "Next.js middleware is recognised only as a `middleware` file beside the `app` directory, not as a Next.js 16 `proxy` file",
                        "auth guards are recognised only as next-auth v5 `auth()`, express-jwt and jsonwebtoken `verify` calls; a guard behind a local wrapper (`withAuth`, tRPC `protectedProcedure`) is reached only through call edges",
                        "Express middleware mounted with `app.use` is not linked to the routes it guards",
                        "files under a `pages` directory (Next.js Pages Router) are excluded",
                        "no tuning repository uses Express",
                    ]),
                ),
                (
                    Capability::DataModel,
                    partial(&[
                        "Drizzle column extraction requires literal table and schema names and an inline column object or callback returning one; spreads and dynamic keys are skipped",
                        "an ORM call whose model cannot be resolved is recorded as unresolved",
                    ]),
                ),
                (
                    Capability::OutboundCalls,
                    partial(&[
                        "SDK recognition covers catalogue packages with built-in client patterns",
                        "SDK sites carry a level (construction, direct or indirect) and a data-transfer mark; an indirect hand-off is not followed into the receiving library, and an unreadable SDK endpoint is unresolved",
                        "a client held in a variable that is assigned more than its one construction yields its construction alone",
                        "an endpoint set only in the deployment environment by the SDK is not visible in code",
                        "outbound hosts require a static HTTP(S) or scheme-relative authority",
                    ]),
                ),
                (
                    Capability::Sinks,
                    partial(&[
                        "log sinks are `console`, pino and OpenTelemetry span and log attribute calls only; no tuning repository uses pino or OpenTelemetry",
                        "pino child loggers and OpenTelemetry spans received as callback parameters (`startActiveSpan`) are not tracked",
                        "log sinks are not flow-candidate destinations",
                    ]),
                ),
                (Capability::Configuration, configuration),
                // Opengrep confirms flows, not the extractor.
                (Capability::DataflowConfirmation, SupportLevel::Unsupported),
            ]
            .into(),
        }
    }

    fn extract(&self, root: &Path, repository: &str) -> io::Result<Extraction> {
        crate::extract(root, repository, &self.excludes, &self.providers)
    }
}
