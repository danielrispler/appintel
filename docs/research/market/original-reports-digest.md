# Digest of the two original research reports

Status: draft. Written 2026-12-08 from a full read of both reports in `../original-reports/`.

This is our English summary, not a source. Every claim below is a **report claim, not verified by us** unless marked otherwise. The reports are research inputs, not specifications.

## Report 01: market and strategy study (the "macro" report)

Question it answers: is there room for a "Compliance-by-Design" platform for AI-generated code, and where should it start?

Its recommendation:
- Build an agent-agnostic plug-in layer (CLI, MCP, hooks, CI), not a closed app builder.
- Three parts: pre-generation guardrails over MCP, a compliance PR gate, and a code-to-control evidence ledger that syncs to Vanta and Drata.
- First framework: the technical core of SOC 2 Type II (CC6 to CC8). First customer: B2B SaaS startups, seed to Series B, 10 to 80 people.
- GDPR is described as a "deferred legal risk" for early startups, with low urgency to pay until a customer demands a DPA.

Material that still matters to AppIntel:
- **Automation ceiling for GDPR.** Automatable: discovering trackers and SDKs, consent-gated script blocking, mapping personal-data flows in code to a draft record of processing, masking personal data in logs, routing data-subject requests. Needs a human lawyer or DPO: choosing a lawful basis and the legitimate-interest balancing test (Art. 6), international transfers and processor agreements (Art. 28), impact assessments (Art. 35 to 36), conflicting access and erasure requests (Art. 15, 17), the 72-hour breach decision (Art. 33).
- **Liability.** No tool can certify GDPR compliance. Art. 24 puts responsibility on the controller; Art. 82 gives data subjects a direct claim that a contractual liability cap does not block. The Delve affair (2026) damaged trust in "automated compliance".
- **Typical GDPR failures in AI-written apps.** Personal data in logs kept 90 to 365 days; no erasure or export flow across database, email provider, payment provider and logs; `SELECT *` responses returning full records; third-party SDKs added without consent gating, processor agreement, or an entry in the privacy policy.
- **Enforcement trend.** Active enforcement of Art. 22, Art. 25 and Art. 32 in 2025 to 2026.
- **Competitors in privacy code analysis.** Privado AI (enterprise pricing, false-positive complaints on G2), HoundDog.ai (free local deterministic scanner, not open source, 100+ data types).

## Report 02: competitive intelligence and gap analysis (the follow-up)

Question it answers: does report 01's recommendation survive a harder look at competitors and user pain?

Its verdict: no. It would not build report 01's product.
- Pre-generation guardrails, MCP-based prevention and AI PR review are crowded (Apiiro Guardian, Aikido, Semgrep Guardian, Endor AURI, GitGuardian hooks, native features in Cursor, GitHub, Lovable, Replit, Base44).
- Generic change evidence is covered by Kosli, Probo and heyGRC.
- "Independent trust layer", "MCP server" and "compliance mapping" are delivery mechanisms, not differentiation.
- "Do not choose compliance as the primary user promise." Evidence work is episodic; daily pain is noise, false positives, and authorization or business-logic failures.

Where it sees a gap: continuous verification of application-specific invariants, the chain "intent → executable invariant → adversarial test → regression check → evidence". Its top-ranked wedge is a multi-tenant authorization regression tester (8.4/10). A privacy and data-flow regression guard ranks fourth (7.5/10).

Warnings that apply directly to AppIntel:
- The wedge "must be narrow, measurable and deterministic enough to prove correctness, not an LLM that reads the repo and understands the business."
- Business context is a hard problem, not a moat. An hour of onboarding kills adoption; fully automatic inference risks false confidence.
- Apiiro's graphs and Privado's code-plus-documents analysis already approach "intent to implementation" for security and privacy.
- LLMs should generate hypotheses and extract context; pass or fail should rest on a deterministic or behavioural oracle wherever possible.
- False positives get tools disabled. Precision and time-to-first-value matter more than framework coverage.

It also proposes a benchmark method we can reuse: one small app, one seeded regression per variant, per-class precision and recall, setup time, and a head-to-head against existing tools.

## Tension with the current AppIntel brief

The brief sets a broad application-understanding engine with GDPR as the first use. Neither report recommends that:

| Topic | Report 01 | Report 02 | AppIntel brief |
|---|---|---|---|
| First framework | SOC 2 CC6 to CC8 | None; compliance is a by-product | GDPR |
| Core asset | Evidence ledger and PR gate | Executable invariant tests | Unified application model |
| Role of the LLM | Semantic check inside a PR gate | Hypotheses only; oracle decides | Investigator over deterministic facts |
| Breadth | Three components | One narrow wedge | Broad engine, narrow first pack |

This is an open planning question, tracked in the Wayfinder map, not a settled conflict.

**Correction (2026-12-10, decision 0014):** this wording is out of date. The map settled the question on 2026-12-08, when the destination was named (issue #1, Notes). The product direction is an Application Intelligence Engine with GDPR as the first requirements pack. The reports' objections are kept as risks, not reopened. The review confirmed that only this wording was stale (`../../reviews/2026-12-10-audit-assessment.md` §5).

## Claims to treat with care

- **Cursor acquired by SpaceX for $60B.** Report 01 states the price as fact; report 02 could not confirm the price in a primary source.
- **Claude Code Security launch date.** Report 01 says an enterprise beta in November 2026; report 02 says a limited research preview announced 2026-02-20.
- **heyGRC free tier.** 25 pull requests a month in report 01, 10 in report 02. Report 02 also says heyGRC is not a merge gate. Checked 2026-12-08 against heyGRC's own plugin README: 10 free private pull requests a month, and its check never blocks a merge.
- **"91% of 200 vibe-coded apps had verified vulnerabilities"** (Deng, Fan and Meng). Cited as published September 2026 with arXiv id 2606.23130. Our literature research confirmed the paper exists: first submitted 2026-06-22, with September being its fourth revision, and the 91% figure is in the abstract. Only the abstract was read; how the vulnerabilities were verified is unconfirmed (see `../academic-papers/hybrid-llm-static-analysis.md`).
- **Market-size and survey figures** in report 01 come mostly from vendor blogs and analyst summaries.
- **Report 02's scores** (overlap out of 10, weighted opportunity ranking) are its author's judgment, as it says itself. No tool was installed or run for either report.
