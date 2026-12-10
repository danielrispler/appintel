# Sandboxing Joern and local security: sandbox-runtime, Claude Code, comparable tools

Status: draft. Date: 2026-12-09. Feeds [#49](https://github.com/danielrispler/appintel/issues/49) (threat model and sandbox policy).

Marks: **[V]** verified (file, line, command or page named), **[VC]** vendor claim, **[A]** assumption or inference, **[P]** proposal.

## Short answer

- **(a) sandbox-runtime for Joern: not as a runtime dependency of the PoC.** It is a capable, Apache-2.0, actively developed wrapper, and it can wrap `java -jar …` from Rust as a child process (`srt --settings <file> -- <argv>`). But it needs Node 22.12 or later, it calls itself a beta research preview, and on Linux it needs bubblewrap, socat and ripgrep installed system-wide. It sets no memory or CPU limits. Most of its code is network-proxy and credential machinery, and Joern needs no network at all. [V] Proposal: the Joern adapter applies the same two OS primitives directly. On macOS that is `/usr/bin/sandbox-exec` with a small deny-by-default profile modelled on srt's. On Linux it is `bwrap`. Heap and wall-clock limits stay in the adapter, as decision 0003 already says. Use srt during development to find the policy Joern needs, and keep it as a fallback runner if the direct route proves brittle. [P]
- **(b) What Claude Code covers.** Its OS sandbox covers shell commands and their children only. **Local MCP servers run outside it** with the user's full access (Claude Code docs, verified). So:
  - When AppIntel runs as an MCP server, Joern is outside Claude Code's sandbox, and AppIntel must still isolate Joern itself.
  - What Claude Code does cover in that case: permission prompts and allow/deny rules for which AppIntel tools the agent may call (`mcp__appintel__*`), sandboxing of the agent's own shell commands, workspace trust and `.mcp.json` approval, and keychain storage of its own credentials.
  - When AppIntel is run as a CLI through the Bash tool with the sandbox on, AppIntel and Joern sit inside Claude Code's sandbox. On Linux, a second sandbox nested inside it (bwrap or srt) fails.
  - Claude Code never redacts what AppIntel itself sends to the Claude API.
- **(c) Disproportionate for a local PoC:**
  - a network proxy or domain allowlist for Joern (deny all instead);
  - TLS interception or credential masking;
  - Docker, containers or VMs per job;
  - our own seccomp policies or cgroup CPU and memory controls (use `-Xmx` plus a timeout);
  - a Windows sandbox;
  - sandboxing the Rust core;
  - violation monitoring;
  - an approval UI or permission system for agent actions, which Claude Code already has.

## 1. Question

How should AppIntel, a local Rust CLI, isolate the Joern process that parses an untrusted repository? Joern needs no network, read-only access to the repository, one writable work directory, and memory and time limits. Which security mechanisms can AppIntel leave to Claude Code when it runs inside it? How do comparable tools handle analysis of untrusted code and code leaving the machine? The constraints are reuse over building, and proportionality for a developer-controlled local tool.

Context: architecture section 7 draws a sandbox boundary around Joern ("no network, read-only repository, limits"). It also says analysed code is never executed in the PoC (`docs/architecture/overview.md` section 7). Decision 0003 rule 5 puts timeouts and resource limits in each engine adapter. The Joern measurements recommend script mode, with server mode only on localhost behind authentication, and note that server mode runs arbitrary Scala (`docs/research/technical/joern-on-representative-repositories.md` section 5.4).

## 2. Alternatives

| Option | Covered in |
|---|---|
| Anthropic sandbox-runtime (`srt`) wrapping Joern | Section 4.1 (source read) |
| Rely on Claude Code's sandbox and permissions | Section 4.2 (docs read) |
| Platform primitives directly: macOS Seatbelt (`sandbox-exec`), Linux bubblewrap | Sections 4.1 and 4.4 |
| Linux Landlock through the `landlock` crate | Section 4.4 |
| nsjail | Section 4.4 |
| Containers (Docker), as Privado does | Section 4.3 |
| No sandbox, with adapter limits only (heap, timeout) | Section 6 |

## 3. Repositories, paths and versions

| Item | Version or commit | What was read |
|---|---|---|
| https://github.com/anthropics/sandbox-runtime | `0bbebed0aa9a8e628dc4df8bc30293550a1988eb` (v0.0.83, 2026-11-12), shallow clone in the session scratchpad | `README.md`, `package.json`, `LICENSE`, `src/cli.ts`, `src/sandbox/sandbox-manager.ts`, `src/sandbox/macos-sandbox-utils.ts`, `src/sandbox/linux-sandbox-utils.ts`, `src/sandbox/java-proxy-agent.ts` |
| Installed `srt` on this machine | 0.0.83 (under nvm Node v22.23.1) | `srt --help` only |
| Claude Code docs | Fetched 2026-12-09 | https://code.claude.com/docs/en/sandboxing, `/permissions`, `/security` |
| CodeQL docs | Fetched 2026-12-09 | Two docs.github.com pages (section 8) |
| semgrep/semgrep `metrics.md` | Commit `90fb7e025e5653c8e6f37efbae9bd19a5e783ba6` (2026-09-04) on `develop` | Whole file (via `gh api`) |
| Semgrep Assistant privacy page | Not fetched: docs.semgrep.dev timed out from this machine | Search-result summaries only (section 4.3) |
| Privado-Inc/privado | `2de3b2f5ccf2a0d512e72f852e1256bdb032aa55` (2026-10-14) | `README.md` |
| Privado-Inc/privado-cli | `7a6e8ff99af8b2d3c5ee7e01cf8a780166ef9524` (2024-01-22, last commit) | `pkg/docker/docker.go`, `cmd/scan.go` |
| google/nsjail, containers/bubblewrap, landlock-lsm/rust-landlock | nsjail 3.6, bubblewrap v0.13.1, landlock 0.4.8 | Repo metadata, nsjail README, bubblewrap `COPYING`, rust-landlock `Cargo.toml` |

## 4. Implementation details

### 4.1 sandbox-runtime

**What it is.**
- `@anthropic-ai/sandbox-runtime`, "a general-purpose tool for wrapping security boundaries around arbitrary processes" (`package.json`). [V]
- The README calls it a "Beta Research Preview… APIs and configuration formats may evolve" (`README.md:7-9`). [V]
- It was developed for Claude Code (`README.md:9`). [VC]

**Licence.** Apache-2.0 (`LICENSE`, `package.json` `license`). [V]

**Maturity.** [V: `gh api`, npm registry, `git log`]
- 79 published versions; the first npm release was 2025-10-20 and v0.0.83 came out 2026-11-13. Releases arrive every one to three weeks (v0.0.79 on 2026-10-07, v0.0.80 on 10-16, v0.0.81 on 10-20, v0.0.82 on 11-09, v0.0.83 on 11-13).
- Commits land almost daily in the last 50; most recent work is Windows and proxy fixes.
- 7,463 stars, 688 forks, 372 open issues, 38 contributors.
- 849,637 npm downloads in the week from 2026-12-02 to 12-08.
- Users: Claude Code is the named user [VC]. I did not enumerate other dependents.

**Runtime dependencies.** [V]
- Node `>=22.12.0` (`package.json` `engines`). The `srt` binary is `dist/cli.js`, a Node script. The only single-file compiled build is `srt-proxy`, which is the proxy alone (`package.json` scripts).
- macOS: nothing beyond the built-in `/usr/bin/sandbox-exec`. The README says macOS requires ripgrep (`README.md:730`), but the code checks ripgrep on Linux only: "ripgrep is Linux-only… macOS seatbelt profiles take regex patterns directly, so rg is never invoked there" (`src/sandbox/sandbox-manager.ts:1903-1909`). The README is stale on this point.
- Linux: `bubblewrap` (0.4.0 or later; 0.5.0 for some denies), `socat` and `ripgrep`, all installed system-wide (`README.md` "Platform-Specific Dependencies").
  - Ubuntu 24.04 and later need `sysctl kernel.apparmor_restrict_unprivileged_userns=0`, or an AppArmor profile.
  - Pre-built seccomp filters ship for x86-64 and arm. Other architectures need gcc and libseccomp.
- Windows: alpha. It needs a one-time elevated `srt windows-install`, which creates an `srt-sandbox` user and WFP filters (`README.md:740` and following).

**Platforms and mechanism.** [V]
- macOS: a generated Seatbelt profile run through `sandbox-exec`. The profile starts `(deny default …)` and then allows `process-exec` and `process-fork` (`macos-sandbox-utils.ts:1083-1090`).
- Linux: `bwrap --new-session --die-with-parent` (`linux-sandbox-utils.ts:3611`), plus `--unshare-net` when the network is restricted (`:3696-3699`), `--unshare-pid` (`:3810`) and a user namespace.
  - A seccomp layer refuses `unshare`, `clone` with a user or mount namespace flag, `setns`, `mount` and `pivot_root` inside the sandbox, so the command cannot undo the bind mounts (`README.md` "The command stays in the namespaces made for it").
- Windows: a separate user account with a write-restricted token and a WFP egress filter.

**Filesystem.** [V: `README.md` "Dual Isolation Model" and "Filesystem Configuration"]
- **Reads are allowed everywhere by default.** `denyRead` carves regions out, and `allowRead` re-opens paths inside them. "Read-only repository, nothing else" therefore means `denyRead: ["~"]` (or `/Users`, `/home`) plus `allowRead` for the repository, the Joern install and the JDK.
- **Writes are denied by default.** `allowWrite` lists the writable paths, and `denyWrite` wins inside them.
- A few paths are always writable: the child's stdio, `/tmp/claude`, `~/.npm/_logs` and `~/.claude/debug`.
- Mandatory write denies always apply inside writable paths: shell rc files, `.gitconfig`, `.git/hooks`, `.git/config`, `.vscode/`, `.idea/`, `.claude/commands/`, `.claude/agents/` and `.mcp.json` (`README.md:1196` and following).
- On Linux, `allowWrite` and `denyWrite` take literal paths only. Read globs are expanded once, when the command is wrapped, so a matching file created later is not denied.

**Network.** [V]
- If `network.allowedDomains` is present, even as an empty list, the network is restricted and traffic goes through srt's HTTP and SOCKS5 proxies on the host. The empty list blocks everything (`sandbox-manager.ts:2928-2945`).
- **If `allowedDomains` is absent, the network is not restricted.** A config for Joern must therefore say `"allowedDomains": []` explicitly.
- Even with an empty allowlist, srt still starts its proxies, "so that updateConfig() can enable network access for already-running processes" (`sandbox-manager.ts:2940-2945`).
- On macOS, the profile allows outbound connections only to the proxy ports on localhost (`macos-sandbox-utils.ts:1255-1341`).
- On Linux, the sandbox gets its own network namespace (`--unshare-net`), which holds only a private loopback. The proxies are reached through bind-mounted Unix sockets (`README.md` "Dual Isolation Model").
- **System-resolver DNS is not fenced** on Windows, and the README says this "mirrors the macOS behaviour" (`README.md` Windows "Known limitations"). So on macOS a sandboxed process can still make name lookups, which is a low-bandwidth exfiltration channel. [V for the statement; A that it applies to Joern unchanged]
  - *Correction 2026-12-10 (decision 0014, #85):* the inference is probably wrong. The sentence sits in the README's Windows section and describes srt's Windows backend. srt's generated macOS profile is deny-default, its `mach-lookup` allowlist has no `mDNSResponder` entry, and it filters `mDNSResponder` denials from its violation log as noise (`src/sandbox/macos-sandbox-utils.ts`, at `0bbebed`) [V]. It does allow `com.apple.system.opendirectoryd.libinfo`; whether that resolves names is not verified [A]. The threat model now treats DNS as to be tested (its test 2).
- **Local binding.** `allowLocalBinding` defaults to false. On macOS, setting it lets the command bind any port and connect to localhost on any port. On Linux the setting is ignored, because the sandbox's loopback "is not the host's" (`README.md:462`). Consequence: **a `joern --server` inside srt on Linux cannot be reached from AppIntel over TCP at all.** On macOS it can only with `allowLocalBinding`, which also opens every local service, including AppIntel's embedded PostgreSQL. Script mode, with files and stdio, fits the sandbox. [V for srt behaviour; A that Joern's server has no Unix-socket option]
- **JVM specifics.** srt injects a `-javaagent` through `JAVA_TOOL_OPTIONS` so that JVMs use its proxy. Every JVM then prints `Picked up JAVA_TOOL_OPTIONS: …` to stderr. A jlinked runtime without `java.instrument` "will refuse to start under the sandbox" (`README.md:1122`). [V] The Joern adapter's stderr parsing, and the JDK that the environment manager downloads, would have to allow for this. [A]

**Wrapping an arbitrary command from Rust.** [V: `src/cli.ts:341-357`, installed `srt --help`]
- `srt [--settings <path>] [--debug] [--control-fd <fd>] <command...>` spawns the argv directly (`cli.ts:690`), or a shell string with `-c`.
- It exits with the child's exit code and reports a signal kill (`cli.ts` around 580-620).
- So a Rust adapter can spawn `srt --settings /path/joern-policy.json -- /path/jdk/bin/java … io.joern…` as an ordinary child process.
- A library API exists too (`SandboxManager.wrapWithSandbox`), but it is TypeScript, so it would still need Node.

**Resource limits.** [V] None. A search of `src/` for `rlimit`, `ulimit`, `cgroup` and memory limits finds only the proxy's own buffer caps. srt has no wall-clock timeout for the child. Memory, CPU and time stay with the caller.

**Documented limitations and escape caveats.** [V: `README.md:1321-1345`]
- Network filtering is by hostname only. Broad domains allow exfiltration, and domain fronting can bypass the filter.
- `allowUnixSockets` (for example `docker.sock`) can grant host access.
- Broad write permissions, for example to `$PATH` directories or shell rc files, enable escalation.
- Installing srt inside a writable project lets a sandboxed command rewrite it.
- `enableWeakerNestedSandbox` (for Docker) "considerably weakens security".
- `allowAppleEvents` removes code-execution isolation on macOS.
- `allowNestedUserNamespaces` voids the write denies.
- On Linux, proxying relies on `HTTP_PROXY`-style variables, so programs that ignore them simply cannot connect.
- bubblewrap accepts at most about 9,000 arguments (about 3,000 mounts), and each git repository inside a writable directory costs four mounts (`README.md:1193`).
- `sandbox-exec` itself is marked DEPRECATED in its macOS man page (verified on macOS 27.2.1 with `man sandbox-exec`). It still ships, and srt and Claude Code rely on it.

### 4.2 Claude Code's sandbox and permissions

All from https://code.claude.com/docs/en/sandboxing, `/permissions` and `/security`, fetched 2026-12-09. [VC: vendor documentation; behaviour not tested here]

**The sandbox.**
- **Off by default.** It is enabled with `/sandbox` or `sandbox.enabled: true`. It is built on the same primitives as srt: Seatbelt on macOS, bubblewrap and socat on Linux and WSL2. Native Windows runs commands unsandboxed.
- **Scope.** "The sandbox covers shell commands only. Claude's file tools, MCP servers, and hooks run outside it."
  - It applies to Bash, PowerShell and Monitor commands and their child processes.
  - Local MCP servers, hooks, LSP servers and mods "run with your full access".
- **Defaults.**
  - Writes: the working directory, a temp directory and added directories.
  - Reads: "most of the machine, including credential files such as `~/.ssh`".
  - Network: through a proxy with an empty `allowedDomains`.
  - The environment is inherited, secrets included.
- **What a user configures.**
  - `sandbox.filesystem.allowWrite`, `denyRead`, `allowRead` and `denyWrite`.
  - `sandbox.network.allowedDomains`.
  - `sandbox.credentials` (deny or mask files and environment variables).
  - `excludedCommands`.
  - `allowUnsandboxedCommands` and `failIfUnavailable`, which together give strict mode.
  - `autoAllowBashIfSandboxed`.
- **Escape hatches.**
  - `dangerouslyDisableSandbox` retries are gated by the permission mode.
  - `excludedCommands` run with "no filesystem restrictions and no network proxy".
  - Without `failIfUnavailable`, Claude Code silently runs commands unsandboxed when dependencies are missing.
- **Stated limits.** Hostname-only filtering with domain fronting possible; Unix socket escalation; broad write escalation; "not a complete isolation boundary". For a boundary around everything, including MCP servers, the docs say to run the whole of Claude Code inside srt or a dev container.

**Permissions.**
- Allow, ask and deny rules per tool (`Bash(...)`, `Read(...)`, `Edit(...)`, `WebFetch(...)`, `mcp__<server>__<tool>`).
- Modes: `default`/manual, `acceptEdits`, `plan`, `auto` (with a classifier), `dontAsk` and `bypassPermissions`.
- Managed settings let an organisation enforce them.
- Permissions "apply to Bash, Read, Edit, WebFetch, MCP, and other tools". The sandbox is described as the complementary OS layer that "still appl[ies] even if a prompt injection bypasses Claude's decision-making".

**Prompt injection.** Claude Code's listed protections are:
- permission prompts;
- network command approval;
- WebFetch summarisation by a separate model call;
- workspace trust and `.mcp.json` approval;
- command-injection detection;
- fail-closed matching of unknown commands.

Anthropic "does not security-audit or manage any MCP server".

**What this means for AppIntel.** [A unless marked]
- **As a local MCP server inside Claude Code.**
  - AppIntel's process, and Joern started by it, run outside Claude Code's sandbox. [V per docs: local MCP servers run outside, with full access. The docs do not say so explicitly for processes the server spawns. That they are also outside is an inference, but there is no mechanism that would put them inside.]
  - Claude Code covers who may call AppIntel's tools (per-tool permission rules and prompts) and what the agent does with its own shell and file tools.
  - AppIntel still owns: Joern's isolation; its own Claude API egress and redaction; treating repository text as data in its own prompts; and the read-only nature of its tool layer (decision 0004).
- **As a CLI or skill run through Claude Code's Bash tool.**
  - With the sandbox on, AppIntel, its embedded PostgreSQL and Joern all inherit Claude Code's sandbox.
  - AppIntel's calls to the Claude API would need `api.anthropic.com` in `allowedDomains`. Writes outside the project, for example a cache under `~`, would need `allowWrite`.
  - AppIntel's own Joern sandbox would then be nested. On Linux this fails, because "a nested bubblewrap or `srt`" fails with `EPERM` (`sandbox-runtime/README.md:715`). [V] On macOS, whether `sandbox-exec` can be nested is not verified here.
  - Practical consequence: the adapter must detect that it is already sandboxed and either rely on the outer sandbox or refuse. [P]
- **Standalone** (no Claude Code): nothing from Claude Code applies.
- **In every mode:** Claude Code's permission rules do not inspect or redact what AppIntel's own Claude client sends. The redaction decided in #49 is AppIntel's.

### 4.3 Comparable products

**CodeQL.** [VC: docs.github.com, fetched 2026-12-09]
- `codeql database create` runs the project's build for compiled languages, either through the autobuilder or through `--command`.
- `--build-mode none` creates a database without a build for C/C++, C#, Java and Rust. Default setup uses it for those languages, except that a repository with Kotlin gets autobuild. Go and Swift use autobuild or manual builds.
- The page lists the costs of `none`: generated code is not analysed, and dependency guesses may be inaccurate. It does not say whether `none` fetches dependencies.
- **Neither page says anything about isolation, sandboxing or the risk of building untrusted code.** Not found.
- The inference [A] is that CodeQL leaves isolation to the CI runner, usually an ephemeral GitHub Actions VM.
- Relevance: CodeQL's no-build mode matches AppIntel's "never execute analysed code" rule. Where CodeQL does build, it relies on the runner, not on its own sandbox.

**Semgrep.**
- **Local scanning** (`semgrep scan`): "Source code [and] Private rules… never leave your environment and are not sent or shared with anyone" (`metrics.md`, under "Data NOT collected ever"). [VC]
  - Metrics default to `--metrics auto`: they are sent when rules are pulled from the Semgrep Registry or the user is logged in. `--metrics off` sends none. [VC]
  - `semgrep login && semgrep ci` sends filenames, commit metadata and finding data to the AppSec Platform, "Even in that case, your source code and private rules will never be sent" (`metrics.md`). [VC]
  - In practice, findings carry code snippets in platform features. Not checked here. [A]
- **Semgrep Assistant** (the AI feature). The privacy page (https://semgrep.dev/docs/semgrep-assistant/privacy, which redirects to docs.semgrep.dev) timed out from this machine. The points below come from search-result summaries of that page and of the getting-started page. They are vendor claims at one remove, unverified. [VC]
  - Assistant sends "relevant lines of code" to its AI subprocessors, OpenAI and Amazon Bedrock, under zero-data-retention agreements.
  - An admin enables it under Settings > General > Assistant, with an "Allow code snippets in AI prompts" toggle. So it is opt-in per organisation.
  - Versions of the page disagree about Semgrep's own storage: one says prompts and responses are logged for evaluation, another says AI responses are kept for up to 6 months.
  - A stricter "minimal data retention" tier is available on request to support.
- Relevance: the same split AppIntel plans. Deterministic analysis is local. Only the AI step sends code excerpts, which an administrator explicitly enables, and the vendor relies on provider zero-retention terms.

**Privado** (CLI).
- The CLI requires Docker. `privado scan <dir>` runs the scanner image in a container (Privado `README.md` "Quick Start"). [V]
- Source read in `privado-cli/pkg/docker/docker.go` `getContainerHostConfig`. [V]
  - The source directory is bind-mounted without `ReadOnly`, so it is writable. Results go to `<dir>/.privado/privado.json`.
  - Key and config mounts are read-only.
  - The host's Maven and Gradle package caches are mounted in.
  - The `HostConfig` sets no network mode and no memory or CPU limits, so Docker defaults apply: network on, no limits.
- Upload: after a scan the CLI asks permission to sync results to Privado Cloud. `--upload` and `--skip-upload` flags exist (`cmd/scan.go:60-61`). Container environment variables carry `PRIVADO_SYNC_TO_CLOUD` and `PRIVADO_METRICS_ENABLED` (`cmd/scan.go:249-250`). [V]
- "No code is sent to the cloud–only the JSON output generated by the scan", and "Since the scan is local, you never have to worry about your code leaving your machine" (README). [VC]
- privado-cli's last commit is 2024-01-22. [V]
- Relevance: Privado gets isolation from Docker, but in practice only process and filesystem separation. Network stays open and the source mount is writable. Requiring Docker would contradict AppIntel's no-manual-setup answer (architecture section 7, review answer Q1).

### 4.4 Alternative mature sandboxes (one paragraph each)

**bubblewrap, directly** (LGPL-2.1 licence per `COPYING`; v0.13.1, 2026-10-14; 9.8k stars). [V metadata] This is the Linux primitive srt uses. It is an unprivileged setuid-free namespace sandbox, used by Flatpak. A Joern policy fits in one argv:
- `--unshare-all --die-with-parent --new-session`;
- `--ro-bind` for `/usr`, the JDK, the Joern install and the repository;
- `--bind` for the work directory;
- `--tmpfs /tmp` and `--proc /proc` (the exact flag set is a proposal [P]).

It is a system package, not a Rust crate. Ubuntu 24.04's AppArmor restriction applies to it as it does to srt. It does not limit memory or CPU, so add `prlimit` or `setrlimit` before exec, or rely on `-Xmx` and the timeout. Shelling out to a separate binary carries no copyleft issue [A, not legal advice].

**Landlock through the `landlock` crate** (MIT OR Apache-2.0; 0.4.8, 2026-11-20). [V metadata] Landlock is an unprivileged Linux security module. A process restricts its own filesystem access, and from ABI v4 (kernel 6.7) also TCP bind and connect, before it `exec`s Joern. It can be done from Rust in a `pre_exec` hook, with no external binary. [A from Landlock docs knowledge, not read for this ticket] Limits: Linux only; restrictions depend on the kernel ABI, so older kernels silently get less; no network namespace, so UDP and DNS are not covered. It is a good complement to bwrap, or a fallback where bwrap is missing. [A]

**nsjail** (Apache-2.0; 3.6, 2026-03-18; Google). [V metadata and README] Linux-only. It has namespaces, Kafel seccomp policies, cgroup v1 and v2 memory, PID and CPU limits, `--rlimit_as`, `--rlimit_cpu` and a wall-time limit (`--time_limit`, default 600 s) (nsjail `README.md`). Unlike srt and bwrap it does resource limits too. But it is a C++ binary that users would have to build or install, it targets server-side jailing, and it has no macOS story. Disproportionate for the PoC; it suits the hosted vision's "sandboxed engine workers per job" (architecture section 7). [A]

**macOS Seatbelt, directly.** `/usr/bin/sandbox-exec -f <profile> <argv>` is built in. It is marked deprecated but still shipped and used by srt and Claude Code (sections 4.1 and 4.2). A Joern profile needs:
- `(deny default)`;
- process exec and fork;
- reads of the system library paths, the JDK, the Joern install and the repository;
- writes to the work directory and a private temp directory;
- no `network*` rules, which leaves even localhost denied.

srt's `macos-sandbox-utils.ts` is a tested reference for the details that bite, such as dual-stack IPv6 loopback, string-literal length limits and `/dev` rules. Its Apache-2.0 licence allows reusing those rules with attribution. [V licence; P approach] macOS has no reliable memory rlimit for a JVM, so `-Xmx` and the timeout carry the limit. [A]

## 5. Reusable parts

- **Platform primitives, reused as they are:** `sandbox-exec` (macOS, built in) and `bwrap` (Linux, system package). They are mature, maintained by the OS vendor or the Flatpak/containers project, and are what both srt and Claude Code use. [V]
- **sandbox-runtime as knowledge and as a development tool.** Its Seatbelt and bwrap rule builders and its test suite (`test/sandbox/*.test.ts`, about 80 files) show the pitfalls. `srt --debug` prints sandbox violations, which is a cheap way to discover exactly which paths Joern touches before writing AppIntel's own profile. [V files exist; P use]
- **sandbox-runtime as a fallback runner.** If the direct route proves brittle, `srt --settings <generated.json> -- java …` is a drop-in child process. It needs a pinned Node in the environment manager. [P]
- **Claude Code's permission system:** per-tool allow, ask and deny rules for AppIntel's MCP tools, at no cost to AppIntel. [VC]
- **Joern's own controls**, which AppIntel already plans: `-J-Xmx` (heap), script mode over stdio, fixed query templates (decision 0003). [V in prior research]

## 6. Licence

| Component | Licence | Note |
|---|---|---|
| sandbox-runtime | Apache-2.0 | Copying rule snippets requires keeping the licence and a NOTICE attribution [A] |
| bubblewrap | LGPL-2.1 (`COPYING`) | Run as a separate binary |
| rust-landlock | MIT OR Apache-2.0 | Rust crate |
| nsjail | Apache-2.0 | Not proposed for the PoC |
| `sandbox-exec` | Part of macOS | Deprecated, still shipped |
| Semgrep | LGPL-2.1 (repo) | Comparison only |
| Privado CLI and core | LGPL-3.0 | Comparison only |

## 7. Limits and risks

- **Seatbelt deprecation.** Apple could remove or change `sandbox-exec`. The mitigation is that srt and Claude Code depend on it too, so a replacement path would be visible early. [A]
- **Reads.** With every option, "read-only repository" is not the default. srt and Claude Code both allow reads everywhere unless told otherwise. The policy has to deny the home directory and re-allow the paths Joern needs. A compromised Joern that can read `~/.ssh` could put its contents into output that AppIntel later sends to the Claude API. That is the realistic exfiltration path for a parser exploit when the network is blocked. [A]
- **DNS.** On macOS the system resolver stays reachable (srt README). Blocking it would take more than a Seatbelt profile. Proportionate response: accept and record. [A] *Correction 2026-12-10 (decision 0014, #85): based on a misreading of the README's Windows section; see section 4's network notes. To be tested, not accepted.*
- **Reads, addendum 2026-12-10 (#85).** A deny-home carve-out still leaves the rest of the disk readable. The threat model now requires a deny-by-default read allowlist (srt `denyRead: ["/"]` plus `allowRead`, or the generated profile), and E4 (#81) tests it. srt keeps a more specific `denyRead` inside an allowed region denied (`README.md:119` at `0bbebed`), so masking `.env*`, keys and certificates inside the repository is one rule each. [V for the README; A that the engine tolerates it]
- **Linux, addendum 2026-12-10 (#85).** The PoC is macOS only. If Linux is built, bubblewrap 0.8 and later have `--disable-userns`, which stops the sandboxed command creating a nested user namespace (release notes, 2023-02-27) [V, `gh api repos/containers/bubblewrap/releases`]. That covers the reason srt adds its seccomp layer, without our own seccomp policy. [A]
- **Server mode.** It is incompatible with a strict no-network sandbox on Linux (section 4.1). If server mode is needed for latency, it either runs outside the sandbox, which prior research rejects for untrusted input, or needs a design that the threat model must decide. [V for the incompatibility; A for the options]
- **Nested sandboxes** under Claude Code's Linux sandbox fail. The adapter needs a detection-and-fallback rule (section 4.2). [V Linux; macOS unknown]
- **Ubuntu 24.04 AppArmor.** It blocks bwrap until a sysctl change or an AppArmor profile. This affects "no manual setup" on that distribution whichever wrapper is used. [V per srt README]
- **No primitive here limits memory on macOS.** The JVM heap flag bounds the heap, not native memory or the astgen helper binaries. The timeout and process-group kill are the backstop. [A]
- **srt churn.** At 0.0.x, with a release every one to three weeks and a stated beta status, pinning would be needed. [V]

## 8. Evidence links

- sandbox-runtime: https://github.com/anthropics/sandbox-runtime at `0bbebed0aa9a8e628dc4df8bc30293550a1988eb`; npm https://www.npmjs.com/package/@anthropic-ai/sandbox-runtime.
- Claude Code: https://code.claude.com/docs/en/sandboxing, https://code.claude.com/docs/en/permissions, https://code.claude.com/docs/en/security.
- CodeQL:
  - https://docs.github.com/en/code-security/codeql-cli/getting-started-with-the-codeql-cli/preparing-your-code-for-codeql-analysis
  - https://docs.github.com/en/code-security/code-scanning/creating-an-advanced-setup-for-code-scanning/codeql-code-scanning-for-compiled-languages
- Semgrep:
  - https://github.com/semgrep/semgrep/blob/90fb7e025e5653c8e6f37efbae9bd19a5e783ba6/metrics.md
  - https://semgrep.dev/docs/semgrep-assistant/privacy (not reachable from this machine)
  - https://semgrep.dev/docs/semgrep-assistant/getting-started (search summary only)
- Privado:
  - https://github.com/Privado-Inc/privado/blob/2de3b2f5ccf2a0d512e72f852e1256bdb032aa55/README.md
  - https://github.com/Privado-Inc/privado-cli/blob/7a6e8ff99af8b2d3c5ee7e01cf8a780166ef9524/pkg/docker/docker.go
  - https://github.com/Privado-Inc/privado-cli/blob/7a6e8ff99af8b2d3c5ee7e01cf8a780166ef9524/cmd/scan.go
- Alternatives: https://github.com/containers/bubblewrap, https://github.com/landlock-lsm/rust-landlock, https://github.com/google/nsjail.
- Prior AppIntel documents: `docs/architecture/overview.md` section 7; `docs/decisions/0003-structure-from-own-extraction-dataflow-confirmed-by-joern.md` rule 5; `docs/research/technical/joern-on-representative-repositories.md` section 5.4; `docs/research/open-source/code-property-graph-engines.md` section 4.

## 9. Recommendation

**(a) Reuse sandbox-runtime for Joern?** Not as a shipped dependency in the PoC. Yes as a reference implementation and a development tool, and as the fallback if the direct route fails. [P]

How:
1. The Joern adapter builds the boundary from the platform primitive srt itself uses.
   - macOS: `sandbox-exec -f <generated profile>`.
   - Linux: `bwrap` with `--unshare-all --die-with-parent`, read-only binds for the JDK, Joern and the repository, and one writable work directory.
   - Optionally, Landlock in `pre_exec` as defence in depth.
   - Native Windows: unsupported for the PoC.
2. The policy is deny-by-default for network, deny-by-default for writes, and an allowlist for reads. This avoids srt's two traps: a missing `allowedDomains` means open network, and reads are allowed everywhere by default.
3. Limits stay in the adapter, as decision 0003 says:
   - `-J-Xmx` from the measured 4 to 6 GB guidance;
   - a wall-clock timeout per build and per query;
   - kill the whole process group on timeout;
   - a cap on output size, with output treated as data.
4. Before writing the profile, run Joern once under `srt --debug` with a deny-home policy on the juice-shop prototype. This records the paths it touches and checks that `JAVA_TOOL_OPTIONS` injection and the astgen helpers work. It is a throwaway prototype, and needs a ticket. [P]
5. Prefer script mode inside the sandbox. Server mode cannot be reached from outside a Linux network namespace, and the threat model has to choose explicitly if latency demands it.

Why not srt directly:
- It adds a Node 22 runtime to the environment manager.
- It adds three system packages on Linux.
- It is a self-declared beta with fast-moving configuration.
- It would run proxies that a no-network child never uses.
- It brings no resource limits.

The user's principle "reuse mature components" is still met. The components reused are Seatbelt and bubblewrap. srt is the integration layer, and its value is network filtering that AppIntel does not need.

**(b) What Claude Code already covers when AppIntel runs inside it.** [VC for Claude Code behaviour; A for the mapping]
- Whether the agent may call each AppIntel tool: permission rules on `mcp__appintel__*`, prompts, managed settings and modes.
- OS isolation of the agent's own shell commands, if the user enables the sandbox.
- Workspace trust and approval of `.mcp.json` servers.
- Storage of Claude Code's own credentials.
- Prompt-injection mitigations around Claude Code's own tools (permission gating, WebFetch summarisation, command-injection detection).
- Code edits and their review in the development lifecycle.
- The agent's own API traffic, under Anthropic's terms.

It does **not** cover:
- Joern or any process AppIntel spawns as an MCP server (outside the sandbox).
- AppIntel's own Claude API calls and their redaction.
- Prompt injection inside AppIntel's own investigations.
- The secrets or personal records AppIntel finds and persists (decision 0006 minimisation).
- The standalone mode.

AppIntel should therefore not build:
- an approval UI or permission system for agent actions;
- a sandbox for the agent's shell;
- credential storage for the agent.

**(c) Disproportionate for a local PoC.** [P]
- A network proxy, domain allowlist, TLS interception or credential masking for Joern. Joern needs no network, so deny it all.
- Docker, containers or VMs per analysis, as Privado does. They require manual setup and conflict with review answer Q1.
- Custom seccomp policies, cgroup CPU and memory controls, or nsjail. Use `-Xmx` plus a timeout and a process-group kill. Revisit for the hosted vision.
- A Windows sandbox.
- Sandboxing the Rust core or the in-process tree-sitter extraction. AppIntel is trusted code. Parser memory-safety risk is accepted and recorded.
- Sandbox violation monitoring or alerting.
- Blocking DNS on macOS.
- Re-implementing permission prompts or agent tool gating that Claude Code provides.

What stays proportionate:
- no network for Joern;
- read allowlist and single write directory;
- heap limit, timeout and process-group kill;
- never executing analysed code (already decided);
- fixed query templates (decision 0003);
- treating all tool output as data.

## 10. Remaining uncertainty

- Whether `sandbox-exec` can be applied inside an already-sandboxed process on macOS, which is the case when AppIntel runs via Claude Code's sandboxed Bash. Not tested.
- Whether processes spawned by a local MCP server are outside Claude Code's sandbox. The docs say the server itself is. Children being outside is an inference.
- The exact file paths and system services Joern, its JDK and its astgen helpers need under a deny-default Seatbelt profile. Needs the prototype in recommendation (a) step 4.
- Whether any Joern frontend attempts network access by default, for example dependency fetching in the Go or C# frontends. Not checked. A network-denied sandbox would turn such attempts into failures that the adapter must detect.
- Whether Joern's server mode can listen on a Unix socket. Not checked; it matters only if server mode is wanted inside the sandbox.
- Semgrep Assistant's data handling: the primary page could not be fetched, and the summaries conflict on Semgrep's own retention.
- Whether CodeQL `build-mode none` fetches dependencies over the network. Not stated on the pages read.
- Other users of sandbox-runtime besides Claude Code. Not enumerated.
- macOS memory limiting for a JVM beyond `-Xmx`. Assumed unreliable, not tested.
