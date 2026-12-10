Status: draft
Date: 2026-12-10
Ticket: https://github.com/danielrispler/appintel/issues/85 (decision 0014)

# gitleaks' rules for best-effort secret redaction

Finding labels: **[V]** verified (source path, command or API call given), **[VC]** vendor claim, **[A]** assumption or inference, **[P]** proposal. Paths are relative to the gitleaks repository at the commit in section 3. Nothing was built or run except a read-only Python scan of the rules file (section 4).

## 1. Question and short answer

**Question.** Decision 0008 redacts secrets before anything leaves the machine using "gitleaks' rule set plus an entropy check" (threat model §6). The audit noted that gitleaks has no research note (`docs/reviews/2026-12-10-audit-assessment.md` §6). What exactly would we reuse, under what licence, how hard is it to run the rules from Rust, and what are the limits?

**Short answer.**
- **Licence:** gitleaks is MIT. Vendoring its rules file with the copyright notice is allowed. [V]
- **Regex syntax is not the problem.** The 222 rules in `config/gitleaks.toml` are Go RE2 syntax. A static scan found no lookarounds, backreferences or `\Q…\E`. The constructs that do appear (`(?P<name>…)`, `(?s:…)`, `(?i)`, `\z`, `[[:alpha:]]`) exist in Rust's `regex` crate. [V for the scan; A for Rust compatibility, not compiled]
- **The work is the TOML semantics.** A matcher must reproduce: keyword prefiltering, the secret-group choice, Shannon entropy thresholds, global and per-rule allowlists (with `regexTarget`, `condition` and stopwords), path rules, and recursive decoding. These are about 300 lines of Go in `detect/detect.go` and `config/allowlist.go`. [V]
- **Recommendation:** vendor `config/gitleaks.toml` at a pinned release with attribution, and reimplement the matcher in Rust. Use gitleaks' own per-rule true and false positive examples as a conformance suite. Do not honour gitleaks' repository-controlled suppressions (`gitleaks:allow`, `.gitleaksignore`). [P]

## 2. Alternatives

| Option | Licence and state | Verdict |
|---|---|---|
| **Vendor gitleaks' rules file, own Rust matcher** | MIT; active (last push 2026-12-09) [V, GitHub API] | **Recommended.** No new runtime; the rules stay maintained upstream |
| Run the gitleaks binary as a child process | MIT; Go binary | Rejected: one more pinned binary for a text filter, and its output (the secret itself in `Secret`/`Match`) would have to be handled carefully [A] |
| Nosey Parker (Rust) | Apache-2.0; **archived** [V, GitHub API: `archived: true`] | Rejected: archived; its engine depends on Hyperscan/Vectorscan [A, from memory, not re-read] |
| ripsecrets (Rust) | MIT; last release v0.1.11, 2025-05-27 [V, GitHub API] | Possible fallback; a much smaller pattern set than gitleaks [A, not read] |
| TruffleHog | AGPL-3.0 [V, GitHub API] | Rejected: copyleft, and its strength is live verification, which sends secrets to providers |
| detect-secrets (Yelp) | Apache-2.0; Python [V, GitHub API] | Rejected: adds a Python runtime (the same reason as Presidio in decision 0008) |

## 3. Repository examined

| Repository | Commit | Version and date | Licence |
|---|---|---|---|
| gitleaks/gitleaks | `83d9cd684c87d95d656c1458ef04895a7f1cbd8e` | tag v8.30.1, latest release, published 2026-03-21 [V, `gh api repos/gitleaks/gitleaks/releases/latest`] | MIT, `LICENSE` ("Copyright (c) 2019 Zachary Rice") [V] |

The default branch head on 2026-12-10 was `5f6ec56` (2026-10-23); its diff from v8.30.1 touches ten files (CI workflows, release configuration, `README.md`, `SECURITY.md`, `go.mod`, `go.sum`), none of the rule files or detection code read here [V, `git diff --name-only`]. Shallow-cloned read-only into the scratchpad.

