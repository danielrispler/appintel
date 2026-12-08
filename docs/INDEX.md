# AppIntel documentation index

Read this first, then open only the documents your task needs. Keep entries to one row each.

Status values: draft, proposed, accepted, superseded, archived.

## Planning (canonical records)

The Wayfinder map and its tickets are the canonical planning records. This index points at them and does not restate them.

| Document | Contents | Read when | Status |
|---|---|---|---|
| [planning/status.md](planning/status.md) | Current phase, what the last session did, what the next session should do | Start of every session | draft |
| [Wayfinder map (issue #1)](https://github.com/danielrispler/appintel/issues/1) | Destination, standing notes, decisions so far, what is not yet specified, what is out of scope. Its sub-issues are the tickets; open, unblocked, unassigned ones are takeable | Start of every planning session | accepted |

## Research

| Document | Contents | Read when | Status |
|---|---|---|---|
| [research/market/original-reports-digest.md](research/market/original-reports-digest.md) | English digest of both original reports, their conflict with the current brief, and claims to treat with care | Before citing either report, or when scoping the product | draft |
| [research/original-reports/](research/original-reports/README.md) | The two original Hebrew reports, unmodified, with checksums | Only to check a specific claim from the digest | archived |

## Agent configuration

Read by the engineering skills (`wayfinder`, `to-tickets`, `to-spec`, `triage`, `domain-modeling`, `ship-it` and others).

| Document | Contents | Read when | Status |
|---|---|---|---|
| [agents/issue-tracker.md](agents/issue-tracker.md) | GitHub Issues as the tracker: `gh` commands, and how the Wayfinder map and tickets are stored | Before creating, reading or closing an issue or ticket | accepted |
| [agents/triage-labels.md](agents/triage-labels.md) | The five triage roles and their label strings | When a skill applies a triage label | accepted |
| [agents/domain.md](agents/domain.md) | Where the glossary and ADRs live, and how skills must use them | Before exploring the domain or proposing a design change | accepted |
| [agents/ship.md](agents/ship.md) | How a pull request is merged: no checks, squash, steps after the merge | Before merging a pull request | accepted |

## Not yet written

`product/`, `research/competitors/`, `research/open-source/`, `research/academic-papers/`, `research/technical/`, `architecture/`, `knowledge/`, `decisions/`, `evaluation/`, `prototypes/`. Create each folder with its first document, and add a row here in the same change.
