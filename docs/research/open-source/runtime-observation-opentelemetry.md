Status: draft
Date: 2026-12-08
Ticket: [#6 Runtime observation with OpenTelemetry and eBPF](https://github.com/danielrispler/appintel/issues/6)

# Runtime observation with OpenTelemetry and eBPF

Marking used below: **[V]** verified against a primary source (path or URL given), **[VC]** vendor claim, **[A]** assumption or unverified, **[P]** proposal.

## Short answer

1. Without code changes and without bodies, an agent can observe: inbound and outbound HTTP and gRPC calls (method, status, duration, route, server address and port), outbound database calls (system, namespace, collection, operation, server address), messaging produce and consume (Kafka, MQTT, NATS, AMQP), and, from the Collector, a service graph and RED metrics. [V] OBI `SUPPORT_MATRIX.md`, `site/docs/spans.md`.
2. Two zero-code routes exist: eBPF (OBI, formerly Beyla; Linux only) and in-process SDK agents per language (Java agent, Python `opentelemetry-instrument`, Node `--require`, .NET installer). eBPF needs no change to the app's launch command; SDK agents need a changed launch command or environment, which is still no source change. [V] URLs under Evidence.
3. Matching keys to static entities, in order of reliability: `service.name` (+ `service.namespace`, `service.instance.id`) resource attributes for a service; `http.request.method` + `http.route` for an endpoint; `db.system.name` + `db.namespace` + `db.collection.name` for a table; `server.address` + `server.port` for an external host; `messaging.system.name` + `messaging.destination.name` for a topic. `http.route`, `db.*` and `server.address` are stable in semantic conventions; messaging destination, `url.template` and `code.*` caveats are in "Matching attributes". [V] `semantic-conventions/model/*/registry.yaml`.
4. eBPF yields no `code.*` attributes, so it cannot link a runtime observation to a function or file. SDK agents may (`code.function.name`, stable), but only where the library instrumentation sets it. [V] OBI `site/docs/spans.md` has zero `code.function`/`code.file` rows; semconv `model/code/registry.yaml`.
5. Privacy defaults are mostly safe but not all: SQL text, headers, bodies and GenAI payloads are off by default in OBI, but `url.query` is ON by default (with a fixed redaction list), and `url.full`/query strings can carry personal data. [V] `obi/pkg/export/attributes/attr_defs.go:549-553`, `TELEMETRY.md`.
6. Smallest local setup: an app plus OBI (Linux) or an SDK agent, sending OTLP to a `collector-contrib` with `service_graph` and `span_metrics` connectors, a `redaction` processor, and a `file` exporter. A sketch is in "Smallest local setup". It was not executed. [P]

## 1. Question

What can be observed at runtime without code changes and without capturing request bodies, secrets or personal records, and which span and resource attributes let an observation be matched to a static entity (a service, an endpoint, a database table, an external host)?

## 2. Alternatives considered

| Option | What it is | Verdict for AppIntel |
|---|---|---|
| OBI (OpenTelemetry eBPF Instrumentation) | Kernel-level, language-agnostic, Apache-2.0, in OpenTelemetry since the Beyla donation | Primary eBPF candidate. Linux only. |
| Grafana Beyla | Grafana's distribution of OBI | Not a separate engine. Prefer upstream OBI. |
| SDK zero-code agents (Java, Python, Node, .NET) | In-process bytecode or monkey patching, activated by launch command | Primary alternative where eBPF is unavailable (macOS, no privileges). Richer attributes. |
| Go compile-time instrumentation (`otelc`) | Build-time instrumentation | Listed on the OpenTelemetry Go page as "work in progress". Not evaluated further. [V] opentelemetry.io/docs/zero-code/go/ |
| `opentelemetry-demo` | Reference microservice app, SDK-instrumented in source | Test subject only, not an observation tool. |

Beyla: "Grafana Beyla is the Grafana Labs distribution of OpenTelemetry eBPF Instrumentation (OBI)"; the code was donated in 2025. [V] `beyla/docs/sources/beyla-and-obi/_index.md`, `beyla/README.md`. Beyla's own `go.mod` replaces `go.opentelemetry.io/obi` with a vendored copy and pins `obi v1.0.0` (`beyla/go.mod:7,48`). The Beyla README asks contributors to send non-doc PRs upstream.

## 3. Repositories and versions examined

All were shallow clones of the default branch, read only, nothing built or run. Cloned 2026-12-08 under the session scratchpad, outside the worktree.

| Repository | Commit | Notes |
|---|---|---|
| open-telemetry/opentelemetry-ebpf-instrumentation | `7fcbd621bcd2627f45b50c781d5de54cde5ce761` | `versions.yaml`: OBI module set `v1.0.0`, collector module `v0.15.2` |
| open-telemetry/opentelemetry-collector-contrib | `55130b41e2020823577a1dbdcbce1e8bee919cc2` | service graph, span metrics, redaction, transform, file exporter |
| grafana/beyla | `60a08ce598545d571d6c860d0e83e6c2e506f022` | depends on OBI v1.0.0 |
| open-telemetry/opentelemetry-demo | `a0ee7bd6c26c3a0489be327331a82754e4b95e45` | `.env`: `IMAGE_VERSION=3.1.0`, `DEMO_VERSION=latest` |
| open-telemetry/semantic-conventions | `7292ae8851c0e19eb5ce8308b89221f054a485b8` | no release tag in a shallow clone; `model/` read at this commit |

Web pages read (opentelemetry.io, fetched 2026-12-08): OBI Docker setup, zero-code index, Java agent, Java instrumentation configuration, Python, Node.js, .NET, Go. A fetch tool summarised each page, so quotes are second-hand to that tool; treat exact wording as [VC] until re-read in a browser.

## 4. Implementation details

### 4.1 OBI

- **Mechanism**: eBPF probes on the kernel networking layer plus uprobes on language runtimes and libraries; protocol parsers in `bpf/` and `pkg/ebpf/common/`. Per-protocol parsers in `devdocs/protocols/tcp/` (postgres, mysql, kafka, mqtt, nats, amqp, memcached, aerospike, couchbase, sunrpc, iso8583). [V]
- **Supported protocols** (`SUPPORT_MATRIX.md`): HTTP/1.x, HTTP/2, gRPC, MySQL, PostgreSQL, MSSQL, Redis, MongoDB 5.0+, Couchbase, Memcached, Aerospike, Kafka, MQTT, NATS, AMQP 1.0, ISO 8583, SunRPC, DNS; HTTP-payload-based GraphQL, JSON-RPC, Elasticsearch/OpenSearch, AWS S3/SQS/SNS, SQL++, GenAI. [V]
- **Platform**: Linux 5.8+ (RHEL-family 4.18+ with backports), BTF required, amd64 and arm64, root or the needed capabilities. Release artifacts are Linux binaries and the `otel/ebpf-instrument` image. "Other operating systems... are not part of the supported runtime matrix." [V] `SUPPORT_MATRIX.md`.
- **Docker**: example uses `--pid=host --privileged` (capabilities can replace `--privileged`; "starting with v0.14.0, most probes do not require SYS_ADMIN"). [VC] opentelemetry.io/docs/zero-code/obi/setup/docker/. The page does not mention macOS or Docker Desktop. **macOS**: native is unsupported [V]; whether OBI works inside Docker Desktop's Linux VM (kernel version, BTF, `--pid=host` seeing only VM containers) is unverified [A]. A Linux VM (Lima, Colima, UTM) with a BTF kernel is the safe assumption.
- **Run modes**: standalone binary, Docker, Kubernetes, and an `obi` receiver for the Collector (traces, metrics, logs; stability alpha). `obi/collector/factory.go`; `obi/examples/otel-collector/config.yaml` uses `receivers: obi` with `policy.default_action: exclude` and an include rule on `open_ports`. The receiver is in the OBI repo, not in `collector-contrib/receiver/` (no match for ebpf/obi/beyla there). [V]
- **Service selection**: by open port, executable path, command args, PID, Kubernetes labels (`discovery.instrument`, `CONFIG.md:156-171`). Already-OTel-instrumented services are excluded by default (`discovery.exclude_otel_instrumented_services` = `true`, `CONFIG.md:161`). [V]
- **Built-in service graph**: OBI emits `traces_service_graph_request_total`, `_failed_total`, `_client`, `_server` (`site/docs/metrics.md:2043-2127`) under the `application_service_graph` metrics feature, and span metrics under `application_span_otel`. Default `metrics.features` is `1536` (numeric; meaning not decoded here). [V] for names, [A] for which features the default enables.
- **Stability contract**: from v1.0 only registry entries marked `stable` are protected. `obi.http.client/server` and `obi.db.sql.client` spans are stable; `obi.db.client` (non-SQL), messaging and gRPC spans are `development` or lower (`site/docs/spans.md`, `schemas/obi/groups/db/spans.yaml`). Configuration has a v1 format (frozen) and a v2 format. [V]
- **Stripped binaries, TLS**: TLS is "Yes" for most protocols in the matrix (uprobe or library based). Connections opened before OBI started may lack `db.namespace` and prepared-statement text (matrix rows for MySQL, PostgreSQL, Redis, Couchbase). [V]

### 4.2 Collector contrib

All paths under `opentelemetry-collector-contrib` at the commit above.

| Component | Stability | Facts [V] |
|---|---|---|
| `connector/servicegraphconnector` | alpha (traces to metrics); contrib and k8s distributions | Pairs client and server spans (or producer/consumer) in an in-memory store (TTL 2s, max 1000 items). Emits `traces_service_graph_request_{total,failed_total,server,client}`, `_unpaired_spans_total`, `_dropped_spans_total` with labels `client`, `server`, `connection_type` (unset, `messaging_system`, `database`). Database edge detected by `db.name` or `db.namespace` (`connector.go:57`). Virtual nodes for uninstrumented peers use, in order, `peer.service.name`, `peer.service`, `db.name`, `db.namespace`, `db.system`, `db.system.name` (`connector.go:44-54`, README). Config type renamed `servicegraph` to `service_graph`. Needs all spans of a trace in one instance. |
| `connector/spanmetricsconnector` | alpha (traces to metrics); contrib only | Calls and duration metrics per span name, kind, status and configured `dimensions`. `aggregation_cardinality_limit` caps series (default 0, no limit). Default namespace `traces.span.metrics`. |
| `processor/redactionprocessor` | beta (traces), alpha (logs, metrics) | Fail-closed by default: with `allowed_keys` empty, all attributes are removed; `allow_all_keys: true` disables that. `blocked_values` regexes mask matching values; `blocked_key_patterns` mask by key; `hash_function` options include `sha3` and `hmac-sha256`; `url_sanitizer` reduces URL cardinality. README states it is "one line of defence rather than the only compliance measure". |
| `processor/transformprocessor` | stable (traces, metrics, logs) | OTTL statements (`delete_key`, `set`, `replace_pattern`, `SHA256`). The demo uses it for redaction (`demo/src/otel-collector/otelcol-config.yml`). |
| `processor/filterprocessor` | see its metadata | Drops spans, metrics, logs by OTTL conditions. Not read in depth. |
| `exporter/fileexporter` | alpha (traces, metrics, logs) | Writes OTLP JSON (default) or protobuf, one record per line; optional `rotation`, `compression: zstd`, `group_by`. Read back with `receiver/otlpjsonfilereceiver` (uncompressed JSON only). |

Gaps: the connector README still says database edges need `db.name`, while code also accepts `db.namespace`. OBI emits `db.namespace` and `db.system.name`, not `db.name`, so the code path (not the README) is what matters. [V] `connector.go:44-57`.

### 4.3 SDK zero-code agents

| Language | Activation | Notes |
|---|---|---|
| Java | `-javaagent` JAR on Java 8+ | DB statement sanitisation `otel.instrumentation.common.db-statement-sanitizer.enabled` defaults to `true` "for all database instrumentations". [VC] opentelemetry.io/docs/zero-code/java/agent/instrumentation/ |
| Python | `opentelemetry-instrument python app.py` after `pip install opentelemetry-distro` and `opentelemetry-bootstrap -a install` | Monkey patching; coverage limited to supported libraries. [VC] |
| Node.js | `node --require @opentelemetry/auto-instrumentations-node/register app.js` | Needs `@opentelemetry/api` installed alongside the app. [VC] |
| .NET | installer script, then `instrument.sh` in the shell session | Linux, macOS, Windows paths documented. [VC] |
| Go | OBI, or compile-time `otelc` | Page says "currently work in progress". [VC] |
| PHP | page exists | Not read. [A] |

Not verified: default SQL statement capture for Python, Node and .NET instrumentations. Each library's own page must be read before relying on a "sanitised by default" assumption. [A]

### 4.4 opentelemetry-demo

- Services in `compose.yaml` (and the languages their source dirs suggest): ad (Java), cart (.NET), checkout (Go), currency (C++), email (Ruby), frontend (Next.js), frontend-proxy, image-provider, load-generator (Locust), payment (Node), product-catalog (Go), quote (PHP), recommendation (Gradle project), shipping (Rust), flagd, plus `astronomy-db` (PostgreSQL) and `valkey-cart`. [V] `compose.yaml`, `src/*`.
- Telemetry is emitted by SDKs in source, not by zero-code agents. So it demonstrates the output format, but it is not itself a zero-code or eBPF test. Pointing OBI at it would exclude the services by default as already instrumented (`exclude_otel_instrumented_services=true`). [V]
- The base Collector config receives OTLP on gRPC and HTTP and exports only to the `debug` exporter; spans go to a `span_metrics` connector; traces pass through `transform/redact_sensitive_data` and `redaction`. No `service_graph` connector is configured in it. [V] `src/otel-collector/otelcol-config.yml`. Observability backends are layered by `otelcol-config-observability.yml`.
- To capture locally, add a layer file with the `file` exporter, as the base file's header comment describes (`--config` layering) [V]. Collector memory limit in compose is 400M. [V]
- PII: the demo's own config says raw PII is emitted by checkout and payment only when the `emitRawPii` feature flag is on, "off by default". [V] comment in `otelcol-config.yml`.

## 5. Matching attributes

Stability is from `semantic-conventions/model/**/registry.yaml` at the commit above. [V]

| Static entity | Runtime attributes (preferred first) | Stability | OBI emits it? |
|---|---|---|---|
| Service | `service.name`, `service.namespace`, `service.instance.id` (resource) | stable | Yes. Name from executable, `OTEL_SERVICE_NAME` in the process env, or Kubernetes metadata (`CONFIG.md:801`). SDK agents set it from `OTEL_SERVICE_NAME`. |
| Service peer | `server.address` + `server.port` on client spans; `service.peer.name` (OBI opt-in) | `server.*` stable; `service.peer.name` and `peer.service` are deprecated in semconv ("Use `server.service.name`...") | `service.peer.name` is opt-in only (`spans.md`). Do not rely on it. |
| HTTP endpoint | `http.request.method` + `http.route` (server spans) | stable | `http.route` only "if route collection is enabled and the route was matched". Route heuristics via `routes.*`; `routes.unmatched` default `heuristic`, max path-segment cardinality 10 (`CONFIG.md:626-628`). Client spans carry `url.template` (development), not `http.route`. |
| Raw path | `url.path`, `url.full`, `url.query` | stable | `url.path` off by default on metrics (`attr_defs.go:460,479`); `url.query` on by default on traces (`attr_defs.go:553`). |
| Database | `db.system.name`, `db.namespace` | `db.namespace` stable; `db.system.name` read as stable (enum members have separate marks; not re-checked) | Yes. PostgreSQL namespace is `{database}\|{schema}` (`schemas/obi/groups/db/spans.yaml`). Missing for connections opened before OBI attached. |
| Table or collection | `db.collection.name`, `db.operation.name` | stable | Yes, "if the operation could be parsed". Not extracted from text by semconv rule: "SHOULD NOT be extracted from `db.query.text`". |
| Query shape | `db.query.summary` | stable | Recommended on `obi.db.sql.client` when derivable. |
| Raw query | `db.query.text` | stable, but semconv says non-parameterised text SHOULD NOT be collected by default without sanitisation (`docs/db/database-spans.md:303`) | `opt_in`, default off (`attr_defs.go:549`). Sanitiser exists in config v2 only: `db.sanitize_query_text` (`config-v2.md:582`); in v1 the field is `yaml:"-" env:"-"` (`pkg/config/ebpf_tracer.go:191`). |
| Messaging | `messaging.system.name`, `messaging.destination.name`, `messaging.operation.type` | `messaging.destination.name` development; `messaging.system` is deprecated in favour of `.system.name` | OBI documents Kafka topic lookup may fail for fetch API versions 13+. |
| Code | `code.function.name`, `code.file.path`, `code.line.number` | stable | Not emitted by OBI. |

Edge types in the service graph connector depend on span kind pairs: client/server, producer/consumer, and client spans with a DB name. [V] `connector.go`.

Match keys must be normalised before join: `service.name` can differ between OBI (executable name) and SDK agents (env). Environment `service.namespace` is set in the demo as `${OTEL_SERVICE_NAMESPACE}` (`demo/.env`). [V]

## 6. Reusable parts

- OBI binary or image as the eBPF observer; the `obi` Collector receiver if a single Collector process is preferred. Reuse as an external process, not as a Go dependency; AppIntel is Rust-first and the adapter should consume OTLP. [P]
- `collector-contrib` `service_graph`, `span_metrics`, `redaction`, `transform`, `file` as the processing and capture chain. [P]
- OBI's Weaver-compatible telemetry registry (`schemas/obi/`, `site/docs/*.md`) as a machine-readable list of what OBI can emit. [V]
- Semantic conventions registry (`model/`) for the attribute vocabulary of the evidence schema. [P]
- The demo as a known-topology fixture to test the adapter against, with SDK output (not zero-code). [P]

## 7. Licenses

- OBI, Beyla, collector-contrib, opentelemetry-demo, semantic-conventions: Apache License 2.0 (`LICENSE`, line 2 "Version 2.0, January 2004" in each). [V]
- OBI's kernel-side eBPF programs declare `char __license[] SEC("license") = "Dual MIT/GPL"` (for example `bpf/watcher/watcher.c:13`, `bpf/tpinjector/tpinjector.c:59`); `bpf/bpfcore/` also contains `LICENSE.LGPL-2.1`. This is the usual kernel-licence declaration so programs may call GPL-only helpers; it matters if AppIntel ever redistributes the compiled BPF objects. A legal read has not been done. [V] for the strings, [A] for the implication.
- No GPL runtime library is linked by AppIntel if OBI runs as a separate process. [A]

## 8. Limits and risks

1. **Linux-only eBPF.** No macOS native path. Developer machines here are macOS (Darwin). [V] `SUPPORT_MATRIX.md`.
2. **Privilege.** Needs root or capabilities; `--privileged` in the documented example. With `OTEL_EBPF_ENFORCE_SYS_CAPS=false` (default) missing capabilities only warn and later fail with a verifier log. [V]
3. **Observing a customer's production host with a kernel agent is a security decision**, not a reading step. For the proof of concept, run only against a test deployment the user owns. [P]
4. **Not all defaults are private.** `url.query` is on by default for traces with a default redaction list for known keys such as `token` (`query_redaction_linux_test.go`: defaults redact `token`); other personal data in query strings (emails, ids) is not matched. `url.full` carries the same. DB `server.address` can be an IP of a person's device in some topologies. [V] code; [A] on real-world leakage.
5. **Opt-ins that capture content**: `db.query.text`, `http.request.header`, `http.*.body.content`, `payload_extraction.*` (all `false` or opt-in by default), GenAI inputs/outputs (`attr_defs.go:553-560`, `CONFIG.md:267-387`). AppIntel must never enable them. [V]
6. **Cardinality and sampling.** `span_metrics` without `aggregation_cardinality_limit` can grow with high-cardinality routes; `service_graph` store TTL 2s drops late pairs (counted in `_unpaired_spans_total`); OBI's heuristic route matcher can merge or split routes. [V] READMEs and `CONFIG.md`.
7. **Pre-existing connections** miss DB namespace and prepared statements. [V]
8. **Coverage is traffic-driven.** An endpoint, table or host that no one calls during the observation window will not appear. Absence is "not observed", never "does not exist". [P] (follows AGENTS.md epistemic rules)
9. **Stability.** Service graph and span metrics connectors and `obi` receiver are alpha; redaction is beta for traces; OBI messaging, non-SQL DB and gRPC spans are `development`; `url.template`, `messaging.destination.name` are `development` in semconv. Attribute names may change. [V]
10. **Encrypted traffic.** Matrix shows TLS "Yes" for most protocols; some protocols (AMQP, MQTT, NATS, Aerospike) are plaintext only or heuristic. [V]
11. **Redaction is not certification.** The redaction processor README says so itself; AppIntel must not claim compliance from it. [V]
12. **Fast-moving versions.** OBI's Docker page says `main` and `latest` have "no compatibility guarantees"; pin `v1.0.0`-style tags. [VC]

## 9. Smallest local setup

Not executed. Written from the READMEs and `obi/examples/otel-collector/config.yaml` above. [P]

Goal: service graph plus DB and outbound-call spans, no payloads, captured to a file.

1. **Subject**: any app with an HTTP endpoint and a database on Linux; or the demo with its own SDK output (no eBPF), which already yields all of: HTTP server and client spans, PostgreSQL spans via `astronomy-db` and Valkey (`valkey-cart`); Kafka is not in `compose.yaml`, so messaging spans were not confirmed.
2. **Observer** (pick one):
   - eBPF: OBI container, `--pid=host`, minimal capabilities, `OTEL_EBPF_OPEN_PORT=<app port>`, pinned tag, OTLP to the Collector.
   - SDK: the language's zero-code launcher with `OTEL_EXPORTER_OTLP_ENDPOINT` pointing at the Collector.
3. **Collector-contrib** pipeline sketch:

```yaml
receivers:
  otlp: { protocols: { grpc: {}, http: {} } }
processors:
  redaction:
    allow_all_keys: false          # fail closed
    allowed_keys: [service.name, service.namespace, service.instance.id,
      http.request.method, http.response.status_code, http.route, url.template,
      server.address, server.port, network.peer.address, network.peer.port,
      db.system.name, db.namespace, db.collection.name, db.operation.name,
      db.query.summary, messaging.system.name, messaging.destination.name,
      messaging.operation.type, error.type, rpc.system.name, rpc.method]
    summary: info
connectors:
  service_graph:
    virtual_node_peer_attributes: [db.namespace, db.system.name, server.address]
  span_metrics:
    aggregation_cardinality_limit: 5000
exporters:
  file/traces: { path: /data/traces.jsonl, create_directory: true }
  file/metrics: { path: /data/metrics.jsonl, create_directory: true }
service:
  pipelines:
    traces:  { receivers: [otlp], processors: [redaction], exporters: [file/traces, service_graph, span_metrics] }
    metrics: { receivers: [service_graph, span_metrics], exporters: [file/metrics] }
```

Allow-list rather than deny-list: `url.query`, `url.full`, `url.path`, `db.query.text` and header attributes are dropped because they are not allowed. If OBI is used, resource attributes (for example `k8s.*`) are also not in the list; add them deliberately. The key list is [P], and `virtual_node_peer_attributes` replaces the default order, so confirm it does not hide `peer.service.name` use. [A] about whether `redaction` operates on resource attributes (README says span, log and datapoint attributes only), so `service.*` resource attributes should pass untouched; test this. [A]

4. **Privacy defaults of this setup**: nothing leaves the machine (file exporter only); no API calls; bodies, headers and SQL text are not collected by OBI or are stripped by the allow-list.

## 10. Recommendation

1. Use **OTLP traces as the runtime evidence format**, produced by either OBI or an SDK agent, with the Collector chain above. Treat OBI and the SDK agents as interchangeable producers behind an adapter. [P]
2. **eBPF is optional for the proof of concept.** Start with SDK zero-code agents or the demo on macOS-hosted Docker, because OBI needs a Linux host with BTF and privileges and Docker Desktop viability is unverified. Add OBI on a Linux VM as the second producer. [P]
3. **Use upstream OBI, not Beyla.** Beyla is a distribution of the same code and defers development upstream. [V]
4. **Make the allow-list redaction step mandatory** in AppIntel's capture config, never enable `db.query.text`, header, body or GenAI attributes, and drop `url.query`/`url.full`. Mark runtime observations as "observed" evidence with a window and coverage note; never infer absence. [P]
5. **Match order**: service by `service.name`+`service.namespace`; endpoint by method+`http.route`; database by `db.system.name`+`db.namespace`+`db.collection.name`; external host by `server.address`+`server.port`. Do not match to code from eBPF data. [P]
6. This does not contradict AGENTS.md principles. A possible conflict with the planning brief is listed in uncertainty (item 2).

## 11. Remaining uncertainty

1. Whether OBI runs usefully inside Docker Desktop on macOS (kernel, BTF, PID namespace). Needs a test on the user's machine or a Linux VM; not attempted.
2. The ticket assumes "OpenTelemetry successor to Beyla". Confirmed, but Beyla is still a maintained Grafana distribution, not archived. The planning brief was not re-read for other assumptions, so any "eBPF works on developer laptops" assumption in it is unverified.
3. Default SQL statement behaviour for Python, Node and .NET zero-code agents (only Java's default was read).
4. Real content of OBI's default `metrics.features` value `1536` and whether it enables service-graph metrics by default.
5. Whether the `redaction` processor touches resource attributes; whether `service_graph` correctly pairs OBI client spans to server spans without context propagation (`ebpf.context_propagation` defaults to `disabled`, `CONFIG.md:196`), which affects cross-service edges. Without propagation, OBI cannot link a client span in service A to the server span in service B in the same trace, so `service_graph` may show only virtual-node edges. [A] Needs a test.
6. Legal reading of the "Dual MIT/GPL" BPF object licence strings.
7. Exact stability of `db.system.name` and the semconv release these commits correspond to.
8. Overhead: the matrix warns Redis tracing "can materially increase Redis CPU usage at high request rates". No measurements were taken.
9. PHP and other SDK zero-code pages were not read.
10. Web page content was read through a summarising fetch tool, not verbatim.

## Evidence links

- OBI repository: https://github.com/open-telemetry/opentelemetry-ebpf-instrumentation (`SUPPORT_MATRIX.md`, `TELEMETRY.md`, `VERSIONING.md`, `devdocs/config/CONFIG.md`, `devdocs/config/version-2.0/config-v2.md`, `schemas/obi/groups/db/spans.yaml`, `site/docs/spans.md`, `site/docs/metrics.md`, `pkg/export/attributes/attr_defs.go`, `collector/factory.go`, `examples/otel-collector/config.yaml`)
- Beyla: https://github.com/grafana/beyla (`README.md`, `go.mod`, `docs/sources/beyla-and-obi/`)
- Collector contrib: https://github.com/open-telemetry/opentelemetry-collector-contrib (`connector/servicegraphconnector/{README.md,connector.go,metadata.yaml}`, `connector/spanmetricsconnector/README.md`, `processor/redactionprocessor/README.md`, `processor/transformprocessor/metadata.yaml`, `exporter/fileexporter/README.md`)
- Demo: https://github.com/open-telemetry/opentelemetry-demo (`compose.yaml`, `.env`, `src/otel-collector/otelcol-config.yml`)
- Semantic conventions: https://github.com/open-telemetry/semantic-conventions (`model/http|db|url|messaging|code|service|peer/`, `docs/db/database-spans.md`)
- https://opentelemetry.io/docs/zero-code/obi/setup/docker/
- https://opentelemetry.io/docs/zero-code/
- https://opentelemetry.io/docs/zero-code/java/agent/ and `/instrumentation/`
- https://opentelemetry.io/docs/zero-code/python/
- https://opentelemetry.io/docs/zero-code/js/
- https://opentelemetry.io/docs/zero-code/dotnet/
- https://opentelemetry.io/docs/zero-code/go/
