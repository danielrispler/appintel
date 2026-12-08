Status: draft
Date: 2026-12-08
Ticket: [#5 Discovering architecture and deployment from repository artifacts](https://github.com/danielrispler/appintel/issues/5)

# Architecture and deployment discovery from repository artifacts

Labels used below: **verified** (source path or URL given), **vendor claim** (from docs or README only), **assumption**.
All repositories were shallow-cloned and only read; nothing was built, installed or run. Paths are relative to the repo root named in the section.

## Short answer

1. No single open-source tool reconstructs "services, deployables, datastores, queues, providers and their relationships" from a repository. The tools that exist split into three groups: package inventory (Syft, OSV-Scalibr/OSV-Scanner), IaC policy scanners that report findings, not inventory (Trivy), and per-format parsers (compose-go, Helm, hcl-rs, kube-rs, OpenAPI/Protobuf/AsyncAPI parsers). The assembly step (artifact facts to architecture graph) has to be our own code.
2. Vocabulary to borrow: **Backstage catalog kinds and relations** for the graph (Component, API, Resource, System, Domain; `dependsOn`, `providesApi`, `consumesApi`, `partOf`, `ownedBy`), **C4** only as a presentation view (its "container" means application or data store, not a Docker container), **OpenTelemetry semantic conventions** for attribute names (`service.name`, `deployment.environment.name`, `db.system.name`, `messaging.system.name`) and **CycloneDX** `services` and `dependencies` for export. None of these records evidence or epistemic status, so we add that ourselves.
3. Best reuse pattern for a Rust-first core: call mature tools as subprocesses and read their JSON (Syft or Trivy for SBOM, `cargo metadata`, `nx graph`, `turbo query`, `helm template`, `terraform show -json`), and parse pure-data formats natively in Rust where a maintained crate exists (hcl-rs, kube plus k8s-openapi, openapiv3 or oas3, docker-compose-types, dockerfile-parser). Do not link Go libraries.
4. Artifacts recover the declared topology (what is built, what is deployed, which images, ports, env var names, declared datastores and brokers, API contracts). They do not recover which code calls which service, runtime-only configuration, what actually runs in production, or data flows and purposes. Those need code analysis, runtime observation or the user.

## 1. Question and scope

Which existing models and parsers reconstruct services, deployable units, datastores, queues, external providers and relationships from repository artifacts, and which entity and relation vocabulary should we borrow (ticket #5).

## 2. Alternatives considered

### 2.1 Detection and inventory tools

| Candidate | What it gives | Finding |
|---|---|---|
| github-linguist | Language detection | Ruby gem, MIT (`linguist/LICENSE`, verified). Data in `lib/linguist/languages.yml`, `heuristics.yml`. It is language stats only: no frameworks, no services. The Rust port `hyperpolyglot` last released 2020-07-26 (crates.io API, verified), so it is stale. `tokei` 15.0.0 (2026-09-06) counts lines per language, not a detector of frameworks. Recommendation: do not take a dependency; use file extensions plus manifest files. |
| Syft | SBOM of packages | Go, Apache-2.0 (`syft/LICENSE`, verified). Catalogers under `syft/pkg/cataloger/` for many ecosystems. Relationship types are only `contains`, `dependency-of`, `described-by`, `evident-by`, `ownership-by-file-overlap` (`syft/artifact/relationship.go`, verified). Outputs: CycloneDX, SPDX, syft-json (`syft/format/`, verified). It has two infra-adjacent catalogers: Terraform reads only `.terraform.lock.hcl` (`syft/pkg/cataloger/terraform/cataloger.go`, verified, provider lock versions only) and GitHub Actions reads `uses:` statements in workflows and composite actions (`githubactions/capabilities.yaml`, verified). It does not model services, Compose, Kubernetes or Dockerfiles. |
| Trivy | Packages, vulnerabilities, IaC misconfigurations, SBOM | Go, Apache-2.0 (`trivy/LICENSE`, verified). IaC scanners in `pkg/iac/scanners/`: ansible, azure (ARM), cloudformation, dockerfile, helm, kubernetes, terraform, terraformplan, generic (directory listing, verified). No Compose scanner at this commit (verified by absence). Output is a finding per failed check; `CauseMetadata` carries `Resource`, `Provider`, `Service`, line range (`pkg/fanal/types/misconf.go:32`, verified), so resources only appear when something fails or when non-failures are included. Docs say Terraform is converted to a unified structure exported to Rego (vendor claim, https://trivy.dev/docs/latest/guide/scanner/misconfiguration/). Helm is rendered with `helm.sh/helm/v4 v4.3.2` (`trivy/go.mod:127`, verified). Conclusion: Trivy is a good SBOM source and a possible rule source, but its JSON is a findings report, not a topology. Its internal adapter states (`pkg/iac/adapters`, `pkg/iac/providers`) are cloud-provider resource models, internal Go packages with no stability promise (assumption). |
| OSV-Scanner / OSV-Scalibr | Packages and vulnerabilities | Go, Apache-2.0 (`osv-scanner/LICENSE`, `osv-scalibr/LICENSE`, verified). OSV-Scanner v2 delegates extraction to `github.com/google/osv-scalibr` (`osv-scanner/go.mod:14`, verified). Scalibr has language extractors, `sbom/cdx`, `sbom/spdx` and container-image extractors: `containers/dockercomposeimage` (uses compose-go to read image names), `k8simage` (any file with `apiVersion` and `kind`), `dockerbaseimage` (verified, `extractor/filesystem/containers/`). Those extract only image references. Verdict: a source of package inventory with vulnerability matching, nothing more for architecture. |
| Monorepo tools | Workspace and project graph | Nx: project detected from `project.json` or workspace `package.json`; dependencies inferred from source, installed dependencies and TypeScript config; `nx graph --file=output.json` exports it (vendor claim, https://nx.dev/docs/features/explore-graph). Turborepo: `turbo query` is a GraphQL API exposing packages, tasks and dependencies, JSON output (vendor claim, https://turborepo.dev/docs/reference/query). `cargo metadata` gives `workspace_members` and a resolved dependency graph; crate `cargo_metadata` 0.23.1 wraps it by running `cargo` (`cargo_metadata/src/lib.rs:3,15,266,396`, verified). pnpm, Go workspaces (`go.work`), Maven modules and Gradle settings were not examined in this pass (unverified). |

Important constraint: Nx, Turborepo and `cargo metadata` execute the project's own toolchain, which can run project-controlled code (plugins, build scripts in some modes) and may fetch from the network. AGENTS.md says analysed repositories are untrusted. Treat these as sandbox-only options or read the manifests directly (assumption, needs a threat-model ticket).

### 2.2 Infrastructure parsers

| Format | Rust option (verified from crates.io API and repo clones) | Via existing tool | Notes |
|---|---|---|---|
| Dockerfile | `dockerfile-parser` 0.9.0, MIT, HPE, last published 2024-10-31, repo active to 2026-07-23 (`dockerfile-parser-rs/Cargo.toml:6`, `src/instructions/{from,arg,env,copy,run,entrypoint,cmd,label}.rs`) | Trivy dockerfile scanner | Gives stages, `FROM` images, `ARG`, `ENV`, `LABEL`. `EXPOSE`, `VOLUME`, `USER`, `HEALTHCHECK` and others are "unsupported but valid" and only come back as untyped `MiscInstruction` (`src/instructions/misc.rs:16-19`, verified), so ports must be parsed from the raw text. |
| Compose | `docker-compose-types` 0.24.0, MIT/Apache-2.0, 2026-06-02 (crates.io, verified; source not read) | `compose-go/v2` is the reference Go loader used by Scalibr (`osv-scalibr/go.mod:22`, verified); schema and prose spec in `compose-spec/` (spec repo @ 6b3a2a9) | The spec defines `services`, `networks`, `volumes`, `configs`, `secrets`, `profiles`, `include`, `extends`, interpolation and merge (`compose-spec/05-services.md` and siblings, verified file list). Interpolation, `include` and override files mean a naive YAML read gives wrong answers; expect to need a real loader (assumption). |
| Kubernetes | `kube` 5.3.0 Apache-2.0 plus `k8s-openapi` 0.29.0 Apache-2.0, both active (crates.io, verified; `kube-rs/Cargo.toml:17,25`). `kube-core` has `DynamicObject` for untyped manifests (`kube-rs/kube-core/src/dynamic.rs`, verified) | Trivy kubernetes scanner | kube is a client library; for static YAML we only need k8s-openapi types plus a YAML reader (assumption). Service-to-workload linking is by label selector, which we must implement. |
| Helm | None native. | `helm template` (Go, Apache-2.0, vendor claim); Trivy embeds Helm v4 (`trivy/go.mod:127`) | Charts are templates; only a rendered output is analysable, and rendering needs values. Rendering executes Go templates from the chart, which is untrusted input (assumption). Fall back to parsing `Chart.yaml`, `values.yaml` and `templates/` heuristically when not rendering. |
| Terraform / HCL | `hcl-rs` 0.20.1 and `hcl-edit` 0.10.1, MIT OR Apache-2.0, updated 2026-12-04 (crates.io; `hcl-rs/crates/hcl-rs/Cargo.toml:3-5`, verified) | `terraform show -json`, `terraform graph` (DOT; page does not say whether init is needed, https://developer.hashicorp.com/terraform/cli/commands/graph) | hcl-rs parses syntax and expressions; it does not resolve modules, variables or providers. Resource types such as `aws_db_instance` give datastores directly. Module expansion and `count`/`for_each` need evaluation (assumption). |

### 2.3 API surface

| Format | Option | Finding |
|---|---|---|
| OpenAPI 3.x | `openapiv3` 2.2.0 (MIT/Apache-2.0, last published 2025-06-02, last commit 2025-06-02 at `openapiv3` @ 85f84e1) and `oas3` 0.22.0 (MIT, 2026-05-06) | openapiv3 is the more downloaded (17.1M) but stale; oas3 is newer. Neither was read in depth (unverified). Types such as `OpenAPI`, `Server`, `Components` exist (`openapiv3/src/openapi.rs`, `server.rs`, `components.rs`, verified). Servers and paths give "provides API"; outbound calls are not in an OpenAPI file. |
| Protobuf | `protobuf-parse` 3.7.2 (MIT, 2025-03-10) and `prost-reflect` 0.16.5 (MIT OR Apache-2.0, 2026-07-09), crates.io | `.proto` gives services and RPC methods; gRPC `service` blocks map to Backstage `API` of type `grpc`. Not read in depth (unverified). |
| AsyncAPI | Spec 3.1.0, Apache-2.0 (`asyncapi-spec/spec/asyncapi.md:7,11`, verified). Rust crate `asyncapi` 0.2.0 last updated 2022-04-18 | Stale crate. AsyncAPI models channels, operations (send/receive) and servers, so it is the one API format that can express brokers and topics (vendor claim, spec text not fully read). Parse the YAML/JSON directly or via the JS parser. |

## 3. Repositories and versions examined

| Repository | Commit read | Commit date | Licence (file read) |
|---|---|---|---|
| backstage/backstage | 45c0edbfa7cd35a0a140ba458f17de63413a9974 | 2026-12-08 | Apache-2.0 |
| anchore/syft | d41af9e3af4da70b446a806939e482e67b78794a | 2026-12-04 | Apache-2.0 |
| aquasecurity/trivy | ad5e976ec4472948596b3fbc86a2603282e284c3 | 2026-12-08 | Apache-2.0 |
| google/osv-scanner | 287ee96f01a6d7c13ae69960495e200257541a9a | 2026-12-08 | Apache-2.0 |
| google/osv-scalibr | 20daba6d1d573afd82baa023f5a68d2f5fe44546 | 2026-12-08 | Apache-2.0 |
| github-linguist/linguist | a222cb962aa0ee107021a2a5f612e37b2dca8383 | 2026-12-03 | MIT (LICENSE text starts with the MIT grant) |
| open-telemetry/semantic-conventions | 7292ae8851c0e19eb5ce8308b89221f054a485b8 | 2026-12-08 | Apache-2.0 |
| asyncapi/spec | f98baaf014502fbcb73e75a28800f01d145c5758 | 2026-11-24 | Apache-2.0 |
| compose-spec/compose-spec | 6b3a2a93e77c30ded1aa8264307e74d1208a6eae | 2026-11-17 | not read (LICENSE present, unverified) |
| CycloneDX/specification | 268705713f7096049b94bff0ad7a069ed693c350 | 2026-12-03 | Apache-2.0 |
| HewlettPackard/dockerfile-parser-rs | 08f37891c84d4162daa8d05918e1fdd8f1528624 | 2026-07-23 | MIT |
| martinohmann/hcl-rs | 53778aee0c13b878c1a7701fef9e579bbdde1906 | 2026-12-07 | MIT OR Apache-2.0 |
| kube-rs/kube | 7ebcf95ce64e9098da4a86e6f697af345f2d5a7a | 2026-12-05 | Apache-2.0 |
| glademiller/openapiv3 | 85f84e156dc0f9861b609994b3d950e8487b0cc2 | 2025-06-02 | MIT / Apache-2.0 |
| oli-obk/cargo_metadata | 7cc507b09ac0d87bb83de45f61c17dbfb006f51b | 2026-04-10 | MIT |

Dates are commit dates of the cloned HEAD. Crate licences and versions above come from the crates.io API on 2026-12-08. Backstage `@backstage/catalog-model` version at that commit: 1.10.3 (`backstage/packages/catalog-model/package.json:3`, verified). Not cloned: Nx, Turborepo, compose-go, Helm, Terraform, Structurizr (read from official docs only; their licences are unverified).

## 4. Vocabulary: what to borrow

### 4.1 Backstage catalog model (source read: `packages/catalog-model/src`)

Entity envelope: `apiVersion`, `kind`, `metadata` (`name`, `namespace`, `title`, `uid`, `etag`, ...), `spec`, `relations` (`entity/Entity.ts:33-53`, verified).

Kinds in source (`kinds/`): Component, API, Resource, System, Domain, Group, User, Location, plus two recent additions AiResource and McpServer API (verified, file list). `apiVersion` is `backstage.io/v1alpha1` or `v1beta1`, so the model is still marked alpha.

| Kind | `spec` fields (verified) | Meaning |
|---|---|---|
| Component | `type`, `lifecycle`, `owner`, `subcomponentOf`, `providesApis`, `consumesApis`, `dependsOn`, `dependencyOf`, `system` (`ComponentEntityV1alpha1.ts:31-44`) | "a software component, usually with a distinct deployable or linkable artifact" (source description) |
| API | `type`, `lifecycle`, `owner`, `definition`, `system` (`ApiEntityV1alpha1.ts:34-38`) | an interface; the definition holds the OpenAPI/AsyncAPI/gRPC text |
| Resource | `type`, `owner`, `dependsOn`, `dependencyOf`, `system` (`ResourceEntityV1alpha1.ts:33-39`) | infrastructure a component needs (database, bucket, queue) |
| System | `owner`, `domain`, `type` (`SystemEntityV1alpha1.ts`) | grouping of components, APIs, resources |
| Domain | grouping above System | |

Relation pairs (`kinds/relations.ts`, verified): `ownedBy`/`ownerOf`, `consumesApi`/`apiConsumedBy`, `providesApi`/`apiProvidedBy`, `dependsOn`/`dependencyOf`, `parentOf`/`childOf`, `memberOf`/`hasMember`, `partOf`/`hasPart`. Relations are derived from `spec` fields through `relationFields` selectors with default kinds (`ComponentEntityV1alpha1.ts:72+`), so the stored form is the spec reference and the reverse edge is computed.

Annotations in this package are few (`backstage.io/view-url`, `edit-url`, `orphan`, `kubernetes.io/api-server`, and location refs; `entity/constants.ts`, `kinds/annotations.ts`, verified). Plugin annotations such as `github.com/project-slug` live elsewhere and were not found in this package (not verified).

Fit and gaps for AppIntel:
- Good: small stable kind set, `Resource` covers datastores, queues and external providers, `API` plus `providesApi`/`consumesApi` covers contracts, `dependsOn` is generic.
- Gaps: no kind for a deployed instance or environment (a Component is one thing across environments), no kind for an external SaaS or third-party provider beyond `Resource` with a free-text `type`, no data-flow or direction semantics, no confidence or evidence per relation, `type` and `lifecycle` are free strings. We would extend with our own `evidence` and `epistemic status` fields rather than overload annotations (proposal).
- Licence is Apache-2.0; we can borrow the vocabulary freely. Adopting the TypeScript package is not needed in a Rust core (assumption).

### 4.2 C4 and Structurizr

- C4 abstractions: person, software system, container ("applications and data stores"), component, code (https://c4model.com/abstractions, vendor claim). The page says nothing about deployment diagrams; the deployment view is a separate page not fetched.
- Structurizr DSL elements: `person`, `softwareSystem`, `container`, `component`, `deploymentEnvironment`, `deploymentNode`, `infrastructureNode`, `containerInstance`; relationships `a -> b "description" "technology"` (https://docs.structurizr.com/dsl/language, vendor claim). A JSON export was not confirmed from that page (unverified).
- Use: C4 is a good output view (system context and container diagrams) and gives the useful split between a logical container and its deployed `containerInstance` on a `deploymentNode`, which Backstage lacks. Note the naming clash: C4 "container" is not a Docker container. Structurizr's relationship `technology` field is a handy place for protocol.

### 4.3 OpenTelemetry semantic conventions (source: `semconv/model`)

- `entity.service`: "A logical unit of an application or system that performs a specific function", with `service.name` (required, identifying), `service.version`, `service.criticality`; stable (`model/service/entities.yaml`, `registry.yaml:8-44`, verified). Also `service.namespace`, `service.instance.id`.
- `deployment.environment.name` is in the registry with value `production` marked stable; `deployment.name`, `deployment.id`, `deployment.status` are `development` stability (`model/deployment/registry.yaml`, verified).
- `db.system.name` and `messaging.system.name` carry enumerations of products (Kafka, RabbitMQ, SNS, PostgreSQL ...) with `development` stability on most members (`model/db/registry.yaml:220+`, `model/messaging/registry.yaml:159+`, verified). Useful as a normalised product vocabulary for datastores and brokers.
- `peer.service` is deprecated (`model/peer/deprecated.yaml:11`, verified); there is no OTel entity for "external provider".
- Use: borrow attribute names and product enumerations for runtime-facing fields so that later runtime observation joins cleanly. Do not use as the relationship model: semconv describes telemetry attributes, not static topology.

### 4.4 CycloneDX (source: `schema/bom-1.6.schema.json`, spec @ 2687057, schema 1.7 also present)

BOM has top-level `services` ("microservices, function-as-a-service, and other types of network or intra-process services", line 57-62) and `dependencies`. A `service` has `provider`, `group`, `name`, `version`, `endpoints`, `authenticated`, `trustZone`, `data` (with `flow`), `licenses`, `externalReferences`, nested `services` (lines 1867-1990, verified). The `data` and `flow` and `trustZone` fields are directly relevant to GDPR work (data flow and trust boundary). Recommendation: use CycloneDX as an interchange or export format for the service layer and package inventory, and keep our own richer graph internally (proposal). Syft emits CycloneDX packages but not `services` (no cataloger found; verified by absence).

### 4.5 Kubernetes recommended labels

`app.kubernetes.io/name`, `instance`, `version`, `component`, `part-of`, `managed-by` (https://kubernetes.io/docs/concepts/overview/working-with-objects/common-labels/, vendor claim). Recommended, not required; use as hints for grouping (`part-of` maps to Backstage `partOf`/System) and never as authoritative.

## 5. Mapping artifacts to entities (proposal built on verified facts above)

| Artifact | Yields | Entity or relation |
|---|---|---|
| `package.json` workspaces, `pnpm-workspace.yaml`, `Cargo.toml` workspace, `go.work`, Maven modules, Gradle settings | Workspace members | Component candidates (`subcomponentOf` the repo) |
| Dockerfile | Buildable image, base image, build args, env names | Deployable unit evidence for a Component; base image is a `dependsOn` supply-chain edge |
| Compose service | Service, image or build context, ports, env names, `depends_on`, volumes, networks | Component per service; known images (postgres, redis, kafka) become Resource with `type` from a product table |
| K8s Deployment/StatefulSet/CronJob, Service, Ingress, ConfigMap/Secret refs | Workload, exposure, config references | Component + deployed instance; Service/Ingress give exposure; selector links |
| Helm chart | Parameterised K8s | Same as above after rendering, or chart metadata only |
| Terraform resources | Managed datastores, queues, buckets, identity, regions | Resource entities with provider and region (relevant to transfer analysis) |
| OpenAPI / Protobuf / AsyncAPI | Provided interfaces, channels | API entities, `providesApi`; AsyncAPI gives broker and topic |
| CI workflows | Build and deploy pipeline, third-party actions | Deployment path evidence and supply-chain dependencies (Syft/Scalibr can list `uses:` statements) |
| SBOM | Library list | Evidence for providers via SDKs (for example a Stripe or Sentry SDK implies an external provider, assumption) |

## 6. What artifacts cannot give (and what fills the gap)

- Which service calls which: Compose `depends_on`, K8s env URLs and OpenAPI servers give declared hints, but real call edges need code analysis (HTTP client calls, gRPC stubs, message producers and consumers) or traces (assumption; no tool read in this ticket does this).
- What is actually deployed: manifests in a repo may be templates, staging-only or stale. Needs runtime observation or the user's declaration of which environment is production.
- Values hidden behind templating, secrets managers and environment injection (Helm values, Terraform variables, `.env` files, CI-provided variables).
- External providers reached by SDK or URL only: derivable from SBOM and string/URL analysis, with uncertainty.
- Ownership, purpose of data, retention, legal basis: not in artifacts; user-declared or AI-hypothesis only.
- Data classification of fields: partial from schemas (OpenAPI field names, ORM models), but meaning needs interpretation; per AGENTS.md such results stay hypotheses.
- Runtime topology: autoscaling, service mesh, sidecars, ingress controllers configured outside the repo.

All edges derived from artifacts should carry: source file and line, parser, tool version, and an epistemic status (observed in file vs inferred vs user-declared). Backstage has nothing for this (verified by reading the model) so it is our extension.

## 7. Reusable parts and how

- Recommended first-pass stack for a proof of concept (proposal): a Rust walker that reads manifests directly (YAML via an existing serde YAML crate, `hcl-rs`, `dockerfile-parser`, `docker-compose-types`, k8s-openapi types, `openapiv3` or `oas3`); Syft or Trivy as a subprocess for SBOM only; a Backstage-shaped entity graph with evidence fields; CycloneDX export; C4 or Mermaid views.
- Avoid in the first pass: tools that execute the project toolchain (`nx`, `turbo`, `cargo metadata`, `helm template`, `terraform graph`) unless run in a sandbox; they are optional enrichers.
- Trivy as a policy engine: its Rego checks and IaC scanners could provide security findings, but they are not needed for architecture discovery and add a large Go dependency.

## 8. Licence and maintenance summary

All repositories read are Apache-2.0 or MIT or dual MIT/Apache (table in section 3; crates from crates.io API). Maintenance as of 2026-12-08: active (commit within 10 days) for Backstage, Syft, Trivy, OSV-Scanner, Scalibr, OTel semconv, hcl-rs, kube-rs; slower for linguist (2026-12-03, active), compose-spec (2026-11-17), AsyncAPI spec (2026-11-24); dockerfile-parser-rs (last commit 2026-07-23, crate 2024-10-31) and openapiv3 (2025-06-02) are low-activity; `asyncapi` crate (2022) and `hyperpolyglot` (2020) are effectively abandoned. Licence of Nx, Turborepo, Helm, Terraform (BUSL since 2023, assumption, not verified here) and compose-go not verified; Terraform's licence matters if we ever shell out to it commercially, so verify before recommending it.

## 9. Limits and risks

- Backstage model is `v1alpha1`/`v1beta1`; kinds and relations have been stable but the new AiResource and McpServer kinds show it still changes.
- Syft, Trivy and Scalibr Go internals are not stable library APIs (assumption); depend on their CLI JSON and schemas only.
- Compose, Helm and Terraform need evaluation, not just parsing; wrong answers from naive parsing are plausible (interpolation, includes, profiles, overrides, module expansion).
- Running toolchains on untrusted repositories conflicts with the "untrusted input" principle; needs a sandbox decision.
- Product-name normalisation (image `postgres:16` to datastore type PostgreSQL) needs our own table; OTel enumerations are a start but marked `development`.
- Not read in this ticket: pnpm, Go workspace, Maven, Gradle, Kustomize, Pulumi, CDK, serverless frameworks, Docker Swarm, Nomad, Bazel, GraphQL schemas, Helm internals, prost-reflect and protobuf-parse sources, docker-compose-types source, oas3 source.

## 10. Evidence links

Local clones (scratchpad, not committed): `.../research/architecture-and-deployment-discovery/<repo>` at the SHAs in section 3.
Web: https://c4model.com/abstractions, https://docs.structurizr.com/dsl/language, https://nx.dev/docs/features/explore-graph, https://turborepo.dev/docs/reference/query, https://trivy.dev/docs/latest/guide/scanner/misconfiguration/, https://kubernetes.io/docs/concepts/overview/working-with-objects/common-labels/, https://developer.hashicorp.com/terraform/cli/commands/graph, crates.io API (`https://crates.io/api/v1/crates/<name>`).

## 11. Recommendation

1. Adopt the Backstage kind and relation vocabulary as the base entity model, extended with: an environment or deployed-instance concept (from C4/Structurizr `deploymentNode` and `containerInstance`), an evidence record per entity and relation, and an epistemic status. Record this as a proposal to the map; no ADR yet.
2. Use OTel names for service and product attributes, CycloneDX as export format, and C4 as a view.
3. Build the artifact reader in Rust over maintained crates (`hcl-rs`, `kube`/`k8s-openapi` types, `docker-compose-types`, `dockerfile-parser`, an OpenAPI crate) and call Syft (or Trivy) only for the SBOM. Do not depend on Linguist.
4. Defer toolchain-executing enrichers until a sandboxing decision exists.
5. Follow-up reading before design: the crate sources for compose, OpenAPI and protobuf, plus pnpm/Go/Maven/Gradle workspace formats.

## 12. Remaining uncertainty

- How well `docker-compose-types` and `oas3` handle real-world files (not read).
- Whether Syft or Trivy JSON is better as SBOM source for our needs (not compared on a sample repo; running them was out of scope).
- Licences of Nx, Turborepo, compose-go, Helm, Terraform.
- Whether the terraform graph needs `init` and whether `terraform show -json` is usable without credentials (the fetched page did not say).
