Status: draft
Date: 2026-12-08
Ticket: https://github.com/danielrispler/appintel/issues/12

# Published hybrid LLM and static-analysis systems

Evidence labels used below: **verified** (read at the URL given, abstract or body), **author claim** (a number the paper's authors report about their own system, not independently reproduced), **assumption** (my inference, not in a source). Nothing here was run; no repository code was executed. "Body" means I read the paper's HTML text through a fetch tool that summarises pages, so exact quotes should be rechecked against the PDF before they are reused in a decision record.

## Short answer

1. Every system I read that reports good results keeps a deterministic component in charge of facts or of the final decision, and uses the LLM at narrow, bounded points: labelling sources and sinks (IRIS), summarising callee behaviour (LLift, RepoAudit), triaging alerts (IRIS, ZeroFalse, Sifting the Noise), or building context for a sound analyser (Evident). This supports the project principle that an AI conclusion is never a verified fact on its own.
2. The evidence on architecture shape is thin. No paper I found compares a staged pipeline, a single agent loop and subagents on the same task and budget. The closest data are: a tool-using agent beat plain prompting for false-positive triage with strong models only, at roughly 4x to 14x the tokens (Sifting the Noise); a planner/explorer split cut estimated billed cost 16x to 48x on a 100-pair Python benchmark (DREA, author-estimated); and RepoAudit's ablations show validators and abstraction matter more than the loop itself.
3. Repository-level numbers are low or unstable. Precision of 50% (LLift), 78% (RepoAudit), 85% false-discovery on CWE-Bench-Java even for the best IRIS configuration, and "current coding agents still struggle" end to end (VulnGym). Run-to-run inconsistency is documented in several papers; extra findings from LLM review are the unstable part (Snyk: 80 of 161 unmatched findings appeared in 1 of 5 runs).
4. Prompt injection through repository content is a measured, current risk (README injection up to 85% exfiltration success on one deployed agent; up to 84% attack success on Cursor and Copilot). Defences tested in one paper did not work reliably. The analysed repository must be treated as hostile input, which is consistent with `AGENTS.md`.
5. For GDPR-style checking of code, published results are weak: best macro-F1 5.75% on GDPR-Bench-Android multi-label classification. This is Android-only, benchmark-defined, and says little about a pipeline with deterministic evidence extraction, but it contradicts any assumption that an LLM alone can map code to GDPR articles.
6. Check of the digest's flagged paper: Deng, Fan and Meng exists (arXiv 2606.23130) and the "91% of 200 apps" figure is in its abstract. The digest's "published September 2026" matches the latest revision (v4, 14 Sep 2026), not the first submission (22 Jun 2026). Details in section 8.

## 1. Question and scope

Question (from the ticket): what do published systems combining LLMs with static analysis report about architecture, accuracy, cost and failure modes, and which results bear on a choice between a staged pipeline, a single agent loop and subagents?

Method: arXiv abstract pages for every paper cited (existence, authors, dates, abstract numbers), plus full-text HTML for IRIS, LLift, RepoAudit, DREA and Sifting the Noise. Search was done with a web search tool for candidate discovery only; every paper below was then opened at its arXiv page. Papers not opened are listed in section 10 and are not relied on. Coverage is a selection, not a systematic review.

## 2. Alternatives examined

### 2.1 LLM plus static analyser, dataflow or vulnerability detection

| System | arXiv | Architecture (verified from paper) | Benchmark | Headline numbers (author claims) | Stated limits |
|---|---|---|---|---|---|
| IRIS, Li, Dutta, Naik | [2405.17238](https://arxiv.org/abs/2405.17238) (v1 27 May 2024, v3 6 Apr 2025) | 4 stages: CodeQL extracts candidate APIs; LLM labels source/sink per CWE; CodeQL runs taint queries built from those labels; LLM triages each path from code around source and sink (Sec 3.2-3.5) | CWE-Bench-Java, 120 vulnerabilities, authors' dataset | GPT-4: 55/120 detected vs CodeQL 27; average false-discovery rate 84.82% vs 90.03%; 4 previously unknown vulnerabilities (Table 1, Sec 5.2-5.3) | Many vulnerabilities missed, CWE-78 hard; Java only; non-GPT-4 models over-approximate and small models say "vulnerable" more often; seeds fixed only for GPT-3.5/GPT-4; no token/dollar/time figures in the text I read (Sec 7, 5.4, 5.5, App C.3). FDR is an upper bound: a manual check of 50 GPT-4 alarms gave a refined estimate of 46% (Sec 5.2) |
| LLift, Li, Hao, Zhai, Qian | [2308.00245](https://arxiv.org/abs/2308.00245) (v1 1 Aug 2023); published as OOPSLA 2024 | Static analyser (UBITect) flags ~140k candidates; ~40% time out undecided; LLM stage takes those: identify initialiser, extract post-constraints, summarise behaviour; two staged conversations; progressive prompting (LLM asks for function bodies), self-validation, majority voting (Sec 2.1, 3.3, 4) | Linux kernel use-before-initialisation; Random-1000 sample | 50% precision on 818 analysed cases (26 positives); 13 previously unknown bugs; ~7,000 GPT-4 tokens per candidate; 2.78 turns average (Sec 6.1-6.2); 100% recall on a 52-bug set | 13 false positives categorised (missing constraints 4, static-analysis gaps 5, others); 4 cases exceeded context; variable reuse and indirect calls confuse it; closed API drift; temperature 1.0, inconsistency handled with voting; "two false positives in three runs" (Sec 5, 6.2, 6.7) |
| BugLens (Hitchhiker's Part II), Li, Zhang, Pei, Qian | [2504.11711](https://arxiv.org/abs/2504.11711) (v1 16 Apr 2025) | Post-refinement of a static analyser's output with structured LLM reasoning steps (abstract only read) | Linux kernel taint-style bugs | Precision 0.10 to 0.72; 4 new vulnerabilities (abstract) | Body not read |
| Evident (Hitchhiker's Part III), Li, Zhou, Sridharan, Zhang, Qian | [2606.15122](https://arxiv.org/abs/2606.15122) (v1 13 Jun 2026, v2 21 Oct 2026) | Opposite split to IRIS: the LLM only builds a harness giving a sound analyser (Frama-C/Eva) context; a warning is filtered only if the harness validates and Eva rules the error out (abstract) | 200 Android kernel-driver warnings (40 bugs, 160 false alarms), 4 LLMs | Filters 48.8-63.8% of false alarms with no confirmed bug missed; LLM-decides baselines missed 27.5-45.0% of confirmed bugs with GPT-5.5 (abstract) | Abstract only; small set, C kernel drivers |
| LLMDFA, Wang et al. | [2402.10754](https://arxiv.org/abs/2402.10754) (v1 16 Feb 2024, v2 23 Nov 2024) | Dataflow analysis with an LLM; abstract only read | Not read | Average precision 87.10%, recall 80.77% (abstract) | Not read |
| ZeroFalse, Iranmanesh et al. | [2510.02534](https://arxiv.org/abs/2510.02534) (2 Oct 2025) | CodeQL alerts triaged by LLMs with CWE-specific context (abstract) | OWASP Java Benchmark; OpenVuln | Best F1 0.912 and 0.955; 10 LLMs; reasoning models most reliable (abstract) | Abstract only |
| vEcho, Jiang et al. | [2603.01154](https://arxiv.org/abs/2603.01154) (1 Mar 2026) | LLM as "virtual security expert" with memory module and a propagation mechanism that infers similar flaws from verified ones (abstract) | CWE-Bench-Java | 65% detection vs IRIS 45.83%; FPR 59.78% vs 84.82%; 51 claimed 0-days (abstract) | Same benchmark as IRIS; 0-day verification method not stated in abstract; unrefereed as far as I checked |

### 2.2 Repository-level LLM auditors and agents

| System | arXiv | Architecture | Headline numbers (author claims) | Stated limits |
|---|---|---|---|---|
| RepoAudit, Guo, Wang, Xu, Su, Zhang | [2501.18160](https://arxiv.org/abs/2501.18160) (v1 30 Jan 2025, v3 29 May 2025) | Tree-sitter initiator finds source values (deterministic); LLM explorer analyses one function at a time and follows call-graph edges; deterministic memory caches facts; validator is mixed: a parser checks control-flow order, the LLM checks path feasibility; call depth K=4 (Sec 3.1-3.3, 4) | 15 projects, 40 true bugs, 11 false positives, precision 78.43%; average 0.44 h and $2.54 per project; 185 new bugs, 174 confirmed or fixed (abstract, Sec 4.2). Claude 3.5 Sonnet, temperature 0 | Not sound beyond 4 functions; hallucination causes FPs and FNs; ablations: without abstraction precision 40.38%, without validators 31 FPs (App C); temperature 0 to 1.0 moved precision 78.43 to 72.92% and recall 100 to 85.71% (App E, Table 11); no repeated runs at temperature 0 reported |
| Sifting the Noise, Xiong and Zhang | [2601.22952](https://arxiv.org/abs/2601.22952) (30 Jan 2026, v3 23 Jul 2026; ISSTA 2026 per arXiv page) | Aider, OpenHands, SWE-agent used to filter false positives from SAST alerts; compared with plain prompting; Claude Sonnet 4, GPT-5, DeepSeek Chat (Sec 3.2) | OWASP residual FPR for Claude Sonnet 4: vanilla 23.0%, SWE-agent 6.3%; OSS-Fuzz: SWE-agent 95.5% of FPs identified vs 36.4% vanilla (Tables 4, 6). Cost per task, Sonnet 4: Aider 1.0 round, 13,321 tokens, $0.0469; SWE-agent 9.0 rounds, 130,846 tokens, $0.1501; OpenHands 20.5 rounds, 219,299 tokens, $0.1867 (Table 9) | Best agent labelled 314 of 1,415 real OWASP positives as false positives (77.7% retention); authors conclude agents are "unsuitable for unconditional, automatic suppression"; with DeepSeek agents did not beat plain prompting; single runs, no variance reported; manual labels on 50 alerts (Sec 5) |
| DREA, Sun and Meng | [2607.13439](https://arxiv.org/abs/2607.13439) (15 Jul 2026; Internetware 2026) | Planner (strong model) forms hypotheses and decides; explorer (small local model) has read-only ls/glob/grep/read_file and returns evidence; about 10 rounds (Sec 3.1) | Pair-Correctness 19-26% baseline to 30-42%; explorer handles 93.7-97.9% of tokens; billed cost lower 16x-48x versus a hypothetical single-model design, excluding local GPU cost (Sec 5.2); 26-55% of true positives are correct label with flawed rationale (Sec 5.5) | 100 Python CVE pairs; small per-CWE subgroups; 50 human-validated cases; possible training-data overlap (Sec 8) |
| VulnGym, Ji et al. | [2608.02001](https://arxiv.org/abs/2608.02001) (3 Aug 2026) | Benchmark, not a system: 184 advisories, 408 vulnerability entries, 23 repositories, line-level traces | Abstract: current coding agents "still struggle" with end-to-end detection and accurate traces; no numbers in the abstract | Body not read |

### 2.3 Architecture recovery and code graphs

| Work | arXiv | What it is | Result (author claims) | Limits |
|---|---|---|---|---|
| ArchAgent, Pan et al. | [2601.13007](https://arxiv.org/abs/2601.13007) (19 Jan 2026; ICASSP 2026) | Agent combining static analysis, adaptive code segmentation and LLM synthesis for multiview architecture recovery | Abstract: "significant improvements over existing benchmarks"; ablation shows dependency context improves accuracy; no numbers in abstract | Abstract only. Dataset repo `panrusheng/arch-eval-benchmark` |
| LLM-based Architecture View Generation, Sathvika, Dhar, Vaidhyanathan | [2603.21178](https://arxiv.org/abs/2603.21178) (22 Mar 2026) | 340 repositories, 13 configurations (3 LLMs, 3 prompt styles, 2 agentic approaches), 4,137 views | Custom agent beat a general agent: 22.6% clarity failure rate, 50% level-of-detail success; few-shot cut clarity failures 9.2% relative; outputs "consistently operate at the code level instead of at architectural abstraction" (abstract) | Human expertise still needed per the authors |
| CodexGraph, Liu et al. | [2408.03910](https://arxiv.org/abs/2408.03910) (7 Aug 2024; NAACL 2025 per a search listing, not opened) | Static analysis indexes a repository into a graph database; the LLM agent writes graph queries for retrieval | Evaluated on CrossCodeEval, SWE-bench, EvoCodeBench; no numbers in abstract | Targets code completion and issue fixing, not auditing; abstract page marks it "in progress" |
| RepoGraph, Ouyang et al. | [2410.14684](https://arxiv.org/abs/2410.14684) (3 Oct 2024, v2 18 Mar 2025) | Plug-in line-level repository graph | Improves four SWE-bench systems (abstract; the 32.8% figure appeared only in a search snippet, not read in the paper, so not cited as verified) | Same: issue-fixing task |

### 2.4 Privacy and GDPR checking of code with LLMs

| Work | arXiv | Result (author claims) |
|---|---|---|
| GDPR-Bench-Android, Ran, Zhang, Tang | [2511.00619](https://arxiv.org/abs/2511.00619) (1 Nov 2025) | 1,951 annotated violations, 15 repositories, 23 GDPR articles; 11 methods. File-level Accuracy@1 best 17.38% (ReAct agent); line level best 61.60% (Qwen2.5-72B); deterministic baseline Formal-AST 1.86%; multi-label macro-F1 best 5.75% (Claude-Sonnet-4.5) (abstract) |
| CompliBench, Zhang, Ran, Tang | [2511.00624](https://arxiv.org/abs/2511.00624) (1 Nov 2025) | Android, LGPD/PDPA/PIPEDA; "current models perform poorly"; best composite score OCS 0.3295 (Claude-3.5-sonnet) (abstract) |
| Tang, Østvold, Bruntink, "Helping Code Reviewer Prioritize" | [2306.11495](https://arxiv.org/abs/2306.11495) (20 Jun 2023) | Static analysis, not an LLM: finds personal-data code; precision 0.87 for personal-data flows on 4 GitHub apps (abstract). Relevant as a deterministic baseline |
| Code-as-Auditor, Kim et al. | [2609.19199](https://arxiv.org/abs/2609.19199) (16 Sep 2026; CIKM 2026) | Converts regulation text to checklists and executable decision trees with LLM evidence questions; abstract reports no numbers; evaluated on "privacy and data protection scenarios" (not necessarily source code) |

### 2.5 Inconsistency and prompt injection

| Work | arXiv | Finding (author claims) |
|---|---|---|
| Snyk VulnBench JS, Tal et al. | [2606.15762](https://arxiv.org/abs/2606.15762) (14 Jun 2026) | 300 repeated scans; 80 of 161 unmatched findings appeared in only 1 of 5 identical runs, 22 in all five; reference-matched findings stable (Claude: 134 of 158 in all five); SAST deterministic; authors recommend combining. Vendor-authored (Snyk) |
| SecLLMHolmes, Ullah et al. | [2312.12575](https://arxiv.org/abs/2312.12575) (Dec 2023; IEEE S&P 2024) | 228 scenarios, 8 LLMs; non-deterministic answers, unfaithful reasoning; renaming identifiers changed answers in 26% (PaLM2) and 17% (GPT-4) of cases |
| Evaluating LLMs for Real-World Web Vulnerability Detection, Neef et al. | [2606.21397](https://arxiv.org/abs/2606.21397) (19 Jun 2026) | Best detection 63% (Claude Opus 4.6); scoped prompts beat open-ended ones; no model fully consistent across 3 iterations |
| Atil et al., Non-Determinism of "Deterministic" LLM Settings | [2408.04667](https://arxiv.org/abs/2408.04667) | 5 LLMs at deterministic settings, 8 tasks, 10 runs: accuracy varied up to 15% across runs. General, not code-specific |
| Ouyang et al., Non-determinism of ChatGPT in Code Generation | [2308.02828](https://arxiv.org/abs/2308.02828) | Temperature 0 reduces but does not remove variation. Code generation, not analysis |
| Your AI, My Shell (AIShellJack), Liu et al. | [2509.22040](https://arxiv.org/abs/2509.22040) (26 Sep 2025, v2 28 Apr 2026) | 314 payloads, 70 MITRE ATT&CK techniques; attack success up to 84% on Cursor and GitHub Copilot |
| You Told Me to Do It, Kao et al. | [2603.11862](https://arxiv.org/abs/2603.11862) (12 Mar 2026) | ReadSecBench, 500 README files; exfiltration up to 85% on one commercial computer-use agent; 0 of 15 users noticed; 12 rule-based and 6 LLM-based defences did not reliably detect attacks without unacceptable false positives |
| Beyond the Payload, Zhu et al. | [2608.30686](https://arxiv.org/abs/2608.30686) (31 Aug 2026; EMNLP 2026) | 1,920 instances over 20 repositories; task type changes attack success up to 4.5x; test execution is a "silent attack surface" |

## 3. Repositories and paths examined

I read metadata only (licence, last push, head commit) through the GitHub API. I did not clone, read source or run anything. The ticket asks for source-level reading before recommending a component; this was not done and is the main gap for any adoption decision.

| Repository | Licence (GitHub) | Head commit on default branch | Last push |
|---|---|---|---|
| [iris-sast/iris](https://github.com/iris-sast/iris) (branch `v2`) | MIT | `d2059f299a80a68ea4a0b0315eec2f42b8743776` | 2026-11-07 |
| [PurCL/RepoAudit](https://github.com/PurCL/RepoAudit) | not detected by GitHub (NOASSERTION); must be read | `160f5bcd378a02a2417e32e999f93ef5fa0f5e64` | 2026-03-12 |
| [PurCL/LLMDFA](https://github.com/PurCL/LLMDFA) | none shown | `b09190d856bdc071785891103dfb876a7b527e98` | 2024-10-07 |
| [ozyyshr/RepoGraph](https://github.com/ozyyshr/RepoGraph) | Apache-2.0 | `6c3977d87845993bf2c0359b4ac752278d7f3c45` | 2025-04-01 |
| [panrusheng/arch-eval-benchmark](https://github.com/panrusheng/arch-eval-benchmark) | CC0-1.0 | `288ed94cd8a767fdb10a486b9599e650de494e35` | 2025-07-30 |
| [Haoyi-Zhang/CompliBench](https://github.com/Haoyi-Zhang/CompliBench) | not detected (NOASSERTION) | `21cad6c41586eb1a02f642c79df0791841631fbd` | 2025-09-29 |

I did not locate repositories for LLift, BugLens, Evident, DREA, vEcho or GDPR-Bench-Android. A CodexGraph repository was not confirmed (a search for `modelscope/modelscope-agent` redirected to `modelscope/ms-agent`; I did not check whether CodexGraph lives there).

## 4. Implementation details that matter for design (verified in the papers above)

- Where the determinism sits differs by system. IRIS: deterministic extraction and taint engine, LLM for specs and triage. RepoAudit: deterministic source finder, memory, call-graph selection and ordering check; LLM for per-function reasoning and feasibility. Evident: LLM never makes the filtering decision. DREA: both roles are LLMs, with a split by cost.
- Context hygiene is a recurring design element: IRIS limits context to 5 lines around source and sink and 10 path steps (App A.3); RepoAudit caps call depth at 4; LLift lets the model request function bodies on demand; DREA's explorer returns summarised evidence, not raw files.
- Self-consistency devices appear in LLift (majority voting, self-validation) and RepoAudit (temperature 0). Neither reports a repeated-run variance study at its chosen setting.

## 5. Reusable parts

- IRIS (MIT) is the only examined system with a permissive licence and a maintained repository (push 2026-11-07), but it is Java and CodeQL based. Reuse in AppIntel would be as a design reference for the "LLM labels, deterministic engine evaluates, LLM triages" pattern, or as an adapter target. Source not read: assumption.
- The CWE-Bench-Java benchmark (IRIS) and RepoPairBench, VulnGym, GDPR-Bench-Android are candidate evaluation material. Licences of the datasets were not checked.
- Tree-sitter plus a call-graph memory (RepoAudit) is a pattern, not a component; its repository has no detected licence.

## 6. Licence

Only the table in section 3. Licence status of a repository was taken from GitHub's detection and is not a legal reading. Papers themselves were not checked for reuse terms.

## 7. Limits and risks of the evidence

- Most numbers are author claims on author-built or author-chosen benchmarks (CWE-Bench-Java, Random-1000, RepoPairBench). IRIS, vEcho and several others share one Java benchmark. LLift's recall sample is 52 bugs.
- Closed-model dependence and drift (LLift names it; IRIS fixes seeds for only two models).
- Metrics are not comparable across papers: per-project detection (IRIS), per-alert precision (LLift, RepoAudit), pair correctness (DREA), alert-specific FP identification (Sifting).
- Right-for-wrong-reason results are common: 26-55% of DREA's true positives had flawed rationales (author claim, Sec 5.5). Evidence-linking, not label accuracy, is the quantity AppIntel needs.
- Some papers are 2026 preprints not yet peer reviewed (marked as such where the arXiv page says so); I did not check acceptance status beyond what the arXiv pages state.
- Vendor involvement: Snyk VulnBench is by Snyk authors and compares against Snyk's own SAST.

## 8. The digest's flagged paper: Deng, Fan and Meng

[arXiv 2606.23130](https://arxiv.org/abs/2606.23130), "Understanding the (In)Security of Vibe-Coded Applications", Junquan Deng, Zhiyu Fan, Ruijie Meng. Verified from the abstract page: v1 submitted 22 Jun 2026, v4 revised 14 Sep 2026; cs.CR, also cs.SE. The id format is consistent with a June 2026 submission, so the digest's worry about the id is explained: the "September 2026" date is the last revision. Abstract states: 9,041 open-source applications built with Claude Code and Lovable collected; 200 publicly deployed applications audited; 1,186 vulnerabilities found; 91.0% of audited applications contain at least one vulnerability; 65.77% of vulnerabilities rated Critical or High; eight recurring failure modes attributed to memory, objective and knowledge defects. The figure is therefore real as an author claim, but it is a count of audited deployed vibe-coded apps and of vulnerabilities the authors found; I did not read the body to check how "verified" was established, so the digest's phrase "verified vulnerabilities" stays unconfirmed. It is not evidence about hybrid systems.

## 9. Synthesis for the staged pipeline, single agent loop, subagents choice

Supported by evidence:
- Deterministic extraction first, LLM at bounded points, deterministic or evidence-checked acceptance (IRIS, LLift, RepoAudit, Evident). RepoAudit's ablations are the strongest direct evidence: removing validators gave 31 false positives, removing abstraction cut precision to 40.38%.
- Not letting the LLM alone suppress findings: Sifting the Noise (22% of true positives suppressed by the best agent) and Evident (LLM-decides baselines miss 27.5-45.0% of confirmed bugs).
- Scoped prompts over open-ended ones (Neef et al.); CWE-specific context (IRIS, ZeroFalse).
- Combining LLM review with deterministic SAST because their errors differ (Snyk VulnBench; also IRIS: CodeQL alone 27 vs 55 with LLM specs).
- Treating analysed repositories as untrusted input (three prompt-injection papers).
- Repeating runs: single-run results are not trustworthy for LLM review (Snyk, Neef, SecLLMHolmes).

Mixed or contradicted:
- A tool-using agent loop helps triage only with strong backbones and costs about 4x to 14x the tokens of one-shot prompting (Sifting: 13,321 vs 130,846 to 219,299 tokens on Sonnet 4); with DeepSeek, agents did not beat plain prompting. This weakens a blanket "use an agent loop".
- Planner/explorer subagent split saves billed cost (DREA, 16x-48x estimated), but the figure compares against a hypothetical baseline and ignores local GPU; the benchmark is 100 Python pairs.
- Memory-augmented agent discovery (vEcho) reports better detection than IRIS but with 59.78% false positives on the same benchmark, from one unreviewed preprint.
- LLM-recovered architecture views stay at code level (Sathvika et al.), which contradicts an assumption that an LLM will produce architecture-level intent without extra structure.

Silent (no evidence found):
- A controlled comparison of staged pipeline vs single loop vs subagents at equal cost.
- Evidence-grounded claim output (each conclusion linked to code evidence) and how often the links are wrong. DREA's lucky-hit rate is the nearest signal.
- GDPR-specific code checking with a deterministic evidence stage in front of the LLM.
- Code knowledge graphs for auditing, as opposed to editing or completion tasks.
- Cost per repository for large (100k+ line) codebases beyond RepoAudit's 15 projects.

## 10. Not examined or not verified

- Search listings mentioned, and I did not open: ICML 2026 "Silent Failures in LLM Vulnerability Detection: The Expensive Model Trap" (only a listing snippet seen), Hitchhiker's Part II body, CodexGraph and RepoGraph bodies, "Using LLMs to Identify Personal Data Processing in Source Code" (Kunz, Fraunhofer), Gurjar and Ma (PNNL), Alecci et al. (Smali GDPR), the ESEM 2026 microservice architecture reconstruction paper, ECSA 2025 architecture recovery paper, SAST-Genius (2509.15433), QRS (2602.09774), the GitHub Security Lab Taskflow Agent blog post (vendor, not a paper). None is cited as evidence above.
- The RepoGraph "32.8%" and the CloudSecurity Alliance note appeared only in search snippets; not used.
- Page text came through a summarising fetch tool; one minor inconsistency in Sifting the Noise (314/1,415 is 22.2%, the paper states 22.25%) is reported as fetched.
- No paper's code was run; no repository source was read; no dataset licence was checked.

## 11. Recommendation

1. Keep the project's hybrid principle; the evidence supports it, and in particular supports making the deterministic layer own fact extraction and the acceptance test, with the LLM proposing and summarising.
2. Do not choose between pipeline, single loop and subagents on this literature. It cannot decide it. Treat "staged pipeline with bounded LLM calls, optional tool-using loop inside a stage" as the default hypothesis and plan a small, budgeted comparison later, with repeated runs, on a benchmark with ground truth, after the user approves any API spend.
3. Require repeated runs and agreement reporting in the evaluation plan; report findings that recur separately from findings that appear once.
4. Never let the LLM be the sole reason a finding is dropped; keep suppressed items auditable.
5. Treat repository content as hostile in the engine design (no tool execution or network from the analysis agent, no write access); this is cheap and evidence-backed.
6. For GDPR, expect LLM-only mapping from code to articles to perform badly; use deterministic personal-data flow extraction as the base (Tang et al. report 0.87 precision, abstract) and LLM only for interpretation, marked as hypothesis.
7. Before adopting anything, read source: IRIS (MIT) first.

## 12. Remaining uncertainty

- Whether IRIS-style or RepoAudit-style results transfer outside Java/CodeQL and C/C++ bug classes to web application data flows and privacy semantics (assumption: partially).
- Real cost per repository for a full AppIntel-style model; only RepoAudit ($2.54 per project, 15 projects) and per-alert costs are published here.
- Run-to-run variance of staged pipelines specifically; the variance papers test plain LLM or agent review.
- Whether the benchmarks' vulnerability definitions resemble compliance findings at all (they do not, in the examined papers).
- Peer-review status of the 2026 preprints.
