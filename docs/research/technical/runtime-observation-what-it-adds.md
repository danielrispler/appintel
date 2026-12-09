Status: draft
Date: 2026-12-09
Ticket: [#46 Runtime observation: what OpenTelemetry adds to the static model](https://github.com/danielrispler/appintel/issues/46)

# Runtime observation: what OpenTelemetry adds to the static model

Marking used below: **[V]** verified by reading a file in the subject repository (path and line given), **[A]** assumption or not verified (needs a live capture or a source read not done here), **[P]** proposal. Nothing was built, executed or captured. Docker was not running and was not started. Paths are relative to the OpenTelemetry demo root unless stated.

## Short answer

1. **Include runtime observation in the PoC, as a small optional adapter that reads OTLP files, not as a core component.** The static side already recovers the declared topology of the demo almost completely: service names, gRPC edges, ports, the Kafka topic, both PostgreSQL schemas with table names, the Valkey store. [V] sections 5.1 and 5.2. Runtime adds three things static analysis cannot give: which declared things are live, what is actually called (including hosts and tables hidden behind configuration), and volumes. Of those, only "declared but never observed" and "observed but not declared" matter for GDPR. [P]
2. **Matching key**: join runtime to static by a normalised **service identity** (`service.namespace` + `service.name`, matched to the compose service key, which equals `OTEL_SERVICE_NAME` for every service checked) and by a **peer key** (`server.address` + `server.port`, matched to the host and port in the static `*_ADDR`, `DB_CONNECTION_STRING`, `VALKEY_ADDR`, `KAFKA_ADDR` values). Endpoints match on `http.request.method` + `http.route` or `rpc.service` + `rpc.method`. Tables and topics match on `db.collection.name` and `messaging.destination.name` only when the instrumentation emits them, which the demo shows is not guaranteed. [P]
3. **The demo has no external hosts.** A grep of `src/` found no application-level call to a third-party host; the only hits were documentation, templates and commented defaults in `src/grafana/grafana.ini`. [V] The most GDPR-relevant runtime-only fact, "actual external hosts contacted", therefore cannot be demonstrated on this application. That is a limit of the one application, not evidence it never matters. [A]
4. **The demo's own collector config is not a safe capture configuration.** Redaction runs on the traces pipeline only; logs and metrics pass with no redaction; `url.query`, client IP and user agent are emitted by Envoy; user and session identifiers are span attributes. [V] section 6.

## 1. Question and scope

Does the PoC include runtime observation, and what is the key that matches a span to a static entity (service, endpoint, datastore table, external host, message queue)? One application only: the OpenTelemetry demo. Method per the ticket: list what its instrumentation and collector configuration would emit, list what static reading of the same repository reveals, compare. A live capture was not possible (no container runtime running).

Starting points read: `AGENTS.md`, `docs/research/open-source/runtime-observation-opentelemetry.md` (earlier research, ticket #6, "the earlier note"), `docs/research/open-source/architecture-and-deployment-discovery.md`, `GLOSSARY.md`.

## 2. Alternatives considered

| Option | Verdict |
|---|---|
| A. No runtime observation in the PoC | Viable. Static analysis covers the declared topology (section 5.2). Loses the "declared but dead" and "live but undeclared" signals. |
| B. Runtime observation as an optional adapter reading OTLP JSON files from a Collector `file` exporter | Recommended. Matches the earlier note's adapter shape and keeps live infrastructure out of the core. [P] |
| C. Runtime observation as a live component (Collector or eBPF agent run by AppIntel) | Not for the PoC. Needs a running target, privileges (eBPF) and a security decision about observing a real host. Earlier note, section 8. |

## 3. Repository and versions

| Item | Value |
|---|---|
| Repository | `open-telemetry/opentelemetry-demo`, local clone `prototypes/storage-bench/data/real-src/otel-demo` |
| Commit | `449b6a4a4761e71848a6e70230a30022c48c7d09` (`refs/heads/main`; read from `.git/refs/heads/main`). Graphify output was built at the same commit (`graph.json` field `built_at_commit`). [V] |
| Demo version | `IMAGE_VERSION=3.1.0` (`.env:2`) |
| Pinned runtime | Collector contrib `0.166.0`, Java agent `2.34.0` (`.env`, build args) [V] |

This commit is newer than the one in the earlier note (`a0ee7bd6`). Differences found: Kafka, accounting and fraud-detection moved to `compose.full.yaml`; an agentic stack (`agent`, `mcp`, `chatbot`) is in `compose.agent.yaml`; the collector config now includes a `redaction` and `transform/redact_sensitive_data` step and no `service_graph` connector. [V]

Semantic conventions were not re-cloned. Attribute names below come from the demo's own code and from the earlier note's reading of the `semantic-conventions` registry at commit `7292ae88`. [V] for the demo, [A] for any claim about current semconv stability beyond the earlier note.

## 4. Method

1. Read each service's instrumentation entry points, `compose*.yaml`, `.env`, `src/otel-collector/otelcol-config.yml`, `src/frontend-proxy/envoy.tmpl.yaml`, `telemetry-schema/`, `test/telemetry/services.py`.
2. Read the Graphify graph (`graph.json`, 8,675 nodes, 13,267 links) to see what a static code-graph pass yields for the same facts.
3. Compare per fact type.

## 5. Findings

### 5.1 What spans and metrics carry, per service, and who produces it

Services read: those in `compose.yaml` plus those in `compose.full.yaml` and `compose.agent.yaml`. "Auto" means emitted by an instrumentation library or agent without per-call code; "manual" means code in the repository sets it.

| Service | Language, how instrumented | Service name source | Facts emitted [V unless marked] |
|---|---|---|---|
| ad | Java, `-javaagent` jar via `JAVA_TOOL_OPTIONS` (`src/ad/Dockerfile:28-29`) | `OTEL_SERVICE_NAME=ad` (`compose.yaml:59`) | Auto: gRPC server spans (RPC service and method), HTTP and gRPC metrics. Manual: `session.id`, `enduser.id`, `demo.ad.*` (`AdService.java:195-230`). |
| cart | .NET, SDK in code: ASP.NET Core, StackExchange.Redis, gRPC client, HTTP client (`src/cart/src/Program.cs:74-80`) | `OTEL_SERVICE_NAME=cart` | Auto: server spans, Redis client spans (command, server address; exact attribute names [A]). |
| checkout | Go, **compile-time instrumentation**: `go tool otelc go build` (`src/checkout/Dockerfile:20`), `otelc` in `go.mod` | `OTEL_SERVICE_NAME=checkout` | gRPC and HTTP spans by `otelc` [A: span content not read]. Manual: `user.id`, Kafka producer span with `messaging.system`, `messaging.destination.name`, `messaging.operation`, partition, and hard-coded `peer.service=kafka` (`main.go:687-693`). PII attributes only under `emitRawPii` (`main.go:200-206`). Imports `semconv/v1.24.0`. |
| product-catalog | Go, `otelgrpc` server handler and `otelsql` (`main.go:193`, `72-90`) | `OTEL_SERVICE_NAME=product-catalog` | Auto: gRPC server spans; SQL client spans with DSN-derived attributes (`otelsql.AttributesFromDSN`) plus `db.system.name=postgresql` set manually (`main.go:72-74`). Whether table or query text appears is [A]. Imports `semconv/v1.38.0`. |
| accounting | .NET, auto-instrumentation plus one `ActivitySource` (`Dockerfile:46`, `Consumer.cs:36,63`) | `OTEL_SERVICE_NAME=accounting` | Auto: Kafka consumer, Npgsql or EF Core spans [A: not confirmed which]. Manual: `order-consumed` internal span. |
| fraud-detection | Java agent, `OTEL_INSTRUMENTATION_KAFKA_EXPERIMENTAL_SPAN_ATTRIBUTES=true` (`compose.full.yaml:79`) | `OTEL_SERVICE_NAME=fraud-detection` | Auto: Kafka consumer spans with topic. |
| payment | Node.js, `--require @opentelemetry/auto-instrumentations-node/register` (`src/payment/Dockerfile:31`) | `OTEL_SERVICE_NAME=payment` | Auto: gRPC server. Manual: `demo.payment.*`; card number and cvv only under `emitRawPii` (`charge.js:39,70-73`). |
| email | Ruby, SDK with Sinatra instrumentation (`email_server.rb:49-50`) | `OTEL_SERVICE_NAME=email` | Auto: HTTP server span with route `/send_order_confirmation`. |
| frontend | Next.js (server) plus browser SDK as `frontend-web` | `OTEL_SERVICE_NAME=frontend`, `WEB_OTEL_SERVICE_NAME=frontend-web` (`compose.yaml:287,292`) | Auto: server HTTP, fetch and XHR, document load, user action. Manual: `session.id` and `enduser.id` via processors (`EnduserIdProcessor.ts`), `demo.synthetic_request`. URL path used without query in the app logger (`InstrumentationMiddleware.ts:19`), but the query is not removed from spans. [A] |
| frontend-proxy | Envoy, native OTel tracer and OTel access logger (`envoy.tmpl.yaml:17-31`, `110-175`) | `service_name: ${OTEL_SERVICE_NAME}` | Spans plus access-log records with `url.full`, `url.path`, `url.query`, `user_agent.original`, `source.address`, `destination.address`, `upstream.host`, `url.template` set to Envoy's `%ROUTE_NAME%` (`envoy.tmpl.yaml:150-175`). |
| shipping | Rust, `opentelemetry-instrumentation-actix-web` (`main.rs:7`) | `OTEL_SERVICE_NAME=shipping` | Auto: server spans, client span to quote via `ClientExt`. |
| quote | PHP, `opentelemetry` extension | `OTEL_SERVICE_NAME=quote` | Auto: server spans. Manual: `demo.shipping.quote.*` (`app/routes.php:32-33`). |
| currency | C++ SDK | `OTEL_SERVICE_NAME=currency` | Manual SDK setup (`meter_common.h`); span content not read [A]. |
| recommendation | Java (Spring Boot starter, gRPC library instrumentation, `build.gradle:42-43`) | `OTEL_SERVICE_NAME=recommendation` | Library-level gRPC spans. |
| image-provider, telemetry-docs | nginx with the `-otel` module (`Dockerfile`) | `OTEL_SERVICE_NAME` | Server spans. |
| load-generator | Python, Locust | `OTEL_SERVICE_NAME=load-generator` | Synthetic client spans. Source of the traffic, not part of the application. |
| Collector receivers | Not application spans: `postgresql` receiver with `db.server.query_sample` and `db.server.top_query` events enabled (`otelcol-config.yml:73-79`), `redis`, `nginx`, `docker_stats`, `http_check` | | Server-side metrics and sampled query text. |

Common resource attributes for every service: `service.namespace=opentelemetry-demo`, `service.version=3.1.0`, `service.criticality=<level>` (`.env:48`, `compose.yaml:58`). `service.criticality` is a declared importance label emitted at runtime, not a semantic-convention attribute. [V]

Mixed semantic-convention generations in one application: checkout imports `semconv/v1.24.0`, product-catalog `v1.38.0`, the Collector rewrites span names with `set_semconv_span_name("1.43.0", ...)` (`otelcol-config.yml`), and the demo's telemetry docs are built against schema `1.40.0` (`src/telemetry-docs/Dockerfile:23`). Old and new attribute names (`db.system` vs `db.system.name`, `http.method` vs `http.request.method`) can coexist in one capture. [V] for the versions, [A] for the resulting attribute names. This is the strongest reason the adapter must normalise attribute names before matching.

### 5.2 What static reading reveals for the same facts

| Fact | Static source | Evidence [V] |
|---|---|---|
| Service names | `compose.yaml` service keys; `OTEL_SERVICE_NAME` env per service | Every service in `compose.yaml` that runs application or infrastructure code sets `OTEL_SERVICE_NAME` (17 of them checked by grep; the value equals the compose key in each case seen). The browser `frontend-web` has no compose entry (set only as `WEB_OTEL_SERVICE_NAME`). Graphify holds the keys as nodes (`ad`, `cart`, `checkout`, `astronomy-db`, `valkey-cart`, ...) but as generic YAML nodes beside `build`, `args`, `ports`; it has no service or dependency semantics. |
| Service-to-service gRPC and HTTP edges | `*_ADDR` env vars in compose (`checkout`: `CART_ADDR`, `CURRENCY_ADDR`, `EMAIL_ADDR`, `PAYMENT_ADDR`, `PRODUCT_CATALOG_ADDR`, `SHIPPING_ADDR`, `compose.yaml:139-144`; `frontend`: seven addresses, `:276-283`; `shipping`: `QUOTE_ADDR`; `recommendation`: `PRODUCT_CATALOG_ADDR`), values in `.env` (`CART_ADDR=cart:7070`) | Every one of the 13 edges in `test/telemetry/services.py` `SERVICE_EDGES` (checked by the demo's CI against Jaeger) has a matching `*_ADDR`; the static set is a superset (for example frontend to currency and shipping are declared, and frontend to currency is deliberately left out of the CI list). |
| RPC methods | `pb/demo.proto`: 10 services, 20 `rpc` entries | Not in Graphify (no proto nodes found). Plain parse. |
| HTTP routes | Envoy routes (`envoy.tmpl.yaml:38-100`: `/loadgen/`, `/otlp-http/`, `/jaeger/`, `/grafana/`, `/images/`, `/flagservice/`, `/feature`, default to frontend); Next.js `pages/api/{cart,checkout,currency,data,recommendations,shipping}.ts`; email `POST /send_order_confirmation`; quote `app/routes.php` | Direct reading. |
| Datastore server | `DB_CONNECTION_STRING` (product-catalog `compose.yaml:552`, accounting `compose.full.yaml:38`); `VALKEY_ADDR` (cart); `astronomy-db`, `valkey-cart` compose services | `.env:166-170` |
| Tables | `src/postgresql/init.sql` (`accounting."order"`, `accounting.shipping`, `accounting.orderitem`, `catalog.products`); EF `[Table("order", Schema = "accounting")]` (`Entities.cs`); literal SQL `FROM catalog.products` (`product-catalog/main.go:228`, `LOCK TABLE catalog.products` `:522`) | Graphify has the four tables as nodes from `init.sql`. The link from a service to a table is a code reading, not a Graphify edge. [A: edges not checked] |
| Message queue | `KAFKA_ADDR=kafka:9092`, `KAFKA_TOPIC=orders` (`.env:158-161`); default `"orders"` in `checkout/kafka/producer.go:25`; checkout, accounting and fraud-detection all get `KAFKA_*` env in `compose.full.yaml` | Producer vs consumer role needs code reading. |
| External hosts | None found in application code. Grafana's update and plugin checks (`check_for_updates`, `check_for_plugin_updates`) are commented defaults in `src/grafana/grafana.ini:206-218`; the file itself says these send a GET to `raw.githubusercontent.com` and `grafana.com`. Their effective default is unverified. | Grep of `src/` |
| Kubernetes, Helm | None in this repository (no manifests found). The demo's Kubernetes deployment lives in a separate Helm chart repository, not read. | `find` for kube, helm, chart names returned nothing |
| Declared telemetry contract | `telemetry-schema/` (Weaver registry: custom `demo.*` attributes, per-service groups, metrics) and `test/telemetry/services.py` (which service emits which signal) | Covers custom attributes only; no `db.*`, `server.*`, `http.route` entries were found in it. |

Graphify yields 8,047 `code` nodes, 587 `concept`, 41 `rationale`; relations are mainly `contains`, `references`, `method`, `imports`, `calls` (824). [V] It has no relation type for service-to-service calls, datastore access or message production; those must come from AppIntel's own extraction. [V] relation counts, [A] on what AppIntel extraction adds.

### 5.3 Comparison per fact type

"Static" = recoverable from the repository. "Runtime" = needs spans or metrics. Reliability is the reliability of the runtime-to-static match.

| Fact type | Static only / runtime only / both | GDPR relevance of the runtime part | Stable matching attribute | Match reliability |
|---|---|---|---|---|
| Service existence and name | Both | Low | `service.namespace` + `service.name` to compose key / `OTEL_SERVICE_NAME` | High where `OTEL_SERVICE_NAME` is set (all compose services checked). The browser service `frontend-web` has no compose entry: unmatched by design. Instance identity (`service.instance.id`) is not in the demo's resource attributes [A]. |
| Service version, criticality | Both (compose env declares it; runtime echoes it) | Low | resource `service.version`, `service.criticality` | High. Redundant with static. |
| Service-to-service edge | Both. Static: `*_ADDR`. Runtime: client span peer and server span in the callee | Medium: shows which declared processors are actually in the data path | `server.address` + `server.port` on client span, matched to host and port in `*_ADDR`; or trace parent/child across `service.name` | High for synchronous gRPC and HTTP (CI test asserts the 13 edges). Fails for async Kafka: producer and consumer spans are in separate traces (`services.py` comment). |
| Endpoint (HTTP route) | Both. Static: Envoy routes, Next API files, framework routes | Medium: live vs dead endpoints; undeclared routes | `http.request.method` + `http.route`; `url.template` for client spans | Medium. `http.route` depends on the framework instrumentation; for Envoy the route name goes into `url.template` (`envoy.tmpl.yaml:173`), not `http.route`. [A] for other frameworks. |
| RPC method | Both. Static: `demo.proto` | Low | `rpc.service` + `rpc.method` (or the newer `rpc.system.name` form, [A]) | High, value strings come from proto names. Attribute key varies by instrumentation generation. |
| Datastore server (host) | Both | Medium: which processor hosts store data | `db.system.name` (or `db.system`) + `server.address` + `server.port`, matched to the DSN or `*_ADDR` host | High if the client emits the server address. product-catalog gets it from `AttributesFromDSN` [A: not read]. Redis from StackExchange.Redis instrumentation [A]. |
| Datastore database and schema | Both | Medium | `db.namespace` | Medium. PostgreSQL namespace form varies by instrumentation (the earlier note records `{database}|{schema}` for OBI); the join needs a normalised form. [A] |
| Table | Static primary. Runtime only if emitted | **High if observed**: which tables a service actually touches | `db.collection.name` | **Low for this demo.** product-catalog uses `database/sql` with literal SQL; whether `otelsql` parses a table name is unverified [A]. Semconv says the collection name should not be extracted from `db.query.text` (earlier note). Getting the table from query text would require `db.query.text`, which section 6 recommends dropping. Net: runtime table-level evidence likely needs sanitised query text or a summary attribute (`db.query.summary`) [A]. |
| Query shape or statement | Static only (SQL literal in code) | Medium | not matched | Not collected (see section 6). |
| Message queue and topic | Both. Static: `KAFKA_ADDR`, `KAFKA_TOPIC=orders` | Medium | `messaging.system` + `messaging.destination.name` (`orders`), producer and consumer role from span kind | High for the topic name on the producer span (manual, `main.go:690-691`); consumer side [A]. Role (producer/consumer) is a static-code fact; runtime confirms. |
| External host contacted | Static where hardcoded or configured; runtime where resolved from config or defaults | **High in general; none to show here** | `server.address` + `server.port` on client spans, `peer.service` is deprecated and in this demo hard-coded to the string `kafka` (`main.go:688`) | High for the join key, but not demonstrated: the demo contacts no third-party host in application code. Grafana update checks are the only candidate and are unverified. |
| Endpoint or table or topic never called in the window | Static only | n/a | n/a | Absence of a span is "not observed", never "does not exist". Example in the demo: frontend to currency is declared (`CURRENCY_ADDR`) but left out of the CI edge list because only a rare browser task triggers it (`services.py`). |
| Call volume, latency, error rate | Runtime only | Low for GDPR; useful for ranking | span metrics by `service.name`, route, status | Not a matching question. Defensible only with a stated window. |
| Which flag-gated behaviour is on | Runtime only (flagd state) | **Medium to high**: `emitRawPii` changes whether personal data enters telemetry | feature-flag attributes, flagd config | Static shows the flag and its default `off` (`src/flagd/demo.flagd.json:86-97`); runtime shows the actual value. |
| Personal data in telemetry itself | Static: attribute names set in code | **High** | attribute keys `user.id`, `user.email`, `session.id`, `enduser.id`, `demo.payment.card_number` | Static reading finds every setter (listed in section 6). Runtime confirms which values appear, but AppIntel should not collect the values. |

Summary of the three classes:
- **Static only**: query text, table definitions, route and RPC inventories before use, flag defaults, declared-but-rare edges.
- **Both**: service identity, sync edges, endpoints, RPC methods, datastore host, topic name.
- **Runtime only**: live or dead status within a window, call volume, effective flag values, hosts reached through configuration not in the repository.

### 5.4 Runtime-only facts that matter for GDPR

1. **Hosts or stores reached but not declared in the repository.** Matches on `server.address` + `server.port`. A runtime peer with no static counterpart is a finding (candidate undeclared processor). A static address with no runtime peer is not a finding by itself (not observed). [P]
2. **Which tables and topics a service actually touches.** Matches on `db.collection.name` and `messaging.destination.name`, subject to the table limit above.
3. **Effective feature-flag state** (for example `emitRawPii`). Not an attribute match; it is a separate runtime source (flagd). [V] that the flag exists and gates personal data in checkout and payment.
4. **Whether sensitive endpoints are live** (checkout, payment). Matches on method + route or RPC method.

Call volume and latency do not bear on GDPR claims; skip them in the PoC. [P]

## 6. Privacy risks of collecting runtime data, and the minimal safe collection

Risks found in the demo. All [V] unless marked.

| Risk | Where |
|---|---|
| User and session identifiers as span attributes | `user.id` (`checkout/main.go:196`), `session.id` and `enduser.id` (`AdService.java:195,200`, `EnduserIdProcessor.ts:16`). These are pseudonymous personal data under GDPR. |
| `emitRawPii` flag | Adds `user.email`, `demo.payment.card_number`, `demo.payment.card_cvv` in checkout and payment spans (`checkout/main.go:200-206`, `payment/charge.js:70-73`). Default `off` (`demo.flagd.json:86-97`); the flag is toggled at runtime by flagd. |
| Query strings | Frontend calls carry `sessionId` as a query parameter (`Api.gateway.ts:20`, `pages/api/cart.ts:16`). Envoy emits `url.query` and `url.full` (`envoy.tmpl.yaml:166-171`). Browser fetch and XHR spans carry the URL [A: attribute not read]. |
| Client network identity | Envoy access log body includes `X-Forwarded-For`, user agent, `%DOWNSTREAM_REMOTE_ADDRESS%`, and attributes `source.address` and `user_agent.original` (`envoy.tmpl.yaml:121-175`). These go out as OTLP logs. |
| Redaction covers traces only | The `transform/redact_sensitive_data` and `redaction` processors are in the traces pipeline only; logs use `transform/sanitize_logs` and `transform/browser_events` (formatting, not redaction); metrics have none (`otelcol-config.yml`, `service.pipelines`). So the Envoy access logs and PostgreSQL events above are not redacted. |
| Redaction is a denylist | `redaction.allow_all_keys: true` with `blocked_key_patterns` for `card_pin`, `password`, `secret`; `user.id`, `session.id`, `url.query` pass. The config comment states collector-side redaction is a fallback. |
| Sampled SQL text | The `postgresql` receiver enables `db.server.query_sample` and `db.server.top_query` events (`otelcol-config.yml:73-79`) and sends them through the logs pipeline. They may contain statement text and literal values [A]. |
| Database credentials in config | `.env` contains `POSTGRES_PASSWORD=changeit`; connection strings embed the password (`compose.yaml:552`). A capture of environment or process arguments would include them. Not a span issue, but relevant if AppIntel reads compose files. |

Minimal safe collection settings for AppIntel's own capture. [P], not tested.

1. Collector-side **allow-list** redaction (the fail-closed default of the `redaction` processor), on traces, logs and metrics. The earlier note's key list (section 9) is a starting point: `service.name`, `service.namespace`, `http.request.method`, `http.route`, `server.address`, `server.port`, `db.system.name`, `db.namespace`, `db.collection.name`, `messaging.system.name`, `messaging.destination.name`, `rpc.service`, `rpc.method`, `error.type`. Add the legacy-name variants the demo emits (`db.system`, `http.method`, `messaging.system`, `messaging.operation`) so older instrumentation is not silently dropped. Because that list is allow-based, `user.id`, `session.id`, `enduser.id`, `url.query`, `url.full`, `source.address`, `user_agent.original` and `db.query.text` are dropped by default.
2. **Do not collect logs**; the facts needed are in traces. Drop the logs pipeline and the `postgresql` events.
3. Never enable `db.query.text`, header or body capture. Match tables from static code and treat runtime table evidence as optional.
4. Run with the `emitRawPii` flag off and record its observed value as a runtime observation.
5. Write to a local file only; keep the window and the span count in the evidence record. [P]
6. Hash-based join on a personal identifier is out of scope: AppIntel needs no user-level values.

## 7. Reusable parts

- Collector `file` exporter and `otlpjsonfilereceiver`, as in the earlier note (section 4.2 there). [P]
- The demo's `test/telemetry/services.py` `SERVICE_EDGES` as a ground-truth edge list for evaluating the static edge extractor and the runtime join. It is declared by the demo maintainers and checked by their CI against Jaeger. [V]
- `telemetry-schema/` (Weaver definitions) as a machine-readable list of the demo's custom attributes, including `user.id`. [V]
- The demo as a known-topology fixture; no change to the earlier note's proposal. [P]

## 8. Licence

The demo is Apache-2.0 (`LICENSE` at the repository root). Not re-checked beyond the file's presence; licences of the Collector and instrumentation libraries are in the earlier note. [A]

## 9. Limits and risks

1. **No live capture.** Every statement about what a span "would carry" is derived from code and configuration, not from observed output. Attribute names, especially for `otelsql`, StackExchange.Redis, `otelc`, Envoy and the nginx module, are unverified (marked [A]).
2. **One application, no external hosts.** The key result for external hosts is untested on this subject.
3. **Mixed semantic-convention versions** across services (section 5.1) make attribute-name normalisation a required adapter step, not an option.
4. **Async edges are not parent/child.** Kafka producer and consumer spans are in separate traces; the join must use topic name, not trace structure. [V] `services.py` comment.
5. **Coverage is traffic-driven**, and the load generator is synthetic. Absence is "not observed".
6. **Demo is not typical.** It is built to be well-instrumented and it exposes `emitRawPii` deliberately. Real applications will have less instrumentation and no declared telemetry schema.
7. **Compile-time instrumentation (`otelc`) is used in the demo's checkout service**, and the earlier note listed that route as work-in-progress and not evaluated. This changes the earlier note's picture of Go coverage; nothing was tested here. [V] `src/checkout/Dockerfile:20`.

## 10. Recommendation

1. **Include runtime observation in the PoC as an optional, file-based adapter** (alternative B). It does not block the static pipeline and can be absent. Runtime facts are stored as `observed` claims with a window and a coverage note; they never overwrite static claims. [P]
2. **Matching key**, applied in this order [P]:
   - service: `service.namespace` + `service.name` to compose service key or `OTEL_SERVICE_NAME`; unmatched runtime services are kept as candidates, not discarded (the browser `frontend-web` case).
   - peer (service, datastore, external host): `server.address` + `server.port` to static host and port from `*_ADDR`, DSNs and similar settings; for a client span with no static counterpart, record an undeclared peer.
   - endpoint: method + `http.route`, or `rpc.service` + `rpc.method` against `.proto`.
   - topic: `messaging.destination.name` against the configured topic.
   - table: `db.collection.name` when emitted; otherwise leave the table link as static only.
3. **Normalise attribute names first** (old and new semconv generations) in the adapter.
4. **Use the allow-list capture in section 6**; do not reuse the demo's collector config as a safe baseline.
5. **Treat the demo's `SERVICE_EDGES` as the evaluation fixture** for the edge join (13 edges).
6. Whether to make the adapter a PoC deliverable or a stretch item belongs to the "Overall system architecture" ticket (#16) and the PoC scope ticket (#19); this document only supplies the cost and what it adds. This does not contradict any recorded decision read for this task (AGENTS.md principles; earlier note's recommendation 1 and 5 are consistent).

## 11. Remaining uncertainty, and what a live capture must confirm

A live capture of a short run (the demo in `compose.yaml` plus `compose.full.yaml`, collector with a `file` exporter and the allow-list) would need to confirm:

1. Actual attribute names per service: `db.*` and `server.*` from product-catalog (`otelsql`), cart (StackExchange.Redis), accounting (Npgsql or EF Core); `rpc.*` from each gRPC stack; `http.route` from Sinatra, Next.js, nginx and Actix.
2. Whether any SQL span carries `db.collection.name`, and whether `db.query.text` is present by default for `otelsql` and the .NET and Java agents.
3. Whether `server.address` equals the compose host name (`astronomy-db`, `valkey-cart`, `kafka`) so the join to `*_ADDR` works without DNS resolution.
4. Whether `service.name` is identical in spans, metrics and logs for every service, and which attribute names coexist (the mixed-semconv concern).
5. What the Envoy spans and logs carry in `http.route` versus `url.template`, and whether `url.query` and `source.address` reach the Collector.
6. What `otelc` emits for checkout's gRPC and HTTP clients, and whether the Kafka producer span has the `server.address` of the broker.
7. What the PostgreSQL receiver events contain, and whether the Collector redaction touches resource attributes.
8. Whether any external host is contacted at runtime (for example by Grafana or the Collector).
9. The effective default for Grafana update checks.
10. Not examined at all: the Helm chart's Kubernetes deployment, the agentic stack (`agent`, `mcp`, `chatbot`) beyond service names, `flagd-ui`, `opamp-server`, `src/react-native-app`.

## Evidence

Subject repository, commit `449b6a4a4761e71848a6e70230a30022c48c7d09`:

- `compose.yaml`, `compose.full.yaml`, `compose.agent.yaml`, `.env`
- `src/otel-collector/otelcol-config.yml`
- `src/frontend-proxy/envoy.tmpl.yaml`
- `src/{ad,cart,checkout,product-catalog,accounting,payment,email,shipping,quote,frontend,fraud-detection,recommendation,currency}` (instrumentation entry points as cited)
- `src/postgresql/init.sql`, `pb/demo.proto`, `src/flagd/demo.flagd.json`
- `telemetry-schema/`, `test/telemetry/services.py`, `test/telemetry/test_traces_edges.py`
- Graphify output: `prototypes/storage-bench/data/graphify-out/otel-demo/graph.json`

Earlier research read: `docs/research/open-source/runtime-observation-opentelemetry.md`, `docs/research/open-source/architecture-and-deployment-discovery.md`.
