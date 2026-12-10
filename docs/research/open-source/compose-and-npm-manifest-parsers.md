Status: draft
Date: 2026-12-10
Ticket: https://github.com/danielrispler/appintel/issues/128 and #129 (M2 spec #110), recorded in the M2 review fixes

# Saphyr and semver for the artifact parsers

Finding labels: **[V]** verified (source path, command or API call given), **[VC]** vendor claim, **[A]** assumption or inference, **[P]** proposal. Paths are relative to each crate as published on crates.io, read from the local Cargo registry at the versions in section 3. The only code run was the workspace's own tests and one probe of the Compose parser described in section 7.

## 1. Question and short answer

**Question.** #128 and #129 added two third-party crates to `appintel-extractor-ts`: `saphyr =0.4.1` for Compose files and `semver 1` for exact versions in npm manifests. AGENTS.md requires each reused component's source to be read and its licence, maintenance status and limits recorded. What do the crates do for us, under what licence, how well maintained are they, and where do they stop?

**Short answer.**
- **saphyr 0.4.1** (with saphyr-parser 0.4.1): MIT OR Apache-2.0, actively maintained, a pure-Rust YAML 1.2 loader whose `MarkedYaml` keeps a span per node, which is what the Compose parser needs for evidence locators. Version 0.4.1 bounds alias expansion (billion laughs) by default. Keep it, pinned exactly. [V]
- **semver 1.0.28**: MIT OR Apache-2.0, maintained by dtolnay, Cargo's flavour of SemVer 2.0. We use only `Version::parse` to decide whether an npm specifier is an exact version. It is stricter than npm: `=1.2.3` and `v1.2.3`, which npm treats as exact, yield a versionless purl. Keep it; the strictness only loses a version, never invents one. [V]

## 2. Alternatives

| Need | Option | Licence and state | Verdict |
|---|---|---|---|
| YAML with node spans | **saphyr** (`MarkedYaml`) | MIT OR Apache-2.0; pushed 2026-12-08 [V, `gh api repos/saphyr-rs/saphyr`] | **Used** |
| | serde_yaml | MIT OR Apache-2.0; archived by its author in 2024 [A, from memory, not re-read] | Rejected: unmaintained, no spans |
| | yaml-rust2 | MIT OR Apache-2.0 [A, not read] | Not chosen: no span-carrying loader known to us [A]; saphyr itself is based on a fork of chyh1990's `yaml-rust` [V, `README.md:67`] |
| | libyaml through FFI | MIT [A] | Rejected: C code in process for a parser Rust has |
| Exact npm versions | **semver** `Version::parse` | MIT OR Apache-2.0; pushed 2026-12-10 [V, `gh api repos/dtolnay/semver`] | **Used** |
| | node-semver ports (`node-semver` crate) | ISC [A, not read] | Not needed: only exactness is decided, ranges are never evaluated |
| | Hand-written check | none | Rejected: SemVer's prerelease and build grammar is easy to get wrong |

## 3. Repositories and versions examined

| Crate | Version | Source commit | Licence | Maintenance |
|---|---|---|---|---|
| saphyr | 0.4.1 | `7867251b2f34cfa0904d217fffb53a1cd0ed07b2` (2026-11-25), `path_in_vcs: saphyr` [V, `.cargo_vcs_info.json`, `gh api .../commits/7867251`] | MIT OR Apache-2.0 [V, `Cargo.toml`; `LICENSE` and `.licenses/`: code to `da52a68` by Chen Yuheng, from `1d71a23` by Ethiraric, each under either licence] | Latest tag v0.4.1; repository not archived, last push 2026-12-08, 25 open issues, 342 stars [V, `gh api repos/saphyr-rs/saphyr`] |
| saphyr-parser | 0.4.1 | same commit, `path_in_vcs: parser` [V] | MIT OR Apache-2.0 [V] | Released with saphyr [V, `CHANGELOG.md`] |
| semver | 1.0.28 | `7625c7aa3f0e8ba21e099d1765bcebcb72aa8816` (2026-04-04) [V] | MIT OR Apache-2.0 [V, `Cargo.toml`, `LICENSE-APACHE`, `LICENSE-MIT`] | Latest tag 1.0.28; not archived, last push 2026-12-10, 14 open issues [V, `gh api repos/dtolnay/semver`] |

Pinning: `crates/extractor-ts/Cargo.toml` pins `saphyr = "=0.4.1"` with default features off, and allows `semver = "1"`, locked to 1.0.28 in the root `Cargo.lock` [V]. Neither crate has dependencies beyond small, common ones: saphyr pulls `hashlink`, `ordered-float`, `thiserror` and saphyr-parser (`arraydeque`, `thiserror`); semver none [V, `Cargo.lock`].

## 4. Implementation details

