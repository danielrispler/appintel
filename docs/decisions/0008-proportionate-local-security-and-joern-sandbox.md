---
status: accepted
date: 2026-12-09
decided-by: the user, in "Threat model and sandbox" (#49), two rounds
---

# Proportionate local security: AppIntel isolates only Joern, trusted configuration alone widens access, egress is off by default

The full threat model is `docs/architecture/threat-model.md`. Evidence: `docs/research/technical/sandboxing-and-local-security-in-comparable-tools.md`.

## Decision

1. **Security is proportionate to a local, developer-controlled PoC.**
   - AppIntel reuses OS mechanisms and the coding agent's own controls.
   - It builds only what nothing else covers.
   - Hosted threats get a design note only.
2. **The coding agent's security belongs to the coding agent.** Claude Code's permission rules decide which AppIntel tools an agent may call. Claude Code's sandbox, workspace trust and credential storage cover the agent's own actions. AppIntel builds no permission UI and no agent sandbox.
3. **AppIntel isolates Joern itself.**
   - The reason: Claude Code's sandbox covers shell commands only, while local MCP servers and a standalone CLI run outside it.
   - The sandbox is built directly on `sandbox-exec` (macOS) and `bwrap` (Linux), with:
     - no network;
     - a read allowlist;
     - one writable directory;
     - a cleared environment.
   - Heap, timeout, process-group kill and output caps live in the adapter.
   - Joern runs in script mode with batched fixed templates, never as a server.
   - Its output is reduced to locators and identifiers, and code is re-read through validated locators.
4. **Joern fails closed.**
   - A startup self-test decides whether the sandbox is available. Without it, Joern does not run and coverage says why.
   - Only trusted configuration can allow unsandboxed Joern. Every affected result and report records it prominently.
   - AppIntel never weakens OS security settings and never writes Claude Code settings. Adding AppIntel to Claude Code's `excludedCommands` is a user decision, scoped to the executable's absolute path.
5. **Only trusted configuration widens what AppIntel may do.**
   - Trusted configuration means the user's own configuration file, outside any analysed repository.
   - Repository configuration, command-line flags, tool calls and API keys cannot widen anything; repository configuration can only narrow.
6. **AI egress is off by default.** It is enabled per repository in trusted configuration, naming the provider.
   - Excluded file classes are never sent.
   - Redaction is best-effort, using gitleaks' rules plus an entropy check, and a small regex set for personal values.
   - The budget cap is enforced before every request.
   - The egress manifest is a view over the stored trace.
7. **File access is contained.** Paths are canonicalised inside the repository root, and symlinks out of it are refused. Every locator is validated (root, manifest, range, content hash) before it is read.
8. **Eleven offline security acceptance tests** join the PoC definition of done (threat model section 10).

## Considered options

- **sandbox-runtime as the Joern wrapper.** Rejected as a dependency:
  - it needs Node 22 and, on Linux, three system packages;
  - it is a self-declared beta;
  - it sets no resource limits;
  - its network proxy is unused, because Joern needs no network.

  Kept as the reference implementation and the fallback runner.
- **Relying on Claude Code's sandbox for Joern.** Rejected: it does not cover MCP servers or a standalone run. Nesting a sandbox inside it fails on Linux.
- **Docker per analysis, as Privado does.** Rejected: it requires manual setup, and Privado's own setup leaves the network open anyway.
- **Landlock, seccomp, cgroups or nsjail locally.** Rejected as disproportionate; nsjail suits the hosted workers.
- **A `--allow-unsandboxed-joern` command-line flag.** Rejected: a coding agent can type a flag. Trusted configuration requires a write that Claude Code gates.
- **Enabling egress from repository configuration or from the presence of an API key.** Rejected: both are attacker-controlled or incidental.
- **Presidio-style detection and an injection-text flag.** Rejected: both are best-effort detectors that nothing should depend on. Presidio would also add a Python runtime.

## Amended by decision 0014 (2026-12-10)

**The PoC is macOS only.** Linux and `bwrap` are a later step; when built, use `--disable-userns` rather than seccomp.

Corrections made in "Security corrections from the review" (#85, 2026-12-10), from `docs/reviews/2026-12-10-audit-assessment.md` §6. The detail is in `docs/architecture/threat-model.md`, in the sections marked "Changed 2026-12-10". The store and the dataflow engine are not chosen yet (0001 and 0003 are reopened), so these rules name "the store" and "an external analysis engine"; where this decision says Joern, read the engine E1 selects.
- **Human decisions under one trust rule** (extends 0011 to all four kinds in 0006). A decision record is a judgement, manual technical verification, risk acceptance or confirmation of declarations. Anyone, including a coding agent, may write one anywhere. It counts only when its content hash is listed in trusted configuration, exactly like the approved context version. Risk acceptance only annotates but follows the same rule.
- **Trusted settings are now four** (point 5): AI egress per repository; the unsandboxed-engine override; the approved context version hash; the approved decision-record hashes.
- **Repository configuration cannot blind verification.** `verify` reads repository configuration from the base snapshot. Every exclusion it sets appears in the coverage statement. Changes to it between the snapshots are reported as their own group. A $0 budget only produces unknowns and open questions.
- **The store never lives inside an analysed repository.** It lives in AppIntel's data directory under the platform data directory. AppIntel refuses a data directory it did not create, checked by a marker file, ownership and permissions. The canvas text "data in the project folder" is corrected.
- **Engine output** (point 3): every identifier must match the source text at its validated locator, besides the four locator checks (point 7). Free text is still dropped.
- **Injection limits are accepted risks.** Injection can still cause false negatives: AI classifications at supported standing that cite real lines, and omissions where no deterministic candidate exists. The mitigations are coverage statements, deterministic candidates, the evaluation's held-out patterns and visible unknowns on budget exhaustion. Guidance free text is validated against its schema.
- **Sandbox** (point 3): the read rule is a deny-by-default allowlist, and `.env*`, key and certificate files may be masked (proposal). The accepted macOS DNS risk rested on a misreading: the sandbox-runtime sentence is in its Windows section, and its macOS profile grants no `mDNSResponder` access. DNS is now to be tested, not accepted. The Joern spike is replaced by the conditional "E4: macOS sandbox for the chosen engines" (#81). E4 tests the allowlist, masking, name resolution and nesting inside Claude Code's sandbox.
- **Linux, when built,** uses `bwrap --disable-userns` (bubblewrap 0.8 or later) instead of a seccomp filter. On Ubuntu 24.04 the AppArmor restriction on user namespaces needs a user action, and Claude Code users add AppIntel to `excludedCommands`, so "the user configures nothing" is qualified in the architecture.
- **Tests** (point 8): seventeen instead of eleven. Test 2 probes name resolution; test 8 covers the store's location; test 10 drops the memory limit macOS cannot enforce; test 11 covers approved hashes. New: locator checks, identifier matching, the guidance schema, Mermaid escaping, approved-hash enforcement, and `verify` reading the base configuration.
- **Dependencies:** the gitleaks rules have a research note (`docs/research/open-source/gitleaks-rules-for-redaction.md`), and the fideslang licence choice is recorded in `docs/knowledge/model.md`.

## Amended by decision 0015 (2026-12-10)

[Decision 0015](0015-provisional-stack-and-build-first.md) makes the native Opengrep binary the engine sandboxed by `sandbox-exec` in the macOS PoC. E4 is folded into M1.
The sandbox boundary and security tests apply to Opengrep.

## Amended by decision 0018 (2026-12-17)

- **Point 6, egress.** An egress guard runs last on every request and exempts no host (threat model section 6).
- **Budget cap.** Trusted configuration sets it, $4 per run by default; a repository can only lower it.
