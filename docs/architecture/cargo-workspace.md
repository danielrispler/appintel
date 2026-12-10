# M1 Cargo workspace

The CLI composes six libraries in one Rust process. The table lists the direct workspace dependencies in each Cargo manifest and the component each crate owns. Third-party packages are pinned in the root Cargo.lock. The experiments under `prototypes/` keep their own manifests.

| Crate | Direct workspace dependencies (appintel- prefix omitted) | Responsibility |
|---|---|---|
| `appintel` | engine, export, extractor-ts, runtime, store | Parse commands, compose the workflow and report its outcome. |
| `appintel-model` | None | Define entities, claims and evidence independently of their source and persistence. |
| `appintel-store` | model | Persist model records in SQLite and build the petgraph projection. |
| `appintel-extractor-ts` | model | Map TypeScript structure from Oxc to model records. |
| `appintel-engine` | model, runtime | Translate anchored confirmation requests and Opengrep observations. Delegate external execution to the sandbox. |
| `appintel-runtime` | None | Manage the pinned executable, sandbox and process lifecycle. |
| `appintel-export` | store | Read stored application knowledge for JSON export. |

Ticket #97 establishes these boundaries. `init` opens the data folder and, since ticket #101, installs the pinned Opengrep release into its `tools/` folder. The version, asset URL and SHA-256 are compiled into `appintel-runtime` (`OPENGREP`). A mismatching download is refused. A verified install is reused without the network, and analysis only re-verifies it and never downloads. `analyze --deterministic-only` dispatches to the extractor stub and `export` to the export stub. Both return an unsupported-operation error to the CLI. Since ticket #102, `appintel-runtime` also runs engines under a generated deny-default `sandbox-exec` profile (`Sandbox`): a startup self-test decides whether the sandbox is available, the pinned tool is re-verified just before launch, and each run gets a wall-clock limit, an output cap and a process-group kill. An unavailable sandbox yields `EngineRun::NotStarted` with its reason and never an unsandboxed run. Since ticket #104, `appintel-engine` runs Opengrep only through that sandbox (`opengrep::confirm`) and checks its JSON output as untrusted data (`opengrep::check`): every trace node's location must pass the locator checks and its identifier must equal the source text there (security tests 12 and 13). A trace anchored at both ends of a `FlowCandidate` becomes evidence; otherwise the candidate stays unknown. Coverage lists the targets Opengrep did not scan (masked files included, taken from the request), omitted from its interfile graph or failed on. Later M1 tickets supply the component implementations.

See the [component overview](overview.md), [threat model](threat-model.md) and [decision 0015](../decisions/0015-provisional-stack-and-build-first.md).
