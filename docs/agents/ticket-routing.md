# Ticket routing: repository risk areas

`$ticket-routing` routes a ticket `strong` when it touches a risk area or leaves a design choice open. Besides the skill's defaults, these are risk areas in this repository:

- **SQLite migrations and stored record shapes** (`crates/store/migrations/`, stored fact, claim, evidence and locator types), including reading stores an earlier build wrote.
- **The export schema** and anything serialised into it.
- **Trusted configuration and approved hashes:** the data-folder configuration, approved context versions and decision records, and any setting a repository must not be able to widen.
- **Redaction:** what reaches the store, an export, a report or a prompt.
- **Output escaping:** Markdown, HTML and Mermaid in reports; control sequences in CLI output.
- **The sandbox and engine adapter:** the `sandbox-exec` profile, the pinned-tool checks and the validation of engine output.
- **The extraction fingerprint and cache keys**, where a wrong key reuses stale results.

Not a risk area on its own: complex but fully specified evaluation logic (combinators, checks), fact producers whose stored shape another ticket fixes, and content authored from public sources (catalogue entries). These route `medium`.

Models: the skill's defaults.
