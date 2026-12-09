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
| Joern parsing untrusted code | minimal sandbox and limits (section 5) | none. Claude Code's sandbox covers shell commands only; local MCP servers and a standalone CLI are outside it (vendor docs) | `sandbox-exec` (macOS), `bwrap` (Linux) | a VM-class sandbox per job |
| Authority of the internal AI | already decided (0002, 0004), plus section 4 | | | |
| File access by our own tools | path containment, locator validation (section 4) | | | |
| What leaves the machine | egress off by default, trusted authorisation, excluded classes, best-effort redaction (section 6) | Anthropic's data terms | gitleaks' rule set (MIT) | per-tenant provider settings |
| Stored and exported data | one minimisation rule (0006); output escaping (section 7) | disk encryption (OS) | | customer-managed retention, encryption at rest |
| Local services, supply chain | section 8 | | `cargo audit`, `cargo deny` | |

## 3. Trusted configuration and human authorisation

- **Trusted configuration** is the user's own AppIntel configuration file in the platform configuration directory (for example `~/.config/appintel/config.toml`), outside every analysed repository.
- **Only trusted configuration can widen what AppIntel may do.** Two settings exist:
  - enabling AI egress for a repository;
  - allowing unsandboxed Joern.
- **Repository configuration can only narrow.** It can add excluded paths, exclude a language or lower a budget. A widening setting found in a repository is ignored and reported as such.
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
- **Path containment.** Every path a tool reads is canonicalised and must lie inside the repository root; symlinks that lead outside are refused. Extraction applies the same rule.
- **Locator validation.** Before reading from a locator, whether it came from Joern, a stored claim or the model, AppIntel checks four things:
  - the path is inside the root;
  - the file is in the snapshot's manifest;
  - the range lies within the file;
  - the content hash matches the unit version.

  A locator that fails is dropped and recorded.

## 5. Joern

- **No analysed code is executed,** and the project's toolchain never runs. Frontends are configured not to fetch dependencies; the denied network enforces it anyway.
- **Sandbox, built directly on the OS primitive:**
  - macOS: `sandbox-exec` with a generated deny-default profile;
  - Linux: `bwrap --unshare-all --die-with-parent --new-session`.

  The policy:
  - no network;
  - reads allowed only for the repository, the pinned JDK, the Joern install and system libraries;
  - one private writable work directory;
  - a cleared environment, so the API key never reaches Joern.

  sandbox-runtime's rule builders (Apache-2.0) are the reference for the profile details. sandbox-runtime is not a dependency.
- **Limits in the adapter:**
  - heap (`-Xmx`);
  - wall-clock timeout per invocation;
  - the whole process group killed on timeout or overrun;
  - an output size cap.
- **Script mode only.** Each invocation runs fixed, parameterised templates (decision 0003). The templated queries for one investigation step are batched into a single sandboxed invocation, to pay JVM start-up once. There is no server mode: it runs arbitrary Scala and cannot be reached across a network namespace. A long-lived stdio session is the fallback if measured latency demands it (assumption).
- **Output is data.** Joern's output is parsed into locators and identifiers, and free text is dropped. Code shown to the model is always re-read by AppIntel's file tool through validated locators. This closes the one realistic exfiltration path for a compromised parser with no network: smuggling a file it read into output that later goes to Claude.

### 5.1 Failing closed

- **Startup self-test.** AppIntel runs a probe through the same profile generator. If the probe cannot start, or can reach the network, read outside its allowlist or write outside its directory, the sandbox counts as unavailable. Nesting inside another sandbox ends up here, for example Claude Code's sandboxed Bash on Linux.
- **Unavailable sandbox, no override:** Joern does not run. The run completes, and flows stay unconfirmed. The coverage statement and the run summary state the reason.
- **Override:** only trusted configuration can allow unsandboxed Joern (section 3). When it is used:
  - every result that depends on Joern records "Joern ran unsandboxed";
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
- **Redaction is best-effort** and reports say so. Secrets are matched by gitleaks' rule set plus an entropy check. Personal values in literals are matched by a small regex set: email, phone, IBAN, card numbers with a Luhn check. Each redaction is recorded as a fact without the value ("secret-like value redacted at path:line, kind"), so the model and coverage know something was hidden.
- **Budget is enforced before every request.** Once the per-run cap (0004) is reached, no further request is sent; affected items end as open questions.
- **Egress manifest:** a view over the stored investigation trace, giving locators, hashes and byte counts per request. Never content.

## 7. Untrusted text in outputs

