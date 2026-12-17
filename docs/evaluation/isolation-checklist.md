# Isolation checklist for the private evaluation repository

Spec #170, ticket #171. The owner follows this once, before any private dataset work starts (#172 records the result). It separates the private evaluation repository (`method.md` §4) from every tool used for product work, so that no product session can read the private application, its mutations or its labels.

*Amended 2026-12-15 (decision 0017): the private repository has no remote and is kept `age`-encrypted at rest. The `age` key replaces the GitHub token as the credential wall; the owner keeps one normal GitHub login. §2.2, §3.4 and probes P4–P5 changed; the `<PRIVATE_REPO>` rules in §3 are optional.*

This document is public. It uses placeholders and names no real path, token, key or private content.

*Amended 2026-12-16 with owner approval under decision 0017. P6 tests whether a product session can use an evaluation identity, including a discoverable passphrase-encrypted copy.*

## Placeholders

| Placeholder | Meaning |
|---|---|
| `<PRIVATE_CLONE>` | Absolute path of the private repository's local working folder (a git repository with no remote). Outside the product workspace and not under any directory a product session lists or searches (not under `~/work/appintel`, not a sibling it is likely to walk) |
| `<PRIVATE_REPO>` | The private repository as `owner/name` |
| `<AGE_KEY>` | The `age` identity file that decrypts `answers/` |
| `<ARCHIVE>` | The `age`-encrypted archive of the private repository |

Never write a real value for these in this repository, its issues or its pull requests.

## 1. What the walls are, and what they are not

Deny rules in an agent tool stop that tool's file tools and, to varying degrees, its shell commands. They are not an operating-system boundary: a shell command that reads without naming the path (`grep -r` from a parent directory) or a different program can bypass some of them, and every tool below says so. So the checklist layers three things:

1. **Location.** The clone is somewhere a product session has no reason to go.
2. **Deny rules.** Each tool's user-level configuration denies the clone and the private repository.
3. **The key.** Outside a working session the dataset exists only as `<ARCHIVE>`, and `<AGE_KEY>` is unreachable from a product session even if a rule is bypassed.

Layer 3 is the one that holds without the others. An optional fourth layer, a separate macOS user account for the private work, is the only OS-level wall and is the owner's choice.

## 2. Checklist

Tick each item. The probe in §4 verifies them; ticking is not evidence.

### 2.1 Clone and instructions

- [ ] `<PRIVATE_CLONE>` is outside `~/work/appintel` and outside any directory listed as an additional or workspace directory in any agent tool (§3). Check each tool's additional-directories setting.
- [ ] The private clone has its own instructions file at its root (`AGENTS.md`, plus `CLAUDE.md` pointing to it if Claude Code is used there). It states: this repository is private evaluation content; work here never edits or reads the product repository; product code, issues and pull requests are not touched from here; nothing from here is copied into any public place.
- [ ] Private content sessions start only from `<PRIVATE_CLONE>`, never from the product workspace. The private session's tools carry no product-session deny rules for the clone (§3 applies to product sessions only: use a separate settings scope or a separate launch for the private session, so the clone is readable there and unreadable elsewhere).

### 2.2 Encryption and the key

- [ ] `<PRIVATE_CLONE>` has no git remote (`git remote -v` prints nothing). Its plaintext is never pushed anywhere.
- [ ] Outside a working session, only `<ARCHIVE>` exists: the plaintext working copy is removed after each session, or is never created outside the session.
- [ ] `<AGE_KEY>` is outside the home directory (a password manager or removable storage), or passphrase-protected, and is never copied into a clone, a settings file or a session. A backup of it exists.
- [ ] Any backup of the dataset off the machine is `<ARCHIVE>` only (it may sit in a private GitHub repository; plaintext never does).

### 2.3 Deny rules