**saphyr.** `MarkedYaml::load_from_str` (`src/annotated/marked_yaml.rs`) builds a tree whose every node carries a `Span` of `Marker`s. A marker's `index()` counts Unicode characters, not bytes; `crates/extractor-ts/src/compose.rs` converts it to UTF-8 byte offsets before building a `Locator` [V]. Aliases are resolved by cloning the anchor's built subtree (`src/loader.rs`, `resolve_alias`); every alias draws on one budget per load, `DEFAULT_ALIAS_LIMIT = 100_000` nodes, and exceeding it is a load error ("possible billion-laughs attack") [V, `src/loader.rs:48-54, 440-470`]. The scanner's flow nesting counter only guards integer overflow ("recursion limit exceeded" on `checked_add`) [V, `saphyr-parser/src/scanner.rs:1567-1574`]. There is no `unsafe` in either crate's `src` [V, `grep -rn unsafe`].

**semver.** `Version::parse` (`src/parse.rs`) accepts `MAJOR.MINOR.PATCH` with optional `-prerelease` and `+build`, rejects leading zeros (`ErrorKind::LeadingZero`), a leading `v`, an operator such as `=`, and surrounding text [V, `src/parse.rs:165, 247`]. `crates/extractor-ts/src/package_manifest.rs` trims the specifier, parses it, and on success writes the version into the purl with `+` encoded as `%2B`; any failure gives a versionless purl [V]. `unsafe` appears in `src/lib.rs`, `src/parse.rs` and `src/identifier.rs` for the crate's compact identifier representation [V, `grep -rln unsafe`; not reviewed line by line].

## 5. Reusable parts

- saphyr's marked loader, as is, behind `compose.rs`; nothing is forked or vendored [V].
- semver's `Version::parse` and `Display`, as is [V].

## 6. Licence

Both crates are MIT OR Apache-2.0, compatible with the workspace and with distributing a binary, provided the licence notices ship with it. saphyr's `LICENSE` points to per-author texts in `.licenses/`, which the published crate includes [V, `ls -a`]. No copyleft [V].

## 7. Limits and risks

- **YAML size and nesting.** saphyr has no input size or nesting limit of its own. The Compose parser reads at most 1 MiB per file (`ARTIFACT_LIMIT`, review fix 2026-12-10), so the tree is bounded by the input plus the 100,000-node alias budget [V]. A probe with 400,000 nested flow sequences (800 KB) returned a parse error without crashing [V, a throwaway example run against `Compose::extract`, not kept]. Deep block nesting needs indentation, so 1 MiB holds at most about 1,400 levels [A, arithmetic].
- **Compose semantics are ours, not saphyr's.** saphyr gives YAML 1.2 values; includes, `extends`, merge keys (`<<`, a YAML 1.1 feature) and `${VAR}` interpolation are not resolved, and the declaration says so [V, `compose.rs` and the `docker-compose` declaration].
- **semver is stricter than npm.** npm treats `=1.2.3`, `v1.2.3` and `1.2.3` alike; only the last yields a versioned purl here. A lockfile would give installed versions; lockfiles are not read [V for the parse; VC for npm's rules, from npm's documentation, not re-read].
- **Maintenance.** saphyr is pre-1.0 and its 0.4.0 changed block scalar spans (breaking), so an upgrade can move evidence locators; the exact pin and the extractor version bump rule cover that [V, `CHANGELOG.md`].

## 8. Evidence links

- saphyr source at `7867251`: https://github.com/saphyr-rs/saphyr/tree/7867251b2f34cfa0904d217fffb53a1cd0ed07b2
- saphyr alias budget issue: https://github.com/saphyr-rs/saphyr/issues/109 (cited in `src/loader.rs:303`)
- semver source at `7625c7a`: https://github.com/dtolnay/semver/tree/7625c7aa3f0e8ba21e099d1765bcebcb72aa8816
- Our use: `crates/extractor-ts/src/compose.rs`, `crates/extractor-ts/src/package_manifest.rs`, `docs/architecture/cargo-workspace.md` (Packages and SDK calls; Compose).

## 9. Recommendation

Keep both. Keep saphyr pinned exactly and bump the extractor's version with any saphyr upgrade, since spans feed locators. Optionally pin `semver` to `=1.0.28` like the other extractor dependencies; the lock file already fixes it. If npm `=`/`v` exact pins matter for M3's package identities, strip one leading `=` or `v` before parsing rather than replacing the crate. [P]

## 10. Remaining uncertainty

- semver's `unsafe` blocks were not reviewed line by line; the crate is widely used (it is Cargo's own SemVer implementation) [A].
- The saphyr behaviour on adversarial inputs beyond the one nesting probe (pathological scalars, many documents) is untested; the 1 MiB cap bounds work but not its constant factor [A].