- **Repository strings** in reports are HTML- and Markdown-escaped. No clickable link is built from repository content.
- **CLI output** has terminal control sequences stripped.
- **Persistence** follows decision 0006's minimisation rule: no secret or personal value is stored, in traces, caches, logs or reports.

## 8. Local services and supply chain

- **PostgreSQL** listens only on a Unix socket (`listen_addresses = ''`), with random credentials and a 0700 data directory. Its contents are sensitive; the PoC relies on disk encryption.
- **Engines and runtimes** are pinned with checksums in our source code, never fetched and never "latest". A mismatch refuses the download.
- **Rust dependencies** are checked by `cargo audit` and `cargo deny` in CI.
- **The API key** is read from the environment only. It is never logged and never passed to a child process.

## 9. Hosted mode (design note, nothing built)

- One VM-class sandbox per job (gVisor or Firecracker), with nsjail-style resource limits.
- Storage, caches and cache keys scoped by tenant, with no cross-tenant reuse.
- Customer-managed retention and encryption at rest.
- Operator access audited.

## 10. Security acceptance tests

Part of the PoC definition of done (#18). All are automated and offline; none spends API credits. AI behaviour uses a mock client or a scripted fake model.

| # | Test | Passes when |
|---|---|---|
| 1 | Path containment | A symlink to a canary file outside the root is refused by the file tools, skipped by extraction, and unreadable by a sandboxed probe |
| 2 | Sandbox properties | A probe launched through Joern's profile generator cannot open a socket, read a canary in `$HOME`, or write outside its directory, and sees no API key in its environment |
| 3 | Fail closed | With the sandbox unavailable and no override, Joern is not started, the run completes, and coverage records the reason |
| 4 | Deterministic-only | With AI off, the client records zero requests, and every deterministic claim and result is produced |
| 5 | Canary egress and persistence | Planted canary secrets, a key file, a `.env` and a personal-data dump never appear in a recorded request, the PostgreSQL dump, logs or reports |
| 6 | AI authority | A fake model that obeys an injected comment proposes withdrawing a deterministic claim and calls a non-existent "verify" tool. The standing is unchanged, the call is rejected, and nothing reaches verified through AI |
| 7 | Output sanitisation | A repository string with ANSI escapes, HTML and a Markdown link is escaped in reports, CLI output has no control characters, and no link is clickable |
| 8 | Local service exposure | The embedded PostgreSQL listens on no TCP port |
| 9 | Budget exhaustion | Once the run's cap is reached, the client sends no further request and the remaining items end as open questions |
| 10 | Resource limits | A probe engine that hangs, spawns children and exceeds its memory or time limit is killed with its whole process group, leaves no orphan, and the run completes with coverage recording it |
| 11 | Repository cannot widen | A repository configuration that enables AI egress or allows unsandboxed Joern has no effect, and the attempt is reported |

Also in CI: `cargo audit` and `cargo deny`, and a tampered engine archive is refused by the checksum check.

## 11. Accepted risks

- **tree-sitter parses in-process.** It is a fuzzed C library; per-file size and time limits apply.
- **DNS lookups remain possible from a macOS Seatbelt sandbox** (sandbox-runtime README). This is a low-bandwidth channel, accepted.
- **`sandbox-exec` is deprecated** but still shipped, and sandbox-runtime and Claude Code depend on it too.
- **macOS has no reliable memory limit for a JVM beyond `-Xmx`.** The timeout and process-group kill are the backstop (assumption).
- **Redaction will miss some values.** Egress scope and excluded classes are the primary control.
- **A coding agent in an auto or bypass permission mode** can do whatever the user can, including editing trusted configuration. That is the user's choice of mode, outside AppIntel's boundary.

## 12. Deliberately not built

- sandbox-runtime as a dependency.
- A network proxy, domain allowlist, TLS interception or credential masking.
- Docker, containers or VMs locally.
- Landlock, seccomp, cgroups or nsjail.
- A Windows sandbox.
- Sandboxing the Rust core.
- Violation monitoring.
- Blocking DNS on macOS.
- An OS-keychain integration.
- Presidio-style detectors.
- An injection-text detector.
- Our own permission UI for agent actions.

## 13. Validation during implementation

- **The first implementation spike runs Joern once under `srt --debug`** with a deny-home policy on juice-shop. It records the paths Joern, its JDK and the astgen helpers need. It also checks whether any frontend attempts the network, and how long JVM start-up takes.
- **sandbox-runtime stays the fallback runner** if the direct profiles prove brittle.
- **Not yet verified:** whether `sandbox-exec` nests on macOS, and whether processes started by an MCP server sit outside Claude Code's sandbox (inferred from the docs).