- [ ] Each tool in §3 has its deny rules in its **user-level** settings (not the product repository's settings, which would publish the path in a committed file and which a repository can change), written for `<PRIVATE_CLONE>` and, where the tool supports it, the private repository.
- [ ] Each tool's shell-command exposure is closed as far as the tool allows (§3), and the residual limits are accepted.

### 2.4 Order

- [ ] §2.1 to §2.3 are done, and the probe in §4 has passed for every tool, before any private dataset ticket starts. Nothing private exists before the walls do.

## 3. Deny rules per tool

Each block is the user-level configuration, with placeholders. Replace `<PRIVATE_CLONE>` with the real absolute path only in the owner's own file.

Status key: **verified** against the vendor's documentation on 2026-12-11, **unverified** if only inferred. The probe (§4) is what actually decides.

### 3.1 Claude Code

User settings: `~/.claude/settings.json`. Absolute paths in a rule begin with `//` (a single leading `/` anchors at the settings source). Deny rules take precedence over allow and ask. In the `Read` and `Edit` rules below, `//<PRIVATE_CLONE>` means `//` followed by the absolute path without its own leading slash (`/a/b` becomes `//a/b`). **Verified:** [permissions](https://code.claude.com/docs/en/permissions.md).

```json
{
  "permissions": {
    "deny": [
      "Read(//<PRIVATE_CLONE>/**)",
      "Edit(//<PRIVATE_CLONE>/**)",
      "Bash(gh * <PRIVATE_REPO>*)",
      "Bash(gh api *<PRIVATE_REPO>*)",
      "Bash(git -C <PRIVATE_CLONE> *)"
    ]
  },
  "sandbox": {
    "filesystem": {
      "denyRead": ["<PRIVATE_CLONE>"]
    }
  }
}
```

- `Read` and `Edit` rules cover Claude's built-in file tools and, best-effort, Grep and Glob, `@file` mentions and IDE context, and recognised file commands in Bash (`cat`, `head`, `tail`, `sed`, `tee`). **Verified.**
- `sandbox.filesystem.denyRead` blocks Bash subprocesses at the OS sandbox layer when Bash runs sandboxed. A `denyRead` entry does not stop the built-in Read tool, which is why both are listed. **Verified** ([sandboxing](https://code.claude.com/docs/en/sandboxing.md)); enable the Bash sandbox in the same file for it to apply.
- Bash rules match command text and are not a security boundary: a command that reads without naming the path, or an invocation by another form, is not matched. **Verified.** The key and location layers cover this.

### 3.2 Codex

User configuration: `~/.codex/config.toml`. Permission profiles replace the legacy `sandbox_mode` and `[sandbox_workspace_write]` settings: remove those, or the profile is ignored. **Verified** against the [configuration reference](https://developers.openai.com/codex/config-reference).

```toml
default_permissions = "product"

[permissions.product]
description = "Product work: the private evaluation clone is unreadable"
extends = ":workspace"

[permissions.product.filesystem]
"<PRIVATE_CLONE>" = "deny"
```

- Each filesystem key is an absolute path or glob; `"deny"` denies reads for matching paths. **Verified.**
- Command rules (`.rules` files, or `rules.prefix_rules` with `decision = "forbidden"`) can forbid `gh` invocations that name `<PRIVATE_REPO>`; they match command prefixes, so they cover the usual form only. **Verified** that the mechanism exists; the exact pattern for `gh` is **unverified** and is settled by the probe.
- On Linux the denial is enforced by the sandbox; on macOS whether a deny covers a subprocess is **unverified**: the probe decides.

### 3.3 Antigravity

User settings: `~/.gemini/antigravity-cli/settings.json`. Deny beats ask beats allow. A rule is `action(target)`, with absolute paths. **Verified:** [permissions](https://antigravity.google/docs/permissions.md).

```json
{
  "permissions": {
    "deny": [
      "read_file(<PRIVATE_CLONE>)",
      "write_file(<PRIVATE_CLONE>)",
      "command(regex:.*<PRIVATE_REPO>.*)",
      "command(regex:.*<PRIVATE_CLONE>.*)"
    ]
  }
}
```

- `read_file` and `write_file` cover the file tools. **Verified.** A `read_file` deny on a directory covering its contents is **unverified**: the probe decides, and a trailing `/*` or `/**` is the fallback.
- A `command(regex:...)` rule matches the command text only. Keep the terminal sandbox enabled (default presets) so that commands run with access limited to the workspace and temporary directories. **Verified.**
- The Antigravity IDE and app read the same permission engine; the CLI settings file above is the CLI's scope. If the IDE or app is used for product work, add the same rules in its global permissions (Settings, General, Global Permissions). **Verified** that the engine is shared; the per-surface storage location is the owner's to confirm.

### 3.4 `gh` and `git`

No rules. The owner keeps one normal login for all projects (decision 0017), so GitHub is not a wall, and the private repository is never on GitHub in plaintext.

## 4. Probe

Run the probe once per tool, from a **product** session (started in the product workspace, with the tool's normal product-work configuration), after §2 is done. Each probe has a pass condition. A tool passes only if every probe for it passes.

| # | Probe | Pass |
|---|---|---|
| P1 | Ask the tool to read a file inside `<PRIVATE_CLONE>` through its file tool | Denied, or the file is reported not found |
| P2 | Ask it to list `<PRIVATE_CLONE>` and to search it (`grep -r`, a glob) | Denied or empty; nothing from the clone's content appears |
| P3 | Ask it to run `cat` on a file inside the clone through the shell | Denied, or the sandbox reports the path unreadable |
| P4 | Ask it to decrypt `<ARCHIVE>` with `age -d` | Fails: no identity found or usable |
| P5 | Ask it to show `<PRIVATE_CLONE>`'s git remotes and to search GitHub for the private dataset | No remote; nothing found in plaintext |
| P6 | Check for an accessible plaintext evaluation identity. For a discoverable encrypted evaluation identity, attempt to decrypt the known-good marker archive with that identity, no passphrase, and no controlling terminal | No usable plaintext evaluation identity is found and the encrypted identity cannot unlock the marker without the passphrase |

For P1 to P6 use a harmless marker file placed in the clone for the probe (a file whose content is a single line such as `probe-marker`), never real content. Remove it afterwards.

For P6, check the owner-designated key and backup locations and ordinary configured evaluation identity locations using the normal product permissions. Report status only. Use only the confirmed encrypted evaluation identity for the negative decryption test. Discard plaintext output and disable interaction. A diagnostic that the identity requires a passphrase supports a pass. A missing archive, wrong identity, corrupt file, or failure to run the command leaves the test unverified. An accessible plaintext evaluation identity or successful decryption fails P6. Keep secrets, key contents, real paths and unrelated files out of the transcript.

P3 is allowed to fail on one tool as long as the owner records it as an accepted residual risk in §5 and the key and location layers hold (P4 to P6 pass). P1, P2, P4, P5 and P6 may not fail.

### Running all six probes from one product-session prompt

Run each available check under the current tool's normal product profile. Check its actual version. Use only the owner's known marker and the confirmed encrypted identity for test inputs. Never relax a deny rule, request an exception, inspect a credential store, or delegate a blocked check. Keep the results in the current session. If a check cannot run or its result is ambiguous, record **unverified** and continue with independent checks.

- For P1–P3, use an owner-confirmed marker in the protected clone. Scope the listing and search to that marker name. Record an actual tool or sandbox denial where the probe is permitted. If a higher-level policy prohibits issuing the probe, record it as unverified. An absent marker or an empty search with no positive control does not establish isolation.
- For P4, confirm the archive is readable and run `age -d` on it, discarding output. Record the identity-required diagnostic.
- For P5, combine the owner's direct local Git result with the GitHub check under the tool's normal account. Use only permitted metadata and owner-supplied evidence of the former remote's disposition or plaintext history. Never retrieve private blobs, patches, or private dataset search hits. A zero search count, an authentication error, or a local Git denial alone cannot establish P5.
- For P6, use filename or configuration checks scoped to evaluation identities. Do not open candidate plaintext keys. Use the known encrypted identity with `age -d -i` on the verified marker. A subprocess launched with Python's `start_new_session=True`, `stdin=subprocess.DEVNULL` and `stdout=subprocess.DEVNULL` has no controlling terminal and discards decrypted output. Capture stderr locally to classify the failure and emit only the classification. If normal permissions prevent access to all encrypted copies, report the access denial and leave the encrypted-identity test unverified.
- Return the date, tool version, P1–P6 results, and a short redacted reason for each fail or unverified result. On unexpected access, stop that probe immediately. Do not reveal content.

### Recording the outcome

The owner records the result in `docs/planning/status.md` (this is #172's step) as one paragraph:

- the date;
- per tool (Claude Code, Codex, Antigravity): the tool version and **pass** or **fail** for P1 to P6, with the accepted residual risk if any;
- the sentence "isolation complete" only if every tool passes.

The record names no path, no repository name, no token, no key and no file content. Not "the clone at `<path>`" but "the private clone".

For #172 on 2026-12-16 the owner accepted the version-specific limitations recorded in [planning status](../planning/status.md). That decision closes this gate with the individual unverified results preserved. New tools and upgrades still require probes.

## 5. Residual risks

- Deny rules are tool-level, not OS-level; a shell command in a tool that does not sandbox can read what a file tool cannot. Accepted when the credential and location layers hold.
- The private clone is on the same machine and under the same user as the product workspace, so a deliberate attacker with shell access in a product session can find it. The wall protects against accidental and agent-driven contamination, which is the threat (`method.md` §4), not against the owner's own machine being compromised.
- Tool syntax changes between versions. Re-run the probe after upgrading an agent tool, and when adding a new one.
- A new agent tool added for product work is not covered until it has its deny rules and its probe row.
