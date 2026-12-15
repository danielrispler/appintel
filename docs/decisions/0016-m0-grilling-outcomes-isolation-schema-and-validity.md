---
status: accepted
date: 2026-12-11
decided-by: the owner, in the M0 grilling session of 2026-12-11 (spec #170, ticket #174)
---

# M0 outcomes: isolation through separate repositories, the public `appintel-eval/1` contract, model pins and validity reporting

The M0 grilling session (spec #170) settled how the private evaluation dataset is kept uncontaminated and how every configuration is scored. This record holds those outcomes. It **amends decisions 0009, 0012, 0013 and 0015**; each of those carries a dated note pointing here. Nothing about the private dataset's content is recorded in this repository.

## Decisions

1. **Isolation through separate repositories, access, credentials and sessions.** The private evaluation repository and its clone sit outside the product workspace. Product sessions in every agent tool are denied the clone and the repository, through each tool's user-level settings. `gh` and git reach the private repository only with a fine-grained token that product sessions do not hold. The dataset's `age` key stays with the owner. The owner's checklist and recorded probe are in `docs/evaluation/isolation-checklist.md`. Isolation completes before any private dataset work starts. Amends 0009 §6 (separation). *Amended 2026-12-15 (decision 0017): the dataset is kept offline and `age`-encrypted, the key is the wall, and GitHub credentials no longer are.*
2. **The contamination guard lasts until final scoring of the evaluation runs**, not only until the freeze. Implementers and prompt work, including M4 tuning, never see the evaluation application, its mutations, labels or answers before then. Amends 0013 and 0015 §7 ("until it is frozen").
3. **Who works on private content.** Private content work (specification, build, labels, ground truth) is done only by the owner and non-Claude tools inside the private clone. Claude Code sessions build only public tooling, and only against synthetic or development-corpus fixtures.
4. **Reference evaluator and scorer.** Both live in the private repository. They are independent of the pack, written by a different model family from the one that wrote the pack, tested on synthetic cases and on the owner-reviewed codu fixtures (#164), and never tuned to codu.
5. **`appintel-eval/1` is the public, versioned scoring contract** for configurations A, B, C and D, separate from the native `appintel-export/N`. A breaking change is a new major version. The dataset's MANIFEST pins the schema by version and hash. Amends 0009 §8 (one export schema).
6. **Model pins.** The Gemini labeller, the free-text judge, and the Claude model whose training cutoff the private application must postdate are pinned by full ID in the MANIFEST when M0's private work starts.
7. **Runs table.** Each run is recorded in the private MANIFEST's runs table, not inside the eval document. Fields: the ones `acceptance-criteria.md` already requires (dataset version, authentication path, approved-context hash, instruction-base hashes, usage, wall time), plus exact model ID, CLI name and version, effort or thinking setting, max turns, timeout, tool allowlist, frozen-prompt hash, schema version and hash, and scorer commit. A field that does not apply to a configuration (a model for B) is marked not applicable. A run whose row lacks an applicable field is left unscored. Amends 0012 (run records).
8. **No retry on schema-invalid output.** An invalid document is scored as missing for accuracy and reported as a separate validity rate per configuration and scenario. Amends 0012.
9. **$78 is a ceiling, not an authorisation.** Every paid stage still needs the owner's approval, and 0015 §5's M4 cost re-estimate is still required. The sizing rule is in `docs/evaluation/sizing-and-run-plan.md`. Amends 0012 (budget).
10. **Dataset timing.** 0015 §7 already moved the freeze from "before implementation" to "before AI-layer tuning (before M4)". The older "before implementation" wording in 0009, `method.md` §7, `acceptance-criteria.md` and `status.md` now carries a dated note.

## Alternatives considered

- Model-family separation alone (rejected: a product session could still read the private application, mutations or labels).
- Guard ending at the freeze (rejected: tuning between freeze and final scoring could still leak).
- Retry on invalid output (rejected: gives configurations unequal attempts).

## Consequences

- Records that said "before implementation", "until the freeze" or pointed to the closed #84 carry dated notes or corrected pointers (ticket #174).
- The conformance export (`appintel export --format appintel-eval/1`) blocks M4, not M0's private work.