## 4. Implementation details

**The rules file** (`config/gitleaks.toml`, 3,209 lines, auto-generated from `cmd/generate/config/`). Counts from a Python `tomllib` scan [V]:
- 222 rules; 221 have a `regex`, 1 is path-only (`pkcs12-file`), 5 have a `path`;
- 221 have `keywords`; 130 have an `entropy` threshold (1 to 4.5); 1 sets `secretGroup` (`sonar-api-token`, group 2); 9 have rule allowlists;
- a global allowlist: 25 path patterns (images, fonts, lock files, `node_modules`, vendored Go modules and others), 13 regexes, 2 stopwords;
- 306 patterns in total (rule regexes, path patterns and allowlist regexes).

**Regex features in those 306 patterns** [V, scan]: lookarounds 0, backreferences 0, `\Q` 0, atomic groups 0, `\p{…}` 0; `(?P<…>` 1, `(?s:` 2, `(?i)` or `(?i:` 157, `\z` 5, POSIX classes `[[:…:]]` 1. Go's `regexp` package cannot compile lookarounds or backreferences, so their absence holds by construction for any future version too [V, Go RE2 syntax; `regexp/regexp.go` wraps the standard library, or go-re2 under a build tag].

**Matching semantics** (`detect/detect.go`, `config/allowlist.go`) [V]:
1. **Global path allowlist first:** a file whose path matches is skipped entirely (`detect.go:302`).
2. **Keyword prefilter:** the content is lower-cased and scanned once with Aho-Corasick for every rule's keywords; a rule runs only if one of its keywords occurs (`detect.go:319-345`).
3. **Per-rule path filter:** a rule with `path` and `regex` runs only on matching paths; a path-only rule reports the file itself (`detect.go:393-423`).
4. **Secret extraction:** the whole match, unless the regex has capture groups. Then the group named by `secretGroup`, or else the **first non-empty group** (`detect.go:521-540`).
5. **Entropy:** Shannon entropy of the secret; a finding is dropped if entropy ≤ the rule's threshold (`detect.go:542-554`). The implementation counts runes but divides by the byte length (`detect/utils.go:117-134`), which a reimplementation must copy to match on non-ASCII text.
6. **Allowlists, global then per rule:** each checks commits, paths, regexes and stopwords. `regexTarget` picks what the regexes test: the secret (default), the `match` or the `line`. `condition` is OR by default or AND. Stopwords are matched as lower-cased substrings of the secret (`detect.go:823-890`, `allowlist.go:161-175`).
7. **Decoding:** after each pass the content is decoded (base64, hex, percent, Unicode escapes; `detect/codec/`) and scanned again, up to `--max-decode-depth`, default 5 (`cmd/root.go:91`).
8. **Inline suppression:** a line containing `gitleaks:allow` is skipped (`detect.go:510`), and `.gitleaksignore` lists fingerprints to ignore (`detect.go:153`).

