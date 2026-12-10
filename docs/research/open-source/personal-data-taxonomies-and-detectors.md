Status: draft
Date: 2026-12-08
Ticket: [#4 Personal-data taxonomies and detectors we can reuse](https://github.com/danielrispler/appintel/issues/4)

# Personal-data taxonomies and detectors we can reuse

Finding labels: **[V]** verified in source or official page (path or URL given), **[VC]** vendor claim, **[A]** assumption or inference, **[P]** proposal.

## Short answer

**Taxonomies.** Three exist that AppIntel can adopt, and they cover different things.
- fideslang gives a small, working taxonomy: 85 data categories, 56 data uses and 15 data subjects, plus Dataset and System manifest models. [V] It is the best fit as the working vocabulary. Its licence is unclear (see Limits).
- W3C DPV 2.3 gives a much larger, formally modelled vocabulary. Its personal-data module has about 239 terms. It also has the Art. 9 class `SpecialCategoryPersonalData` and vulnerable data-subject classes. [V] It suits export and mapping better than day-to-day use.
- Privado's rules give about 113 field-name patterns grouped into 22 categories. [V] They are a detector rule set, not a taxonomy, and their licence blocks commercial use.

**Detection without reading records.** Three techniques work from metadata and code alone.
- Regex on column or identifier names. piicatcher does this for DB columns and Privado does it for code identifiers. [V]
- Dataflow from named sources to sinks. Privado and HoundDog do this. [V] HoundDog is closed source. Its docs and its published element and sink lists are readable.
- Third-party recognition by matching SDK package names and outbound domains against a catalogue. Privado has about 1,700 SDK rule folders. HoundDog lists about 870 sink rows. [V]

Presidio detects from sample values and so reads data. It is useful only for opt-in sampled scans, or for its patterns and checksum logic. [V]

**Special-category and children's data.**
- No taxonomy has a "special category" flag on each category.
- fideslang puts the flag on the system's privacy declaration (`processes_special_category_data`), and its categories include political opinion, sexual orientation, religion, genetic, biometric and health. A category is special only if the reader knows Art. 9. [V]
- DPV has the explicit class `dpv:SpecialCategoryPersonalData`, and 17 mentions of it in `pd.ttl`. [V]
- Privado marks rows only with `isSensitive` and `sensitivity`. [V]
- Children appear as the category `user.childrens` in fideslang. [V] DPV has `dpv:Child` as a human subject under `VulnerableHuman`. [V] No code detector found infers age.

## Recommendation [P]

1. Use fideslang keys as the internal category, use and subject vocabulary, and keep a mapping table to DPV IRIs. Add a small AppIntel-owned overlay that flags Art. 9 and children's categories, because no source gives that flag per category.
2. Do not copy Privado's rule files into the product. Their Commons Clause licence bars selling a product whose value derives substantially from them. Use them only to learn the rule shape (sources, sinks, collections). Seek written permission, or write our own patterns.
3. Use detector design from piicatcher (metadata detector separate from datum detector) and Presidio (pattern, context, checksum). Run content-reading detectors only if the user opts in, since the engine should not read actual records by default.
4. Parse schemas statically (SQL via sqlparser-rs or libpg_query, Prisma via the PSL crate). Do not use paths that execute user code (see the schema section).
5. Build the third-party catalogue from our own SDK and domain table. Treat Privado, Tracker Radar and Disconnect as reading material only, because of their licences.

## 1 Question

Which taxonomies and rule sets for personal-data categories, purposes and destinations can AppIntel adopt, and how do tools find personal data in code, schemas and database metadata without reading records? (Ticket #4.)

## 2 Alternatives considered

| Candidate | Role | Verdict |
|---|---|---|
| fideslang | taxonomy and manifests | adopt as base vocabulary, resolve licence first |
| W3C DPV 2.3 | formal vocabulary | map to it, use for export |
| Privado rules | code source/sink rules | reference only, licence |
| HoundDog.ai | code scanner | reference only, closed |
| Presidio | value-level recognisers | optional, opt-in scans |
| piicatcher | DB column scanner | design reference only, archived |
| Fides platform | taxonomy host plus DB dataset generator | archived, reference only |
| Tracker Radar, Disconnect, Exodus | domain and tracker lists | licence-limited, see section 8 |

## 3 Repositories examined (all shallow clones, read only, nothing built or run)

| Repo | Commit read | Commit date | Licence | Status |
|---|---|---|---|---|
| ethyca/fideslang | `7c27b5a5cfc8a46a299506fdf116383432813518` | 2026-08-18 | see section 7 | not archived, last push 2026-08-18 [V, GitHub API] |
| ethyca/fides | `e87f3ff835af368defc1ec42dc29ec545a288585` | 2026-06-01 | Apache-2.0 | archived, latest release 2.86.2 on 2026-06-01 [V, GitHub API] |
| Privado-Inc/privado (rules and CLI) | `2de3b2f5ccf2a0d512e72f852e1256bdb032aa55` | 2026-10-14 | LGPL-3.0 plus Commons Clause on `rules/` | active [V] |
| Privado-Inc/privado-core (Scala engine) | `8f6de3b9965ffb0929afe97b288105e9b37a5ab2` | 2024-08-29 | LGPL-3.0 | last commit 2024-08 [V] |
| w3c/dpv | `689d32c0f7c571d32f7f8635ae548fcc1c3ff695` | 2026-11-18 | W3C Software and Document licence | active, v2.3 [V] |
| microsoft/presidio (now data-privacy-stack/presidio) | `b8b8a41f943e05f773db78de16f83c4589186c2d` | 2026-12-07 | MIT | active, analyzer 2.2.366 [V] |
| tokern/piicatcher | `e1eab89843886e4b3c7cd01183fca6240d164745` | 2023-10-12 | Apache-2.0 | archived [V, GitHub API] |
| hounddogai/hounddog (docs and installer only) | `9fe239bc8be955afa7839b41544502da1aadb673` | 2026-12-08 | none declared; see its terms of service | scanner closed [V] |

Other repos were read through the GitHub API only (metadata, single files): prisma/prisma-engines `d1b3f377ca835d73fd50954a5e22128b9ebdd6b8`, drizzle-team/drizzle-orm `3bcb6a27ec1f4f1602aeeb0af2f5aec61010d72d`, ariga/atlas-provider-gorm (README).

Local clones: `/private/tmp/claude-501/-Users-danielrispler-work-appintel/49a4c2c5-24ed-4093-85d5-4f44dd4cf0f8/scratchpad/research/personal-data-taxonomies-and-detectors/` (outside the worktree).

## 4 Implementation details

### 4.1 fideslang

- Taxonomy is Python code: `src/fideslang/default_taxonomy/data_categories.py` (85 entries), `data_uses.py` (56), `data_subjects.py` (15). Also exported as CSV, JSON and YAML under `data_files/`. [V]
- Categories are dotted keys with a `parent_key`. Top level is `user.*` and `system.*`. Examples: `user.contact.email`, `user.government_id.passport_number`, `user.health_and_medical.genetic`, `user.demographic.political_opinion`, `user.demographic.sexual_orientation`, `user.demographic.religious_belief`, `user.biometric.*`, `user.childrens`, `user.criminal_history`. [V, `data_categories.py`]
- Uses: `analytics`, `collect`, `employment`, `essential`, `finance`, `functional`, `marketing`, `operations`, `personalize`, `sales`, `third_party_sharing`, `train_ai_system`, with sub-keys. [V, `data_uses.py`]
- Subjects: `anonymous_user`, `customer`, `employee`, `job_applicant`, `patient`, `prospect`, `visitor` and others. There is no child subject. [V, `data_subjects.py`]
- Manifest models in `src/fideslang/models.py` [V]:
  - `Dataset`, `DatasetCollection`, `DatasetField` carry `data_categories`, `data_uses` and `data_subjects` per field. The `data_uses` field is newer than `data_purposes`, which is deprecated (CHANGELOG 3.1.4).
  - `System` has `privacy_declarations`, `egress` and `ingress` (`DataFlow`), `vendor_id`, `processes_personal_data`, `uses_profiling`.
  - `PrivacyDeclaration` has `data_categories`, `data_use`, `data_subjects`, `legal_basis_for_processing`, `processes_special_category_data`, `special_category_legal_basis` (an enum modelled on GDPR Art. 9), `data_shared_with_third_parties`, `third_parties`, `retention_period`.
- IAB GVL mapping to fideslang categories and uses is in `src/fideslang/gvl/`. [V]
- The fides repo's `src/fides/core/dataset.py` generates a Dataset from a live database connection (schemas, tables, columns via SQLAlchemy). It leaves categories empty and lists "uncategorized" fields. [V] That means schema extraction is separate from classification, which suits AppIntel.

### 4.2 W3C DPV 2.3

- Modules under `2.3/`: `dpv` (core), `pd` (personal data, 239 term rows), `legal` (including `eu/gdpr`), `risk`, `ai`, `tech`. Formats: Turtle, JSON-LD, RDF/XML, CSV. [V]
- `dpv:SpecialCategoryPersonalData` is defined in `2.3/dpv/dpv.ttl` (line 12024), sourced to "GDPR Art.9-1". Terms in `pd.ttl` such as health, biometric, genetic, ethnic origin, political opinion, religious belief, sexual preference and trade union membership carry `skos:broader dpv:SpecialCategoryPersonalData` (lines 219, 227 and others). [V; I did not check every one of the Art. 9 categories]
- Children: `dpv:Child` (a `HumanSubject` with `skos:broader dpv:VulnerableHuman`, `dpv.ttl` line 1298) and `dpv:VulnerableDataSubject` (line 13283). [V]
- Also has `dpv:DataProcessor`, `dpv:ThirdParty`, `dpv:Purpose` hierarchy. [V]

### 4.3 Privado rules

- Rule layout in the `privado` repo: `rules/sources/*.yaml` (22 category files), `rules/sinks/{storages,leakages,third_parties,internal_apis,miscellaneous}`, `rules/collections/`, `rules/threats/`, `rules/policies/`. About 2,437 YAML files in `rules/`, 1,731 folders under `rules/sinks/third_parties/sdk/`, plus `api` and `mcp` folders. [V]
- A source rule has `id`, `name`, `category`, `isSensitive`, `sensitivity` (113 rules: 36 high, 45 medium, 32 low) and regex `patterns` over identifier names, plus `tags: law: GDPR`. Example: `Data.Sensitive.HealthData.DisabilityorSpecificCondition` matches names containing "cancer", "autism", "diabetic" and similar. [V, `rules/sources/health_data.yaml`]
- Categories include Health Data, Biometric Data, National Identification Numbers and Personal Characteristics. The last holds racial or ethnic origin, religion and sexual orientation as separate rules. [V]
- A sink rule has `id` of the form `ThirdParties.SDK.<Org>`, `domains` and regex `patterns` over package or call names. Example: `ThirdParties.SDK.Ably` with domain `ably.io`. [V, `rules/sinks/third_parties/sdk/ably/`]
- Storage sinks match library calls split into read and write, for example MySQL via `org.springframework.jdbc.datasource`. [V, `sampletestrules/rules/sinks/storages/mysql/` in privado-core]
- `collections/` holds web-form and annotation rules for where data is collected. [V, directory listing; contents not read]
- The engine (privado-core) is Scala on Joern and was last committed 2024-08. [V for date; Joern use is A, from memory of the project, not checked]

### 4.4 Detectors

- **piicatcher** (archived). Two plugin types: `MetadataDetector.detect(column)` and `DatumDetector.detect(column, datum)` in `piicatcher/detectors.py`. `ColumnNameRegexDetector` in `piicatcher/scanner.py` holds regex lists for person, email, birth date, gender, nationality, address, zip, username, password, SSN, PO box, credit card, phone. `DatumRegexDetector` runs `CommonRegex` on sampled values. Catalog access comes from the `dbcat` dependency (pinned 0.14.2) and its Python range is `>=3.8,<=3.10.8`. [V, `pyproject.toml`]
- **Presidio** (MIT, active). Analyzer has pattern recognisers with context words and checksums (credit card, IBAN, UK NHS, many country IDs), NER recognisers, and a doc `docs/supported_entities.md` listing entities. `NRP` covers nationality, religious or political group. The German health insurance entry is annotated as "Special category: health data (DSGVO Art. 9)". [V] `presidio-structured` analyses pandas columns and JSON by sampling values (`analysis_builder.py`). [V] It needs real values, so it breaks the no-records rule unless the user opts in. The project moved to the Data Privacy Stack organisation (`docs/project_transition.md`). [V]
- **HoundDog.ai** (closed). Repo `hounddogai/hounddog` holds docs and installers, not the scanner. [V] Its generated lists have 103 data elements (33 high, 50 medium, 20 low) and about 870 sink rows with a language matrix for Python, TypeScript, Java, C#, Go, Kotlin, Rust and Swift. [V, `data-elements.md`, `data-sinks.md`] Elements include Biometrics, Sexual History, Political Affiliation, Race/Ethnicity, Religious Orientation, Sexual Orientation. [V] Claims of "100+ sensitive data types", "800+ data sinks", a Rust engine and deterministic static analysis with dataflow tracing are [VC] from `https://www.hounddog.ai` and `https://docs.hounddog.ai`. The scanner's licence is its terms of service, which I did not read. [A: not reusable.] The docs say custom data-element and sink rules are supported [VC].

## 5 Schema sources and parsers

Only the entries marked [V] were checked at source.

| Source | Parser or route | Notes |
|---|---|---|
| SQL migrations | apache/datafusion-sqlparser-rs (Apache-2.0, pushed 2026-12-07); pganalyze/libpg_query (BSD-3-Clause); tobymao/sqlglot (MIT) | licence and activity [V, GitHub API]; DDL coverage per dialect not tested [A] |
| Prisma | `psl` crates in prisma/prisma-engines (Apache-2.0): `schema-ast`, `parser-database`, `psl-core` | README says it parses and validates schema strings and is the main implementation of the language [V]. `.prisma` is data, so static parsing is safe. |
| Drizzle | schema is TypeScript. drizzle-kit loads it with `require(...)` in `drizzle-kit/src/serializer/pgImports.ts` line 84 | [V] This executes the user's code. Do not use on untrusted repos. Static parsing needs a TS parser such as tree-sitter [A]. |
| GORM | Atlas provider runs `go run ariga.io/atlas-provider-gorm load` | [V, provider README] Executes the project's Go code. |
| TypeORM, SQLAlchemy, Django, JPA | not source-read | Atlas has providers for some of these (repos exist: atlas-provider-django, -sqlalchemy, -typeorm, Apache-2.0) [V metadata only]. Whether they execute project code was checked only for GORM [A for the rest]. |

Consequence [A]: for repositories we do not trust, the schema extractor needs static parsing (tree-sitter queries over decorators, struct tags, `models.py` classes). Atlas and drizzle-kit style loaders break the "analysed code is data" principle in `AGENTS.md`.

## 6 Third-party processor recognition

- Dependency or import match: Privado SDK rules (regex on package or class names, with a `domains` field). [V]
- Outbound host match: Privado API and MCP sinks use a URL regex over a list of top-level domains, which is generic and noisy. [V, `rules/sinks/third_parties/api/java.yaml`]
- HoundDog: per-vendor rows with per-language support. [V list, VC for method]
- Fides: `System.vendor_id`, and `egress`/`ingress` data flows and GVL mapping carry the vendor link into the model. [V]
- Domain lists: DuckDuckGo Tracker Radar (CC BY-NC-SA 4.0 in `LICENSE`), Disconnect lists (CC BY-NC-SA 4.0 per README and LICENSE), Exodus Privacy `exodus-core` (AGPL-3.0, GitHub API). [V for licence; contents not read]

## 7 Reusable parts and licence

| Item | Reuse | Why |
|---|---|---|
| fideslang taxonomy data and models | yes after licence check | `README.md` badge and the `LICENSE` file are CC BY 4.0 (GitHub API agrees). `pyproject.toml` says `license = "Apache-2.0"`. Both allow commercial use with attribution, but the two must be reconciled. [V] |
| DPV | yes, with attribution | W3C Software and Document licence permits any purpose with notice. [V, `LICENSE.md`] |
| Privado rules | no for product use | `rules/LICENSE` is LGPL-3.0 with a Commons Clause condition: no right to "Sell" a product whose value derives "entirely or substantially" from the Software, including hosting or support for a fee. [V] Privado-core engine is plain LGPL-3.0 [V]. |
| Presidio | yes | MIT. [V] |
| piicatcher | pattern ideas only | Apache-2.0 but archived and pinned to Python <=3.10.8. [V] |
| HoundDog | no | proprietary scanner. Its public lists are reference only. [V/A] |

## 8 Limits and risks

- Name-based detection yields false positives and misses. piicatcher's `Address` regex matches any column containing "state", "city" or "zone", and its `Person` regex matches any "name". [V] Privado patterns are similar. No precision or recall numbers were found in any source, so AppIntel needs its own test set. [A]
- Neither fideslang nor Privado reasons about age, so children's data is only found by field name (`user.childrens` has no detector). [V for taxonomy, A for the absence of a detector in the repos read]
- DPV is large and not meant to be used as a flat list. Mapping effort to fideslang keys is unmeasured. [A]
- Fides is archived. fideslang is alive but its owner no longer has a platform behind it [A]. Pin versions and vendor the data files.
- fideslang's licence statements conflict (CC BY 4.0 versus Apache-2.0). Ask the maintainers or record the choice. [V]
- Special-category status depends on legal context (an employee's union membership versus a name), so the overlay should say "candidate", never "confirmed". This is consistent with the rule that AI or heuristic output is a hypothesis. [P]
- I did not read Presidio recogniser internals beyond the file lists and docs, nor test any tool. [V: not run]

## 9 Evidence links

- fideslang: https://github.com/ethyca/fideslang (files in section 4.1)
- Fides: https://github.com/ethyca/fides, `src/fides/core/dataset.py`
- Privado: https://github.com/Privado-Inc/privado (`rules/`), https://github.com/Privado-Inc/privado-core
- DPV: https://github.com/w3c/dpv, https://w3id.org/dpv/2.3, GDPR Art. 9(1) https://eur-lex.europa.eu/eli/reg/2016/679/art_9/par_1/oj (as cited in `dpv.ttl`)
- Presidio: https://github.com/data-privacy-stack/presidio, `docs/supported_entities.md`, `docs/project_transition.md`
- piicatcher: https://github.com/tokern/piicatcher
- HoundDog: https://github.com/hounddogai/hounddog, https://www.hounddog.ai, https://docs.hounddog.ai
- Prisma PSL: https://github.com/prisma/prisma-engines/tree/main/psl
- Drizzle kit loader: https://github.com/drizzle-team/drizzle-orm/blob/main/drizzle-kit/src/serializer/pgImports.ts
- Atlas GORM provider: https://github.com/ariga/atlas-provider-gorm
- Tracker Radar: https://github.com/duckduckgo/tracker-radar, Disconnect: https://github.com/disconnectme/disconnect-tracking-protection, Exodus: https://github.com/exodus-privacy/exodus-core

## 10 Remaining uncertainty

1. fideslang licence: CC BY 4.0 or Apache-2.0. Needs maintainer confirmation. *Resolved 2026-12-10 (decision 0014, #85):* AppIntel complies with the stricter, CC BY 4.0, and pins 3.1.4; the choice is recorded in `docs/knowledge/model.md` §1.
2. Privado Commons Clause: whether a free internal-only or research use is acceptable, and whether Privado would grant a commercial licence. Needs legal reading.
3. Static schema extraction for TypeORM, SQLAlchemy, Django and JPA was not source-read. A follow-up should test tree-sitter against sample models.
4. No measured accuracy for name-based detectors. A labelled test corpus is needed (possible prototype ticket).
5. HoundDog's scanner behaviour, language coverage depth and terms of service were not examined beyond its public lists.
6. Whether DPV `pd` covers every Art. 9 category with the special-category link was spot-checked, not enumerated.
7. Tracker Radar, Disconnect and Exodus contents were not read, only their licences.
8. Privado-core's engine internals (Joern use) were not verified.
