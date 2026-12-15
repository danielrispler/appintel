---
status: accepted
date: 2026-12-15
decided-by: the owner, while completing #172 (2026-12-15)
---

# The private evaluation dataset is kept offline and encrypted; the `age` key, not a GitHub credential, is the wall

**Amends decision 0016 §1** (isolation through separate repositories and credentials) **and decision 0009 §6** (location in a private GitHub repository). Everything else in 0016 and 0009 stands, including the guard until final scoring (0016 §2) and who works on private content (0016 §3).

## Context

#172 isolated the private repository with a fine-grained GitHub token that product sessions held, scoped away from it. Because the owner's account owns the private repository, any normal login on that account reaches it, so the token wall meant replacing the owner's normal login. That broke the owner's other projects: a fine-grained token covers one owner, and some of those projects belong to an organisation. A second free personal account would have restored the wall, but GitHub's terms allow one free personal account per person.

## Decision

1. **Offline.** The private dataset (subjects, answers, scorer, MANIFEST) lives in a local folder outside the product workspace, as a git repository **with no remote**. Its plaintext is never pushed anywhere.
2. **Encrypted at rest.** Outside a working session, the dataset exists only as an `age`-encrypted archive. A plaintext working copy exists only while the owner works on it, and only in that folder. `answers/` stays encrypted inside the dataset as before (method §4).
3. **The `age` key is the wall.** The identity is kept outside the home directory (a password manager or removable storage), or protected by a passphrase, so a product session can neither find nor use it. The archive itself may be copied anywhere for backup, including a private GitHub repository, because it is unreadable without the key.
4. **GitHub is not a wall.** The owner keeps one normal GitHub login for all projects. Product sessions may be able to reach a private repository, which therefore holds nothing but ciphertext, or is deleted.
5. **Freezing** uses a hash commitment: the archive's and the MANIFEST's sha256 are recorded in this repository's planning status (method §4), so the freeze is public and the content is not.
6. **Location and deny rules stay** (checklist §2.1, §2.3), protecting the plaintext working copy while it exists.

## Consequences

- While the plaintext working copy exists, only the location and the tool-level deny rules protect it. This is accepted for the PoC: the threat is accidental, agent-driven contamination (method §4), not a compromised machine.
- The probe's `gh` and `git` steps (P4, P5) are replaced by a decryption step: a product session cannot decrypt the archive.
- No off-machine copy of the plaintext exists, so losing the key loses the dataset. The owner keeps a key backup.
- `docs/evaluation/isolation-checklist.md` and `method.md` §4 are amended accordingly.

## Alternatives rejected

- **Fine-grained product token** (the original 0016 §1): breaks the owner's other projects.
- **A second GitHub account** owning the private repository: GitHub's terms.
- **Per-project `GH_TOKEN`** with the broad login still in the keychain: the wall would depend on every tool being handed the variable, and the broad token stays findable.
- **A separate macOS user** for product work: full isolation, but more disruption than the PoC warrants.