**Rust differences to handle** [A, from the `regex` crate's documented syntax; not tested]: Go's `\d`, `\w`, `\s` and `\b` are ASCII, while the `regex` crate's are Unicode by default. Compiling the patterns with Unicode classes off (`(?-u)` where valid, or `regex::bytes`) keeps the semantics. 70 patterns use `\b`, 126 `\w`, 14 `\d` and 163 `\s` [V, scan].

## 5. Reusable parts

- **`config/gitleaks.toml`:** vendored unmodified at the pinned release, with the MIT notice. [P]
- **Test vectors:** 130 of the 132 rule generators in `cmd/generate/config/rules/` call `utils.Validate` with true and false positive examples (`cmd/generate/config/utils/validate.go:16`). They can become a conformance suite for the Rust matcher. Some examples are generated at run time by helper functions, not literal strings. [V for the count; A that extraction is simple]
- **Not reused:** the Go code itself, the inline `gitleaks:allow` signature and `.gitleaksignore`. Both suppressions are controlled by the repository, which is untrusted (threat model §1), so a redactor must ignore them. [P]

## 6. Licence

MIT (`LICENSE`) [V]. Vendoring the rules file needs the copyright and permission notice kept with it. The rule generators are under the same licence. Not legal advice. [A]

## 7. Limits and risks

- **Redaction will miss secrets.** The rules target known providers; `generic-api-key` (entropy 3.5, ten keywords) is the only broad rule. This is already an accepted risk: egress scope and excluded file classes are the primary control (threat model §11). [V for the rule; the rest decided]
- **The global path allowlist was tuned for a scanner, not a redactor.** It skips lock files, `node_modules`, vendored modules and some minified libraries. For redaction this is mostly harmless, because AppIntel never sends those files, but the redactor should apply the content rules to anything it does send, whatever the path allowlist says. [P]
- **Stopwords hide real tokens.** `generic-api-key`'s stopwords are matched as substrings of the secret, so `?token=CANARY-URL-TOKEN-0d4e` is allowed through because it contains `token` and `url-` [V, #125 security 5 canary]. A redactor cannot rely on the generic rule for tokens in URLs. [V]
- **Semantic drift.** A reimplementation can diverge from gitleaks on edge cases (decoding, overlaps, allowlist order). The conformance suite measures this; exact parity is not required for a best-effort control. [A]
- **Regex cost.** The `regex` crate guarantees linear-time matching, so a hostile file cannot cause catastrophic backtracking. Large files still cost time; the per-file size limits apply. [A, crate documentation]
- **Upstream changes.** Rules change between releases; updating is a deliberate re-vendoring with the conformance suite re-run. [P]

## 8. Evidence links

- https://github.com/gitleaks/gitleaks at `83d9cd6` (v8.30.1): `LICENSE`, `config/gitleaks.toml`, `config/allowlist.go`, `config/config.go`, `detect/detect.go`, `detect/utils.go`, `detect/codec/`, `regexp/`, `cmd/root.go`, `cmd/generate/config/`
- GitHub API, 2026-12-10: `repos/gitleaks/gitleaks` (MIT, not archived), `repos/praetorian-inc/noseyparker` (Apache-2.0, archived), `repos/sirwart/ripsecrets` (MIT), `repos/trufflesecurity/trufflehog` (AGPL-3.0), `repos/Yelp/detect-secrets` (Apache-2.0)
- Threat model §6 and §11: `docs/architecture/threat-model.md`; decision 0008 point 6

## 9. Recommendation

[P] Vendor `config/gitleaks.toml` from v8.30.1 (`83d9cd6`) with its MIT notice. Implement in Rust the eight semantic steps of section 4, with steps 1 and 8 changed as section 5 and 7 say, Unicode classes off, and entropy computed as gitleaks does. Build the conformance suite from the generators' examples. Keep the small personal-value regex set (email, phone, IBAN, card numbers with Luhn) separate, as decision 0008 already says.

## 10. Remaining uncertainty

1. **Rust compatibility is from a feature scan, not a compile.** The first implementation step compiles all 306 patterns with the `regex` crate and runs the conformance suite. **Partly resolved in #125 (2026-12-10):** the 221 content rules and 49 allowlist regexes compile with `regex` 1.13.2 (ASCII classes) once a `{` that starts no repetition is escaped, which RE2 reads as a literal and four allowlist patterns contain [V, `appintel-redact` builds them in every analysis test]. Path patterns were not compiled, since the redactor applies no path allowlist. The conformance suite is still not built.
2. **Decoding depth for redaction.** Default 5 passes may be more than a redactor needs; measure the cost on the development corpus.
3. **How many generator examples are literal** and how easily they can be extracted was not counted.
4. **ripsecrets** was not read beyond its licence and release date.
