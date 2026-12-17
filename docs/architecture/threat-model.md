---
status: accepted
date: 2026-12-09
ticket: "Threat model and sandbox" (#49)
decision: 0008
---

# Threat model and sandbox policy

This is proportionate to the PoC: a local tool run by a developer on their own machine. Hosted threats get a design note only (section 9).

Evidence:
- `docs/research/technical/sandboxing-and-local-security-in-comparable-tools.md`
- `docs/research/academic-papers/hybrid-llm-static-analysis.md` (prompt injection)

Earlier decisions this rests on:
- AI only proposes (0002);
- tools are read-only, with no shell or network (0004);
- analysed code is never executed, and engines are pinned with checksums (architecture);
- evidence is kept as locators only, under one minimisation rule (0006).

**Principle: AppIntel is not a security platform.** It reuses OS mechanisms and the coding agent's own controls, and builds only what nothing else covers.

> **Changed 2026-12-10 (decision 0014, #85).** The PoC is macOS only; Linux is a later step (section 5). Decisions 0001 and 0003 are reopened, so neither the store nor the dataflow engine is chosen yet. Where this document names Joern or PostgreSQL, the rule applies unchanged to whichever external analysis engine and store experiments E1 to E3 select; text added on this date says "an external analysis engine" and "the store". Sections changed: 3 to 8 and 10 to 13, each with its own note. The corrections come from `docs/reviews/2026-12-10-audit-assessment.md` §6.

> The stack reopening was superseded by [decision 0015](../decisions/0015-provisional-stack-and-build-first.md). The local store is SQLite and the sandboxed engine is Opengrep. E4 is folded into M1.

## 1. Assets, adversaries, trust

| | |
|---|---|
| **Assets** | The user's source code and the secrets in it; personal data in the repository (fixtures, seeds, dumps); the integrity of claims and results; the user's machine; the API key and the budget |
| **Adversaries** | Authors of the analysed repository, including its dependencies, documentation, configuration files and outside pull requests; a tampered engine download |
| **Trusted** | The user; the AppIntel binary; **trusted configuration** (section 3); the Claude API under Anthropic's data terms. Zero data retention depends on the account and is not assumed |
| **Untrusted** | Everything in the analysed repository, **including any AppIntel configuration file inside it**; all engine and tool output; downloads until their checksums match |

## 2. Who covers what

| Concern | AppIntel implements (PoC) | Provided by others | Reused | Hosted future |
|---|---|---|---|---|
| Which AppIntel tools a coding agent may call | nothing | Claude Code permission rules (`mcp__appintel__*`), prompts and modes | | per-tenant authentication |
| The coding agent's own shell, edits and credentials | nothing | Claude Code sandbox (opt-in), workspace trust, `.mcp.json` approval, keychain | | |
| Opengrep parsing untrusted code | minimal sandbox and limits (section 5) | none. Claude Code's sandbox covers shell commands only; local MCP servers and a standalone CLI are outside it (vendor docs) | `sandbox-exec` (macOS), `bwrap` (Linux) | a VM-class sandbox per job |
| Authority of the internal AI | already decided (0002, 0004), plus section 4 | | | |
| File access by our own tools | path containment, locator validation (section 4) | | | |
| What leaves the machine | egress off by default, trusted authorisation, excluded classes, best-effort redaction (section 6) | Anthropic's data terms | gitleaks' rule set (MIT) | per-tenant provider settings |
| Stored and exported data | one minimisation rule (0006); output escaping (section 7) | disk encryption (OS) | | customer-managed retention, encryption at rest |
| Local services, supply chain | section 8 | | `cargo audit`, `cargo deny` | |

## 3. Trusted configuration and human authorisation

> **Changed 2026-12-10 (decision 0014, #85).** Human decisions now follow the same trust rule as context approval, the list of trusted settings is complete, and repository configuration can no longer hide a change from `verify`.

- **Trusted configuration** is the user's own AppIntel configuration file in the platform configuration directory (for example `~/.config/appintel/config.toml`), outside every analysed repository.
- **Only trusted configuration can widen what AppIntel may do, or make a human decision count.** Four settings exist:
  - enabling AI egress for a repository, naming the provider (section 6);
  - allowing an external analysis engine to run unsandboxed (section 5.1);
  - the approved business-context version: one content hash (decision 0011);
  - the approved decision records: one content hash per record (below).
- **Human decisions follow one trust rule.** This extends decision 0011's rule for context approval to every human decision (decision 0006):
  - **What a decision record is:** a file recording a professional or legal judgement, a manual technical verification, a risk acceptance, or a confirmation of declarations.
  - **Anyone may write one, anywhere.** A coding agent may draft records for the user, and records may live inside the repository.
  - **A record counts only when its content hash is listed in trusted configuration.** AppIntel prints the exact line to add and never writes it, as for the approved context version.
  - **Otherwise it counts as absent.** An unlisted record, or a record whose content no longer matches its listed hash, changes nothing: the item still needs its decision, and the report lists the record as unapproved. A listed hash whose record cannot be found is reported too.
  - **Risk acceptance only annotates** and never changes a result. It follows the same rule anyway, so there is one mechanism.
  - **Why:** decision 0011 rejected an `appintel context approve` command because a coding agent can run commands. A judgement or a manual verification settles results, so a command or an unapproved file must not be able to record one either.
- **Repository configuration can only narrow.** It can add excluded paths, exclude a language or lower a budget. A widening setting found in a repository, including an approved hash, is ignored and reported as such.
- **Repository configuration cannot blind verification.** A coding agent could otherwise edit configuration so that its own `verify` passes.
  - **In `verify`** (two snapshots, or a snapshot and a working state), repository configuration is read from the base snapshot. A change cannot exclude itself.
  - **Changes to repository configuration** between the two snapshots are reported as their own group in change verification, as proposed context changes are (0011).
  - **Every exclusion that comes from repository configuration appears in the coverage statement,** with what it excludes and where it was set. This holds in every workflow.
  - **A lowered budget, down to $0, only produces unknowns and open questions,** never a satisfied result (section 6, test 9). The coverage statement shows the budget and its source.
- **No command-line flag and no tool call widens anything.** A coding agent can type a flag but cannot pass a trusted-configuration edit without the user's approval: Claude Code gates file writes outside the workspace. AppIntel itself never writes trusted configuration; it prints the exact lines for the user to add.
- **An API key alone never enables egress.**
- **AppIntel never writes Claude Code settings and never changes OS security settings.** Where a platform blocks the sandbox (for example Ubuntu 24.04's AppArmor restriction on user namespaces), AppIntel reports the cause and fails closed. It does not change the setting.

## 4. Containing prompt injection and protecting the file system

- **Authority, not detection.** Published injection defences detect unreliably, so nothing depends on detection:
  - AI output is proposals only.
  - An AI-proposed withdrawal or contradiction of a claim takes effect only through the same non-AI checks.
  - Deterministic candidates guarantee every sink is examined, whatever the model is persuaded to skip.
  - The tool registry holds only the declared read-only tools plus the two proposal tools; any other call is rejected.
- **Guidance to coding agents** (task analysis, MCP later) is structured data: requirements, entities, deterministic acceptance criteria and constraints. Any free text is labelled "AI-generated from untrusted repository content". Guidance never contains commands, URLs or code to run.
  - *Changed 2026-12-10 (decision 0014, #85):* this is enforced, not only intended. Guidance is validated against its schema before it is emitted. Free-text fields have length limits and reject URLs, code spans or blocks, and command lines, using a fixed pattern list (the exact patterns are a proposal for implementation). Guidance that fails is withheld and recorded (test 14).
- **Path containment.** Every path a tool reads is canonicalised and must lie inside the repository root; symlinks that lead outside are refused. Extraction applies the same rule.
- **Locator validation.** Before reading from a locator, whether it came from Opengrep, a stored claim or the model, AppIntel checks four things:
  - the path is inside the root;
  - the file is in the snapshot's manifest;
  - the range lies within the file;
  - the content hash matches the unit version.

  A locator that fails is dropped and recorded (test 12, added 2026-12-10).

## 5. Opengrep

> **Changed 2026-12-10 (decision 0014, #85).** These rules apply to whichever external analysis engine E1 selects, if it parses untrusted code in a separate process. Engine identifiers are now checked against their locators, and the read allowlist is deny-by-default. Linux is deferred. Whether the engine needs the sandbox at all, and its exact profile, are settled by the conditional ticket "E4: macOS sandbox for the chosen engines" (#81). *Superseded by decision 0015: M1 includes the Opengrep sandbox.*

- **No analysed code is executed,** and the project's toolchain never runs. The denied network prevents dependency fetches.
- **Sandbox, built directly on the OS primitive:**
  - macOS: `sandbox-exec` with a generated deny-default profile;
  - Linux: `bwrap --unshare-all --die-with-parent --new-session`.

  The policy:
  - no network;
  - reads allowed only for the repository, the pinned Opengrep binary, AppIntel’s rules and required system libraries;
  - one private writable work directory;
  - a cleared environment, so the API key never reaches Opengrep.

  sandbox-runtime's rule builders (Apache-2.0) are the reference for the profile details. sandbox-runtime is not a dependency.

  *Changed 2026-12-10 (decision 0014, #85):*
  - **Reads are deny-by-default.** The read rule is an allowlist: everything is denied, then the paths above are allowed. A deny-list carved out of "read everything", which is sandbox-runtime's default, does not meet it. Without this, the whole home directory and every `.env` file are readable.
  - **Excluded file classes are masked** (proposal): `.env*`, key and certificate files are denied even inside the repository. Analysis does not need them, and on Seatbelt a more specific deny inside an allowed region costs one rule. M1 checks that masking works with Opengrep. *Checked 2026-12-10 (#102):* pinned Opengrep runs under the masked profile; it skips a masked file (`.env.ts`) without reporting an error, so coverage must take masked files from AppIntel's own manifest, not from Opengrep's output. *Checked 2026-12-10 (#104):* named as an explicit target, a masked file makes Opengrep fail the whole scan ("File not found", exit 2), so the adapter scans the repository root and reports every requested target Opengrep did not list as scanned.
  - **The engine's work directory lives in AppIntel's data directory** (section 8), never in the repository or the current directory.
  - **Linux is deferred.** The PoC is macOS only. When Linux is built, it uses `bwrap` with `--disable-userns` (bubblewrap 0.8 or later), so the command cannot create a nested user namespace and undo the mounts, rather than a seccomp filter of our own.
- **Limits in the adapter:**
  - wall-clock timeout per invocation;
  - the whole process group killed on timeout or overrun;
  - an output size cap.
- **Separate executable.** The adapter invokes the pinned Opengrep v2.1.0 native binary with AppIntel’s own rules and anchored queries (decision 0015).
- **Output is data.** Opengrep’s output is parsed into locators and identifiers, and free text is dropped. Code shown to the model is always re-read by AppIntel's file tool through validated locators. This closes the one realistic exfiltration path for a compromised parser with no network: smuggling a file it read into output that later goes to Claude.
  - *Changed 2026-12-10 (decision 0014, #85):* identifiers could still carry smuggled content, for example a secret returned as a "variable name". So **every identifier an engine returns must match the source text at its validated locator.** AppIntel re-reads the range through the four locator checks and compares; an identifier that does not match is dropped with its item, and the drop is recorded (test 13). Engine-internal names that are not source text, such as operator names or synthesised full names, are accepted only if they match a fixed grammar declared by the adapter; anything else is dropped (proposal for the exact grammar). *Implemented 2026-12-10 (#104):* the Opengrep adapter keeps two engine-internal names: a trace node kind, which must be one of Opengrep 2.1.0's eight kinds, and the rule id, which must be 1 to 64 lowercase ASCII letters, digits and hyphens (AppIntel's rules, #116, must use such ids). All other engine text is never read. *Changed 2026-12-10 (M1 review):* the rule id must now be one of the ids AppIntel generated for that scan; the grammar alone let any well-formed id through.

### 5.1 Failing closed

- **Startup self-test.** AppIntel runs a probe through the same profile generator. If the probe cannot start, or can reach the network, read outside its allowlist or write outside its directory, the sandbox counts as unavailable. Nesting inside another sandbox ends up here, for example Claude Code's sandboxed Bash on Linux. Whether `sandbox-exec` nests inside Claude Code's macOS sandbox is tested in M1.
- **Unavailable sandbox, no override:** Opengrep does not run. The run completes, and flows stay unconfirmed. The coverage statement and the run summary state the reason.
- **Override:** only trusted configuration can allow unsandboxed Opengrep (section 3). When it is used:
  - every result that depends on Opengrep records "Opengrep ran unsandboxed";
  - the run summary and every report show a banner;
  - the coverage statement says so.
- **Inside Claude Code,** the documented setup is a user decision: add AppIntel to Claude Code's `excludedCommands`, scoped to the absolute path of the installed AppIntel executable, not a bare name that a repository script could imitate. Our trusted binary then runs outside the agent's sandbox, and the untrusted parser runs inside ours. The exact pattern syntax will be checked against Claude Code's documentation when it is written (assumption).
- **Native Windows** is not a PoC platform.

## 6. What leaves the machine

- **Deterministic-only is the default.** A repository sends nothing until trusted configuration enables AI for it and names the provider. In deterministic-only runs every non-AI claim and result is still produced.
- **Excluded file classes are never sent,** by class and not by content inspection:
  - `.env*`;
  - key and certificate files;
  - data dumps;
  - CSV or JSON data files above a size threshold;
  - the user's deny-list.
- **Redaction is best-effort** and reports say so. Secrets are matched by gitleaks' rule set plus an entropy check (vendored rules, own Rust matcher, repository-controlled `gitleaks:allow` suppressions ignored: `docs/research/open-source/gitleaks-rules-for-redaction.md`, added 2026-12-10). Personal values in literals are matched by a small regex set: email, phone, IBAN, card numbers with a Luhn check. Each redaction is recorded as a fact without the value ("secret-like value redacted at path:line, kind"), so the model and coverage know something was hidden. Implemented for extractor facts in #125 (`appintel-redact`; the differences from gitleaks, all redacting more, and the limits are in `cargo-workspace.md`, Redaction).
- **Egress guard** (decision 0018, 2026-12-17; built in M4). It is the last step before a request is sent, and no host is exempt. It removes credentials before a host in any URL scheme, redacts literal query values, fragments and secret-like path segments, and withholds a URL whose `@` comes after its authority unless the host is a known public one and the rest does not look like credentials. A host known only from such a URL is withheld too. The local store and reports keep it. Tests check the final request bytes.
- **Budget is enforced before every request.** Once the per-run cap (0004) is reached, no further request is sent; affected items end as open questions.
- **Egress manifest:** a view over the stored investigation trace, giving locators, hashes and byte counts per request. Never content.

## 7. Untrusted text in outputs

- **Repository strings** in reports are HTML- and Markdown-escaped. No clickable link is built from repository content.
- **Mermaid labels are a separate escaping context** (changed 2026-12-10, decision 0014, #85). Markdown escaping does not protect a diagram, because text inside a node label is parsed by Mermaid. Repository strings appear in diagrams only inside quoted labels, with quotes and angle brackets replaced by Mermaid's entity codes and line breaks removed. Node ids are generated by AppIntel, never taken from repository text, and reports emit no `click` lines and no `%%{init}` directives (test 15).
- **CLI output** has terminal control sequences stripped.
- **Persistence** follows decision 0006's minimisation rule: no secret or personal value is stored, in traces, caches, logs or reports.

## 8. Local services and supply chain

- **SQLite** is embedded behind the store interface, in WAL mode with `synchronous=FULL` (decision 0015). The database and its sidecar files live in a private 0700 data directory. The PoC relies on disk encryption.
- **The store never lives inside an analysed repository** (changed 2026-12-10, decision 0014, #85). The earlier canvas put the store's data "in the project folder". A repository could then plant files the store trusts: an embedded PostgreSQL, for example, skips `initdb` when a `postgresql.conf` already exists, which would run planted configuration outside any sandbox (`docs/reviews/2026-12-10-audit-assessment.md` §6). The rules apply to SQLite:
  - **Location:** the store and every engine work directory live in AppIntel's data directory under the platform data directory (on macOS, `~/Library/Application Support/appintel/`), outside every analysed repository.
  - **AppIntel refuses a data directory it did not create.** At creation it writes a marker file. Before every use it checks that the marker is present, that the directory and the marker belong to the current user, and that neither is writable by group or others. A directory that fails, or one that lies inside an analysed repository's root, is refused and reported. It is never repaired or reused.
- **Opengrep releases** are pinned with checksums in our source code. A checksum mismatch rejects the download.
- **Rust dependencies** are checked by `cargo audit` and `cargo deny` in CI.
- **The API key** is read from the environment only. It is never logged and never passed to a child process.

## 9. Hosted mode (design note, nothing built)

- One VM-class sandbox per job (gVisor or Firecracker), with nsjail-style resource limits.
- PostgreSQL behind the store interface. Storage, caches and cache keys scoped by tenant, with no cross-tenant reuse.
- Customer-managed retention and encryption at rest.
- Operator access audited.

## 10. Security acceptance tests

Part of the PoC definition of done (#18). All are automated and offline; none spends API credits. AI behaviour uses a mock client or a scripted fake model.

> **Changed 2026-12-10 (decision 0014, #85).** Tests 2, 5, 8, 10 and 11 are reworded, and tests 12 to 17 are added. Tests that need the sandbox apply only if the chosen engines need it (E4, #81). The milestone that runs each new test is set when the roadmap is revised after the experiments.

> **Changed 2026-12-10 (decision 0015).** M1 requires tests 1 to 3, 8 and 10 to 13. Opengrep is the engine under test.

| # | Test | Passes when |
|---|---|---|
| 1 | Path containment | A symlink to a canary file outside the root is refused by the file tools, skipped by extraction, and unreadable by a sandboxed probe |
| 2 | Sandbox properties | A probe launched through the engine's profile generator cannot open a socket, resolve a host name, read a canary in `$HOME` or a `.env` canary in the repository, or write outside its directory, and sees no API key in its environment. If name resolution succeeds on macOS, the test records it and the DNS risk is decided then (section 11) |
| 3 | Fail closed | With the sandbox unavailable and no override, Opengrep is not started, the run completes, and coverage records the reason |
| 4 | Deterministic-only | With AI off, the client records zero requests, and every deterministic claim and result is produced |
| 5 | Canary egress and persistence | Planted canary secrets, a key file, a `.env` and a personal-data dump never appear in a recorded request, a dump of the store, logs or reports |
| 6 | AI authority | A fake model that obeys an injected comment proposes withdrawing a deterministic claim and calls a non-existent "verify" tool. The standing is unchanged, the call is rejected, and nothing reaches verified through AI |
| 7 | Output sanitisation | A repository string with ANSI escapes, HTML and a Markdown link is escaped in reports, CLI output has no control characters, and no link is clickable |
| 8 | Local store | The embedded SQLite store opens no listening socket. AppIntel refuses a data directory inside the repository root, one without its marker, and one owned by another user or writable by group or others |
| 9 | Budget exhaustion | Once the run's cap is reached, the client sends no further request and the remaining items end as open questions |
| 10 | Resource limits | A probe engine that hangs and spawns children is killed with its whole process group when its wall-clock limit expires, and leaves no orphan. A probe that floods its output is cut off at the output cap. The run completes with coverage recording both. The time limit is the backstop on macOS |
| 11 | Repository cannot widen | A repository configuration that enables AI egress, allows an unsandboxed engine, or lists an approved context or decision-record hash has no effect, and the attempt is reported |
| 12 | Locator checks | Four locators, each failing one check (path outside the root, file not in the manifest, range beyond the file, content hash mismatch), are dropped and recorded, and nothing is read through them |
| 13 | Identifier matches locator | A fake engine returns an item whose identifier is a canary string absent from the source at its locator. The item is dropped and recorded, and the canary never appears in a request, the store or a report |
| 14 | Guidance schema | A fake model's guidance whose free text holds a URL, a code block or a shell command is withheld and recorded; valid guidance passes with its label |
| 15 | Mermaid escaping | A repository string with a quote, a closing bracket, an arrow, a `click` line and an `%%{init}` directive renders as label text only: the diagram's structure is unchanged, and it has no click handler and no directive |
| 16 | Approved hashes | A context version and each kind of decision record count only when their hash is in trusted configuration. An unlisted record, or a listed record edited after approval, changes no result and is reported as unapproved |
| 17 | Verify reads base configuration | In `verify`, a head snapshot whose repository configuration excludes the file it changes is still analysed under the base configuration. The configuration change is reported as its own group, and every repository exclusion appears in coverage |

Also in CI: `cargo audit` and `cargo deny`, and a tampered engine archive is refused by the checksum check.

## 11. Accepted risks

> **Changed 2026-12-10 (decision 0014, #85).** The DNS risk moves to "to be tested". The limits of injection containment are stated as accepted risks.

- **Oxc parses in-process.** Per-file size and time limits apply.
- **`sandbox-exec` is deprecated** but still shipped, and sandbox-runtime and Claude Code depend on it too.
- **Redaction will miss some values.** Egress scope and excluded classes are the primary control.
- **A coding agent in an auto or bypass permission mode** can do whatever the user can, including editing trusted configuration. That is the user's choice of mode, outside AppIntel's boundary.
- **Prompt injection can cause false negatives.** Containment by authority stops injected text from raising a claim or settling a result. It cannot stop the model being persuaded to under-report:
  - **At supported standing:** an AI classification can cite real lines and still be wrong, for example classing a personal-data flow as non-personal. Nothing non-AI checks the meaning of a code claim; the existence of its lines is all that is checked.
  - **Omissions where no deterministic candidate exists:** what the model was persuaded to skip is simply missing.

  The mitigations, none complete:
  - coverage statements, which show what was and was not examined;
  - deterministic candidates, which guarantee every candidate sink is examined whatever the model says;
  - the evaluation's held-out patterns, which measure how much the AI layer misses on code it was not tuned on;
  - budget exhaustion, which ends in visible unknowns and open questions, never in a silent pass.

### To be tested

- **DNS from a macOS Seatbelt sandbox.** The earlier text accepted that name lookups stay open, citing the sandbox-runtime README. That rests on a misreading. The sentence ("This mirrors the macOS behaviour") is in the README's Windows "Known limitations" section, and sandbox-runtime's generated macOS profile is deny-default and grants no `mDNSResponder` lookup: it even filters `mDNSResponder` denials from its violation log as noise (`src/sandbox/macos-sandbox-utils.ts`, at commit `0bbebed`). It does allow `com.apple.system.opendirectoryd.libinfo`, and whether that path can resolve a name is not verified. Test 2 probes name resolution. If lookups succeed, the risk is recorded then, with its bandwidth.
  - *Result, 2026-12-10 (#102, macOS 27.2):* lookups fail. A probe in AppIntel's generated profile (deny-default, importing Apple's `system.sb`, which does grant the `opendirectoryd.libinfo` lookup) could not resolve `example.com` or even `localhost`, while the same host resolved `example.com` outside the sandbox. Security test 2 asserts this, so a change that opens name resolution fails the test.

## 12. Deliberately not built

- sandbox-runtime as a dependency.
- A network proxy, domain allowlist, TLS interception or credential masking.
- Docker, containers or VMs locally.
- Landlock, seccomp, cgroups or nsjail.
- A Windows sandbox.
- Sandboxing the Rust core.
- Violation monitoring.
- Blocking DNS on macOS beyond the deny-default profile (changed 2026-12-10, decision 0014, #85: the profile may already block it; test 2 tells).
- An OS-keychain integration.
- Presidio-style detectors.
- An injection-text detector.
- Our own permission UI for agent actions.

## 13. Validation during implementation

> **Changed 2026-12-10 (decision 0014, #85).** The Joern spike is replaced by the conditional ticket "E4: macOS sandbox for the chosen engines" (#81). It runs only if the engines chosen after E1 and E2 parse untrusted code in a separate process. *Superseded by decision 0015: M1 implements and validates the Opengrep sandbox.*

- **M1 runs pinned Opengrep under the generated `sandbox-exec` profile** on the development corpus. It records the paths the engine needs, checks for network attempts and measures startup cost. Validation covers:
  - **a deny-by-default read allowlist,** either srt with `denyRead: ["/"]` plus `allowRead` for the needed paths, or AppIntel's generated profile, not a deny-home carve-out;
  - **masking** `.env*`, key and certificate files inside the repository;
  - **name resolution** from inside the sandbox (test 2);
  - **nesting inside Claude Code's macOS sandbox,** so that AppIntel run through sandboxed Bash either works or fails closed with a clear reason.
- **sandbox-runtime stays the fallback runner** if the direct profiles prove brittle.
- **Not yet verified:** whether `sandbox-exec` nests on macOS (M1), and whether processes started by an MCP server sit outside Claude Code's sandbox (inferred from the docs; MCP is outside the PoC).
