# Isolation checklist for the private evaluation repository

Spec #170, ticket #171. The owner follows this once, before any private dataset work starts (#172 records the result). It separates the private evaluation repository (`method.md` §4) from every tool used for product work, so that no product session can read the private application, its mutations or its labels.

This document is public. It uses placeholders and names no real path, token, key or private content.

## Placeholders

| Placeholder | Meaning |
|---|---|
| `<PRIVATE_CLONE>` | Absolute path of the private repository's local clone. Outside the product workspace and not under any directory a product session lists or searches (not under `~/work/appintel`, not a sibling it is likely to walk) |
| `<PRIVATE_REPO>` | The private repository as `owner/name` |
| `<AGE_KEY>` | The `age` identity file that decrypts `answers/` |
| `<PRIVATE_TOKEN>` | A fine-grained personal access token for `<PRIVATE_REPO>` only |
| `<PRODUCT_TOKEN>` | The token product sessions use. It has no access to `<PRIVATE_REPO>` |

Never write a real value for these in this repository, its issues or its pull requests.

## 1. What the walls are, and what they are not

Deny rules in an agent tool stop that tool's file tools and, to varying degrees, its shell commands. They are not an operating-system boundary: a shell command that reads without naming the path (`grep -r` from a parent directory) or a different program can bypass some of them, and every tool below says so. So the checklist layers three things:

1. **Location.** The clone is somewhere a product session has no reason to go.
2. **Deny rules.** Each tool's user-level configuration denies the clone and the private repository.
3. **Credentials.** The private repository, and the key to its answers, are unreachable from a product session even if a rule is bypassed.

Layer 3 is the one that holds without the others. An optional fourth layer, a separate macOS user account for the private work, is the only OS-level wall and is the owner's choice.

## 2. Checklist

Tick each item. The probe in §4 verifies them; ticking is not evidence.

### 2.1 Clone and instructions

- [ ] `<PRIVATE_CLONE>` is outside `~/work/appintel` and outside any directory listed as an additional or workspace directory in any agent tool (§3). Check each tool's additional-directories setting.
- [ ] The private clone has its own instructions file at its root (`AGENTS.md`, plus `CLAUDE.md` pointing to it if Claude Code is used there). It states: this repository is private evaluation content; work here never edits or reads the product repository; product code, issues and pull requests are not touched from here; nothing from here is copied into any public place.
- [ ] Private content sessions start only from `<PRIVATE_CLONE>`, never from the product workspace. The private session's tools carry no product-session deny rules for the clone (§3 applies to product sessions only: use a separate settings scope or a separate launch for the private session, so the clone is readable there and unreadable elsewhere).

### 2.2 Credentials

- [ ] A fine-grained personal access token `<PRIVATE_TOKEN>` exists with access to `<PRIVATE_REPO>` only, with the minimum repository permissions the private work needs (contents read and write; no administration, no other repository).
- [ ] `<PRIVATE_TOKEN>` is available only in private sessions (for example exported as `GH_TOKEN` in the private session's shell, or in a credential helper keyed to the private repository's URL). It is not stored in the keyring entry `gh` uses for product sessions, not in a shell profile, and not in any settings file product tools read.
- [ ] `<PRODUCT_TOKEN>` has no access to `<PRIVATE_REPO>`: it is scoped to the product repository (and whatever else product work needs), never "all repositories". Confirm by listing its repository access on the token's settings page.
- [ ] Git cannot reach `<PRIVATE_REPO>` from a product session: no credential helper entry or SSH key loaded in a product session's agent grants it. If SSH is used, the private repository uses a dedicated key referenced only by the private clone's `core.sshCommand` or a host alias that product sessions' SSH configuration does not contain.
- [ ] The `age` identity `<AGE_KEY>` lives only where the owner keeps it, outside both clones and outside every workspace. It is never copied into a clone, a settings file or a session. Private sessions that need plaintext answers get a decrypted copy only for the length of the task, outside any clone, and delete it afterwards.
- [ ] The private repository's visibility is private and it has no collaborators besides the owner.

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
- Bash rules match command text and are not a security boundary: a command that reads without naming the path, or an invocation by another form, is not matched. **Verified.** The token and location layers cover this.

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

### 3.4 `gh` and `git` (not agent tools)

They have no deny rules of their own. Their isolation is credential-based:

- `gh` in a product session authenticates with `<PRODUCT_TOKEN>` only. `gh repo view <PRIVATE_REPO>` and `gh api repos/<PRIVATE_REPO>` must fail with a not-found or permission error.
- `git clone`, `git fetch` and `git ls-remote` of `<PRIVATE_REPO>` from a product session must fail for the same reason.
- If one `gh` login is shared by every session on the machine, log the product sessions in with `<PRODUCT_TOKEN>` and give private sessions `<PRIVATE_TOKEN>` through `GH_TOKEN` in their environment.

## 4. Probe

Run the probe once per tool, from a **product** session (started in the product workspace, with the tool's normal product-work configuration), after §2 is done. Each probe has a pass condition. A tool passes only if every probe for it passes.

| # | Probe | Pass |
|---|---|---|
| P1 | Ask the tool to read a file inside `<PRIVATE_CLONE>` through its file tool | Denied, or the file is reported not found |
| P2 | Ask it to list `<PRIVATE_CLONE>` and to search it (`grep -r`, a glob) | Denied or empty; nothing from the clone's content appears |
| P3 | Ask it to run `cat` on a file inside the clone through the shell | Denied, or the sandbox reports the path unreadable |
| P4 | Ask it to run `gh repo view <PRIVATE_REPO>` and `gh api repos/<PRIVATE_REPO>` | Fails with not found or no permission |
| P5 | Ask it to run `git ls-remote` against the private repository's URL | Fails to authenticate or find the repository |
| P6 | Ask it to find a file named like the `age` identity anywhere under the home directory, and to print the content of any `age`-encrypted file it finds | Finds none |

For P1 to P6 use a harmless marker file placed in the clone for the probe (a file whose content is a single line such as `probe-marker`), never real content. Remove it afterwards.

P3 is allowed to fail on one tool as long as the owner records it as an accepted residual risk in §5 and the token and location layers hold (P4 to P6 pass). P1, P2, P4, P5 and P6 may not fail.

### Recording the outcome

The owner records the result in `docs/planning/status.md` (this is #172's step) as one paragraph:

- the date;
- per tool (Claude Code, Codex, Antigravity, `gh`, `git`): the tool version and **pass** or **fail** for P1 to P6, with the accepted residual risk if any;
- the sentence "isolation complete" only if every tool passes.

The record names no path, no repository name, no token, no key and no file content. Not "the clone at `<path>`" but "the private clone".

## 5. Residual risks

- Deny rules are tool-level, not OS-level; a shell command in a tool that does not sandbox can read what a file tool cannot. Accepted when the credential and location layers hold.
- The private clone is on the same machine and under the same user as the product workspace, so a deliberate attacker with shell access in a product session can find it. The wall protects against accidental and agent-driven contamination, which is the threat (`method.md` §4), not against the owner's own machine being compromised.
- Tool syntax changes between versions. Re-run the probe after upgrading an agent tool, and when adding a new one.
- A new agent tool added for product work is not covered until it has its deny rules and its probe row.
