# Competitive Intelligence, Product Discovery & Gap Analysis ל‑AI‑Native Compliance‑by‑Design

## Executive Summary, מה השתנה מאז דוח המאקרו, ואימות ההנחות

המחקר בוצע נכון ל־**6 בדצמבר 2026**. קראתי במלואם את שני הקבצים שסופקו: בקשת המחקר מגדירה במפורש שלב Problem/Solution Discovery, העדפה לשכבה עצמאית ו‑Agent‑Agnostic, Free‑First, ניסיון אקטיבי להפריך את התזה, והימנעות מ‑TAM/SAM/SOM חוזר. fileciteturn1file5 fileciteturn1file3 דוח המאקרו הקודם המליץ על שילוב של MCP/CLI guardrails, PR compliance gate ו‑Code‑to‑Audit Ledger סביב SOC 2 CC6–CC8. fileciteturn1file2 הוא גם הציע מסלולי תמחור מוקדמים, דבר שכבר אינו תואם את החלטת ה‑Free‑First הנוכחית. fileciteturn1file9

**המסקנה המרכזית:** לא הייתי בונה היום את המוצר שהומלץ בדוח הקודם כפי שהוא. שלוש מתוך ארבע אבני היסוד שלו נשחקו משמעותית: generic AI security guardrails, MCP‑based prevention ו‑AI PR review כבר הפכו לזירה צפופה מאוד; evidence/change governance כבר מקבל מענה חזק יחסית מ‑Kosli, heyGRC, Probo ופלטפורמות GRC; ופלטפורמות הפיתוח עצמן מוסיפות security review, generation-time checks, full-code scans ו‑agent governance. Aikido מציעה MCP שמביא AppSec לתוך coding agents; Semgrep Guardian מחבר rules דטרמיניסטיים עם AI בזמן יצירה; Apiiro Guardian Prevent מאיים ישירות על "prevention before generation"; Endor Labs מציעה AURI דרך Skills/MCP/CLI בחינם; GitGuardian מפעילה hooks לפני tool calls; ו‑Cursor, GitHub, Lovable, Base44, Replit ו‑Claude Code מוסיפים שכבות native. citeturn361319search0turn361319search17turn220074search31turn220074search7turn220074search4 citeturn728758search10turn929649search0turn929649search6turn728758search3turn929649search10turn363188search6

במילים אחרות, **"independent trust layer" כשלעצמו איננו בידול**. אותו דבר נכון ל‑MCP server, PR reviewer, rules file או compliance mapping. אלה delivery mechanisms או features, לא moat.

הפער שנשאר מעניין יותר הוא אחר: **אימות רציף של invariants עסקיים ואבטחתיים שהם ספציפיים לאפליקציה**, במיוחד Authorization, tenant isolation, RLS, data boundaries, privacy flows ו‑security requirements שאמורים להמשיך להיות נכונים אחרי רצף שינויים של coding agents. כיום קיימים חלקים חזקים של הפתרון אך הם מפוזרים: Cerbos/OPA/OpenFGA/SpiceDB מסוגלים לאכוף policy שהוגדר היטב; Escape ו‑Pynt מסוגלים לבצע dynamic/business‑logic testing; HoundDog ו‑Privado מבינים data flows; Semgrep ואחרים טובים ב‑static patterns; Spec Kit/Kiro/OpenSpec מטפלים ב‑specification; אולם החיבור **intent → executable invariant → adversarial test → regression verification → evidence** אינו מוצר developer‑first פשוט ומוכח כשכבה עצמאית. citeturn455525search4turn378583search1turn758929search31turn758929search4 citeturn455525search3turn645991search1turn455525search2turn410963search1 citeturn530018search4turn530018search13turn530018search12

זו אינה טענה שאין מתחרה; להיפך. Escape כבר מכוונת ל‑business‑logic vulnerabilities, Pynt משתמשת בהקשר של API tests, CodeRabbit מוסיפה architecture/security reasoning, Semgrep מרחיבה business‑logic detection, ואפילו Lovable מחזיקה security profile של הפרויקט. לכן ה‑wedge חייב להיות **צר, מדיד ודטרמיניסטי מספיק כדי להוכיח correctness**, ולא "LLM שקורא repo ומבין את העסק". citeturn455525search3turn645991search1turn361319search45turn361319search19turn929649search6

**ההמלצה המעשית היא לא לבחור כרגע "Compliance" כ‑primary user promise.** Compliance יכול להיות output שימושי של assurance, לא הסיבה היומיומית להריץ את הכלי. העדויות האיכותניות מראות שעבודת evidence עדיין ידנית ומעצבנת, אבל לעיתים היא אפיזודית, ולעיתים ארגונים מצליחים להוריד אותה לשעות מעטות בשבוע בעזרת tooling וסקריפטים. במקביל, תלונות על false positives, alert fatigue, review noise ו‑authorization/business‑logic failures מופיעות בתוך ה‑development loop עצמו. citeturn494718reddit46turn494718reddit49turn494718search2 citeturn802053reddit50turn802053reddit53turn802053search26

### אימות מחדש של טענות מרכזיות מהדוח הקודם

| טענה מהמאקרו | תוצאת אימות עדכנית | המשמעות |
|---|---|---|
| Cursor הוא platform risk קיצוני | **מאומת ואף התחזק**: SpaceX הודיעה רשמית על רכישת Cursor ב‑14 באוגוסט 2026; OpenAI מתייחסת בדצמבר ל‑Grok Build, formerly Cursor. citeturn363188search0turn363188search7 | אין לבנות מוצר שתלוי בכך ש‑Cursor לא תוסיף review/security native. |
| מחיר רכישת Cursor היה ~$60B | **לא אומת במקור ראשוני שמצאתי.** | אין להשתמש במספר זה בהחלטה. |
| Vanta נכנסת ל‑AI security דרך Pillar | **מאומת חלקית**: ב‑9 בנובמבר 2026 נחתם definitive agreement לרכישת Pillar Security, אך חלק מהיכולות ש‑Vanta פרסמה הן roadmap ל‑2027, לא capability זמינה היום. citeturn363188search2turn363188search3 | סכנת platform convergence אמיתית, אך אין להציג roadmap כמוצר קיים. |
| Snyk נכנסת עמוק ל‑AI agent security | **מאומת**: רכשה את Invariant Labs ביוני 2025 והשיקה Secure at Inception, MCP scanning ו‑AI‑BOM initiatives. citeturn363188search4turn363188search5 | Generic MCP security כבר איננו whitespace. |
| Claude Code Security הושק רק מאוחר ב‑2026 | **לא מדויק**: Anthropic הכריזה עליו ב‑20 בפברואר 2026 כ‑limited research preview ל‑Enterprise/Team. citeturn363188search6 | יש להפריד preview/limited access מ‑GA. |
| heyGRC הוא PR compliance gate | **מוגזם**: ה‑Marketplace מתאר checks כ‑NEUTRAL ואומר שהמוצר אינו מחייב חסימת merge; הוא מספק review והקשר. citeturn410963search4 | "בוא נבנה gate טוב יותר" תוקף framing שאפילו המתחרה הקרוב אינו בהכרח משתמש בו. |
| heyGRC free tier = 25 PRs | **השתנה**: תיעוד התמחור שנמצא מציג free עד 10 PRs ומסלולים בתשלום לאחר מכן. citeturn410963search22 | דוגמה לצורך לאמת pricing/limits בזמן אמת. |
| SOC 2 CC6–CC8 הוא ה‑wedge הטבעי | **לא נתמך מספיק** ב‑VoC כ‑daily developer pain. | עדיף לבחון SOC 2 כ‑secondary evidence export, לא כ‑front door. |
| MCP + CLI הוא moat | **מופרך למעשה**: GitGuardian, Aikido, Endor, Semgrep, Apiiro, SkillTotal ואחרים משתמשים כבר ב‑MCP/Skills/CLI. citeturn220074search0turn220074search19turn529903search1 | MCP הוא channel, לא defensibility. |
| Code‑to‑control evidence הוא כמעט whitespace | **לא נכון**: Kosli מחזיקה append‑only SDLC/change evidence ומדיניות; Probo הוא OSS GRC; heyGRC ממפה findings ל‑frameworks. citeturn410963search19turn410963search26turn410963search31turn410963search4 | evidence צריך להיות by‑product ייחודי של verification, לא ledger גנרי. |

החלטת המאקרו להתמקד ב‑Seed–Series B, 10–80 עובדים, איננה מוכחת מספיק כדי להפוך ל‑ICP. בשלב Discovery הייתי מצמצם לפי **מצב טכנולוגי**, לא לפי headcount: B2B SaaS רב‑דיירים, שימוש כבד ב‑coding agents, authorization מורכב, ו‑2–10 deploys/שבוע לפחות. גודל החברה יהיה משתנה משני עד שראיונות יצביעו אחרת.

## מפת השוק והמתחרים הרחבה

החיפוש מראה שהשוק אינו "Compliance‑by‑Design" אחד אלא רצף של לפחות שמונה clusters: AI‑native AppSec; agent/workstation governance; code review; privacy/data‑flow; runtime authorization/policy; business‑logic/API testing; compliance/change evidence; ו‑specification/provenance. לכן מתחרה שמציג את עצמו כ‑AppSec או authorization יכול להיות רלוונטי יותר מ‑GRC.

להלן **50 מוצרים/פרויקטים/יכולות**. כאשר שנת הקמה, adoption או pricing לא נמצאו במקור ראשוני אמין במחקר זה, אני מסמן זאת במפורש ולא משלים מהזיכרון. "חפיפה" היא הערכה אנליטית סובייקטיבית לכיוון הנחקר, לא מדד שוק.

| מוצר | סטטוס/קטגוריה/סיווג | משתמש, SDLC ו‑JTBD | יכולות/טכנולוגיה מתועדת | Free/OSS/מודל ואימוץ | מגבלה עיקרית | חפיפה / איום / ודאות |
|---|---|---|---|---|---|---|
| **heyGRC** | פעיל; Shift‑left compliance; **ישיר חלקי** | Dev/Compliance; PR review | GitHub App קורא PR/changed files; framework reviews; agent plugins | Trial/Free מוגבל; pricing מתועד; Marketplace. citeturn410963search4turn410963search22 | לא gate מחייב; אין ראיה פומבית ל‑deep business logic/AST | **9/10**, איום גבוה, ודאות גבוהה |
| **Kosli** | פעיל; change governance/evidence; **ישיר חלקי** | Platform/regulated engineering; CI→deploy→audit | Policy evaluation, immutable/append‑only trail, commit/change provenance. citeturn410963search19turn410963search26 | SaaS; pricing מתועד. citeturn410963search12 | לא application‑logic verifier | **8.5**, גבוה, גבוהה |
| **Probo** | פעיל; OSS GRC; **משלים/תחליף** | Startups/compliance | Evidence/framework workflows, API/CLI/MCP, integrations | MIT OSS/self‑host; managed service. citeturn410963search31turn410963search35 | לא מנתח semantics של app code | **6**, בינוני, גבוהה |
| **Aikido Security** | פעיל; unified AppSec + AI coding; **ישיר חלקי** | Developers/AppSec; generation/PR/CI | MCP, branch review, triage/fix/rescan, repo context. citeturn361319search0turn361319search4 | Free entry קיימת במוצר; מסחרי | breadth גדול, לא domain‑specific invariant system | **9**, גבוה מאוד, גבוהה |
| **Snyk** | פעיל; AppSec/agent security; **platform threat** | Dev/AppSec | Secure at Inception, MCP scanner, AI‑BOM; Invariant Labs acquisition. citeturn363188search4turn363188search5 | commercial + free developer surfaces | enterprise/platform breadth | **8**, גבוה מאוד |
| **Semgrep** | פעיל; SAST/AI AppSec; **platform threat** | Dev/AppSec; generation→CI | deterministic rules + AI Guardian; custom rules; MCP/agentic workflows. citeturn361319search17turn361319search14 | CE OSS engine + commercial platform | business context עדיין אינו ground truth | **9**, גבוה מאוד |
| **Qodo** | פעיל; AI code review; **ישיר חלקי** | Developers; PR | independent review agents, security/spec review; PR‑Agent lineage. citeturn361319search26turn361319search29 | commercial; OSS history | crowded reviewer category | **8**, גבוה |
| **CodeRabbit** | פעיל; AI review/security; **ישיר חלקי** | Dev teams; PR/codebase | PR security review, deep scan, attack‑surface/architecture context, fixes. citeturn361319search36turn361319search45 | Free/public OSS options + commercial | AI review precision/noise remains category risk | **8.5**, גבוה |
| **HoundDog.ai** | פעיל; privacy/security code scanning; **ישיר חלקי** | Dev/privacy; local/CI | deterministic sensitive‑data/dataflow context, 100+ data types/sinks. citeturn410963search1turn410963search10 | scanner free, **not OSS**. citeturn410963search21 | privacy‑centric, less auth/business logic | **8**, גבוה |
| **Privado AI** | פעיל; privacy engineering; **ישיר חלקי** | Privacy/engineering | source analysis/data flows plus docs/PRDs/privacy workflows. citeturn455525search2turn455525search5 | commercial + OSS components | broad privacy, not continuous business invariant proof | **7.5**, גבוה |
| **Backslash Security** | פעיל; agent/workstation/MCP governance; **ישיר חלקי** | Security/platform | agent, MCP, Skills governance/workstation risk. citeturn455525search41turn455525search43 | commercial | secures agent environment more than app correctness | **7**, גבוה |
| **Cerbos** | פעיל; authorization/PDP; **תחליף/משלים** | App developers/platform | YAML policies, centralized PDP, testable fine‑grained auth, agent authorization. citeturn455525search4turn455525search12 | OSS + commercial Hub | user must model authorization explicitly | **8**, גבוה |
| **Escape** | פעיל; business‑logic/API DAST; **ישיר חלקי** | AppSec/API teams | dynamic/API/business‑logic testing, agentic pentest. citeturn455525search3turn455525search36 | commercial | later SDLC/runtime; setup/coverage dependency | **9**, גבוה מאוד |
| **Pynt** | פעיל; API security testing; **ישיר חלקי** | API developers/AppSec | reuses functional traffic/tests, context‑aware attack generation. citeturn645991search0turn645991search1 | free experimentation available. citeturn645991search15 | API‑surface focus | **8**, גבוה |
| **Alter** | פעיל, YC S25; agent authorization; **חלקי** | Engineering/security operating agents | per‑tool parameter authorization, ephemeral credentials, audit. citeturn529903search6 | startup commercial; 2 employees listed by YC | runtime agent actions ≠ generated app correctness | **6.5**, בינוני |
| **AIUC / AIUC‑1** | active standard; **standard/substitute** | Organizations deploying AI | coding‑agent security/safety/reliability controls | standard, not app product. citeturn645991search22turn645991search4 | mapping to standard ≠ verification | **5**, strategic |
| **Claude Code Security** | limited research preview announced Feb 2026; **platform threat** | Enterprise/Team developers | codebase reasoning, multi‑stage verification, suggested patches, human approval. citeturn363188search6 | access limited at launch | availability/GA state needs direct recheck | **8.5**, very high |
| **Cursor Bugbot / Security Review** | active; native AI review; **platform threat** | Cursor users | Bugbot, project rules, pre‑push `/review-security`; configurable checks. citeturn728758search0turn728758search10 | bundled/product plans | platform‑specific | **8.5**, very high |
| **GitHub Copilot Code Review** | active; **platform threat** | GitHub developers | repo/project-context code review suggestions. citeturn929649search0 | Copilot plans | GitHub‑native; subtle cross‑file logic remains limitation | **8**, very high |
| **GitHub CodeQL + Autofix** | active; **platform threat** | AppSec/dev | semantic analysis + generated fixes, reruns validation. citeturn929649search1 | CodeQL free for public repos; commercial private use | predefined vulnerability classes; documented FN/FP limitations. citeturn929649search2 | **7.5**, high |
| **Lovable Security** | active; **platform threat** | vibe builders | pre‑publish scan, project security profile, DB/RLS/auth checks, auto‑fix. citeturn929649search6turn929649search5 | native | only Lovable ecosystem | **8**, very high for that segment |
| **Base44 Security/Testing Agent** | active; **platform threat** | Base44 builders | verification during generation, Testing Agent, security scan. citeturn728758search3 | bundled | platform‑specific | **7.5**, high |
| **Replit Security Scan** | active; **platform threat** | Replit builders | model review + Semgrep/HoundDog components; whole‑code scan. citeturn929649search10 | dependency scan free; richer scan plan‑dependent | platform‑specific | **8**, high |
| **OPA** | mature OSS; policy‑as‑code; **substitute** | Platform/security | general declarative Rego decision engine across systems. citeturn378583search1turn378583search2 | OSS | policy authoring burden; no automatic intent discovery | **7.5**, high substrate |
| **Permit.io** | active; authorization‑as‑a‑service; **substitute** | Dev/platform | fine‑grained auth, OPA/Cedar, MCP gateway/audit. citeturn378583search6turn378583search9 | free/commercial tiers | enforcement rather than code-to-intent verification | **7**, high |
| **OPAL** | OSS; policy data sync; **complement** | Platform | realtime policy/data distribution around OPA. citeturn378583search0 | OSS | infrastructure component | **5**, medium |
| **Authzed / SpiceDB** | active; relationship‑based auth; **substitute** | Developers/platform | Zanzibar‑style authorization, relationship graph, current AI/MCP integrations. citeturn758929search4turn758929search15 | OSS + cloud | requires explicit model | **7.5**, high |
| **Oso** | active; authorization; **substitute** | Developers | centralized authorization/policy model. citeturn758929search24turn758929search26 | OSS/commercial | same modeling burden | **7**, high |
| **OpenFGA** | active OSS authorization; **substitute** | Developers/platform | relationship‑based authorization modeling. citeturn758929search31turn758929search34 | OSS | not security regression discovery by itself | **7**, medium-high |
| **AWS Verified Permissions / Cedar** | active; managed policy engine; **substitute** | AWS developers | Cedar policies, least‑privilege authorization including agent architectures. citeturn758929search0turn758929search6 | managed service / Cedar OSS | AWS gravity, explicit policy required | **7**, high |
| **Checkov** | active OSS; IaC policy | DevSecOps | static IaC/policy checks/custom rules. citeturn717139search0turn529903search8 | OSS | infra not app business logic | **4.5**, medium |
| **KICS** | active OSS; IaC compliance | DevSecOps | multi‑IaC misconfiguration/compliance rules. citeturn529903search8 | OSS | same | **4**, medium |
| **Kyverno** | active OSS; Kubernetes policy | Platform | validate/mutate/generate resources, image verification, policy reports. citeturn529903search9 | OSS | only explicit Kubernetes policies | **4.5**, medium |
| **Trivy** | active OSS; supply chain/IaC | DevSecOps | CVE/container/IaC/config scanning. citeturn717139search2turn529903search8 | OSS | generic technical risks | **4**, medium |
| **OpenSSF Scorecard** | active OSS | OSS/supply chain teams | repository supply‑chain posture checks. citeturn717139search15 | OSS | repository hygiene, not app semantics | **3**, low |
| **Socket** | active; supply‑chain security; **partial** | Developers | dependency risk in PRs; MCP checks before package use. citeturn717139search36turn717139search37 | commercial/free surfaces | dependency-focused | **6**, medium-high |
| **Sigstore** | active OSS provenance | release/platform | keyless artifact signing, verification, Rekor transparency. citeturn529903search10 | OSS/free | artifact provenance ≠ behavioral correctness | **4.5**, medium |
| **SLSA** | active framework/spec | supply chain | provenance/attestation model. citeturn378583search27turn378583search28 | open standard | framework, not user-facing product | **4**, strategic |
| **in‑toto** | active OSS/provenance ecosystem | supply chain | supply‑chain step attestations, used in provenance ecosystems. citeturn378583search28 | OSS | no app/business semantics | **4**, medium |
| **GitHub Spec Kit** | active OSS; spec‑driven development | developers/agents | structured SDD process, reusable templates, agentic SDLC. citeturn530018search25turn530018search21 | OSS | spec does not itself prove implementation correctness | **7**, strategic |
| **Kiro Specs** | active; SDD platform | AI developers | requirements→design→tasks before code; specs injected into context. citeturn530018search10turn530018search28 | product‑bundled | Kiro‑centric | **7.5**, platform threat |
| **OpenSpec** | active OSS; SDD | developers/agents | lightweight agreement layer; proposal/spec/design/tasks; skills. citeturn530018search12turn530018search18 | OSS | text/spec discipline, not assurance engine | **7**, medium-high |
| **Tessl** | active; skills/context/evals | AI dev teams | repo‑anchored context/evals; multi‑agent MCP; scans skill/config estate. citeturn530018search39turn530018search41turn530018search44 | commercial/free entry varies | adjacent rather than direct app assurance | **6.5**, medium-high |
| **SkillTotal** | active OSS; AI/MCP/package security | developers | local AST/regex static analysis; no LLM; package/MCP/skills scan; plugin/Action/MCP; Apache‑2.0. citeturn529903search1 | full static report free; no account/telemetry | context deliberately limited to component files | **6.5**, medium |
| **Ramparts** | active OSS; MCP/skills security | developers/security | YARA + LLM analysis; MCP/skills threat scanning. citeturn529903search0 | OSS | narrow agent surface | **5.5**, medium |
| **MCPSec** | active OSS; MCP audit | developers/security | config/baseline drift/remote enumeration/source lexical analysis; no tool execution by default. citeturn529903search3 | OSS | MCP only | **5**, medium |
| **GitGuardian** | active; secret/agent endpoint security | Dev/SecOps | AI Hooks before file/shell/MCP actions, MCP inventory, secret scanning. citeturn220074search4turn220074search6 | ggshield/open components + commercial | secrets/agent endpoint scope | **7**, high |
| **Endor Labs AURI** | active; agentic AppSec | developers/AppSec | SAST/SCA/secrets/malicious package via Skills/MCP/CLI; developer edition free. citeturn220074search19turn220074search22 | free developer surfaces + commercial | another broad AppSec platform | **8.5**, very high |
| **Apiiro Guardian** | active; prevention/agentic development security | Dev/AppSec | Context Graph; threat model on specs/plans/design; prompt enrichment; autofix/protect. citeturn220074search30turn220074search31 | commercial | directly commoditizes hypothesis A | **9.5**, very high |
| **Legit Security VibeGuard** | active; AI development governance | AppSec/security | AI usage visibility/governance, prompts/models/MCP policy, generation-time controls. citeturn220074search28 | commercial | enterprise control-plane orientation | **8**, high |
| **Parameter** | active YC W26; continuous pentesting | Security/engineering | autonomous pentest agents; CLI/SDK/MCP. citeturn529903search7 | commercial | offensive testing, not compliance/evidence | **7**, high |
| **&Truth** | early 2026; formal verification | engineering/security | universal/software verification direction; public technical detail still limited. citeturn645991search18 | early-stage | technical feasibility/scalability unknown publicly | **7**, emerging |
| **Truth Systems** | active; AI governance/workflow | professional/enterprise AI users | current public positioning is broader AI governance/command layer rather than coding-security specific. citeturn645991search8turn645991search16 | commercial | much lower direct overlap than macro framing implied | **3.5**, low-medium |

הטבלה גם מפריכה טענה סמויה נוספת: **"Compliance‑as‑Code" איננו category boundary שימושי מספיק**. OPA, Cerbos, GitHub Spec Kit, Escape, HoundDog, Kosli ו‑Apiiro מטפלים בחלקים שונים של אותה שרשרת בלי לקרוא לעצמם Compliance‑by‑Design.

## Deep Dives, טכנולוגיה וארכיטקטורה

בחרתי 15 מוצרים עם החפיפה או איום הפלטפורמה הגבוהים ביותר. בכל מקום שבו architecture פנימית אינה מתועדת, אינני מנחש.

**heyGRC.** ה‑JTBD הוא לתת feedback על PR מול security/compliance frameworks בתוך workflow קיים, ולחבר coding agents באמצעות plugin. ה‑GitHub App מבקש גישה ל‑PRs/changed files ויכול לכתוב reviews/comments; ה‑Marketplace מציין שה‑checks הם neutral ואינם merge blocker. citeturn410963search14turn410963search4 ההתקנה מתועדת דרך GitHub App/agent setup ותומכת ב‑Claude Code, Codex CLI, Copilot CLI, Cursor ו‑Gemini CLI. citeturn410963search9turn410963search27 זה wedge יפה מבחינת TTV, אבל הוא דווקא מלמד שה‑moat איננו gate. לא מצאתי תיעוד ראשוני שמוכיח AST/dataflow עמוק, live-app testing, automated regression generation או business-domain graph; לכן אין בסיס להציג יכולות כאלה. יתרונו הוא contextual compliance review בפשטות; חולשתו היא שה‑semantic verification העמוק שהמיזם מחפש עדיין לא מתועד.

**Kosli.** זה המתחרה החזק ביותר לרעיון Code‑to‑Control/Change Evidence. Kosli עוקבת אחר change provenance, commit/deploy evidence, policy evaluation ו‑audit trail; התיעוד מדגיש evidence שנשמר לאורך SDLC ויכולת לקשור מצב מערכת לשינוי שהכניס אותו. citeturn410963search19turn410963search33turn410963search34 המוצר אינו צריך להבין "האם tenant A קיבל בטעות record של tenant B" כדי להיות שימושי; הוא צריך להוכיח מה השתנה, מה נבדק ומה עבר policy. זה הופך evidence ledger גנרי ל‑wedge חלש. ההזדמנות שנשארת היא לייצר **ראיה סמנטית חדשה** ש‑Kosli יכולה לצרוך, לא להתחרות בה על ledger.

**Apiiro Guardian.** זה המתחרה שהכי מערער את Hypothesis A. Guardian Prevent מתואר כמריץ AI threat model על specs, plans ו‑design ומעשיר prompt/context לפני generation באמצעות Software/Risk Graph; החברה ממקמת אותו מפורשות כ‑prevention before code creation. citeturn220074search30turn220074search31 כלומר "נכניס security requirements לפני שה‑agent כותב" כבר איננו whitespace. differentiation יצטרך להגיע מאימות executable/deterministic, לא מעוד context injection.

**Aikido.** MCP מביא security checks ישירות ל‑AI coding flow, בעוד branch/repo review, AutoTriage, fixes ו‑rescans מכסים את המעבר generation→PR→verification. citeturn361319search0turn361319search4 למוצר חדש יהיה קשה להתחרות על breadth, integrations או "one scanner for AI-generated code". אפשר להתחרות רק בתחום שבו generic AppSec אינו יודע את expected business behavior.

**Semgrep.** Semgrep מדגימה למה rules engines אינם מיושנים בעידן AI. Semgrep CE נשארת rule‑based/static foundation, ובמקביל Guardian מוסיפה agentic/AI workflows ואף מתקרבת ל‑generation-time controls ו‑business‑logic reasoning. citeturn361319search14turn361319search17turn361319search19 אם invariant ניתן לביטוי כ‑custom Semgrep rule, אין הצדקה לחברה חדשה. מוצר חדש צריך להתמודד עם properties שלא ניתנות לביטוי מקומי ב‑AST pattern בלבד.

**CodeRabbit.** PR Security Review ו‑Deep Scan מרחיבים AI review מה‑diff אל attack surface ו‑architecture context. citeturn361319search36turn361319search45 זו הוכחה שה‑category "independent reviewer" כבר צפופה. יתרון אפשרי למיזם יהיה verification בפועל באמצעות tests/counterexamples, לא review prose.

**Qodo.** המוצר התכנס סביב AI code review ו‑independent reviewer agents; Qodo גם מציגה governance/spec/security use cases. citeturn361319search26turn361319search16 המשמעות היא ש‑"second model reviews first model" אינו proposition ייחודי.

**HoundDog.ai.** זה case חשוב משום שהוא מראה כיצד narrow deterministic wedge יכול להיות חזק יותר מ‑"AI security platform". הכלי עוקב אחרי sensitive types/sinks ו‑data flows, משתלב ב‑CI, ומדגיש scanner מקומי/חינמי אך לא open-source. citeturn410963search1turn410963search7turn410963search21 הוא threat משמעותי לכל רעיון "PII must never reach logs". בידול מולו יצטרך להיות application policy + executable behavior, לא עוד PII scanner.

**Privado AI.** Privado מחברת code scanning ו‑data flows עם privacy artifacts ומידע מ‑PRDs/contracts. citeturn455525search2turn455525search14 זה כבר מתקרב לחיבור intent→privacy implementation. עם זאת, public positioning רחב יותר סביב privacy governance/data mapping; לא מצאתי evidence לכך שהיא מספקת generic application invariant test harness לכל change.

**Cerbos.** Cerbos היא דוגמה מצוינת ל‑"אל תבנה verifier כשאפשר לאכוף". ה‑PDP מקבל policy מפורש ומקבל החלטות authorization; policies ניתנות לבדיקה. citeturn455525search4turn455525search12 אם צוות מוכן להעביר authorization למערכת מרכזית, חלק גדול מ‑tenant isolation/authz consistency נפתר ארכיטקטונית. הפער הוא אצל צוותים שלא עשו centralization או שצריכים לוודא שהקוד, DB/RLS ו‑API אכן תואמים את policy.

**Escape.** Escape מאיימת על כל thesis של "business‑logic security testing". התיעוד מציג BLST/API/DAST ו‑agentic offensive testing, כלומר היא מחפשת vulnerabilities דרך התנהגות ולא רק patterns. citeturn455525search3turn455525search36 אם benchmark חדש יראה ש‑Escape כבר מזהה את רוב מקרי tenant isolation/authz שלנו תוך setup קצר, ההזדמנות צריכה להיפסל.

**Pynt.** Pynt מתחילה מ‑API tests/traffic קיימים, מרחיבה אותם להתקפות security ומנסה להבין context. citeturn645991search1turn645991search3 זו architecture אטרקטיבית כי היא אינה מנסה "להבין את כל העסק" upfront. היא לוקחת behavioral corpus שכבר קיים. מוצר חדש צריך לבדוק אם אפשר להשיג יתרון דרך explicit invariants וה‑AI change context.

**Endor Labs AURI.** באוקטובר 2026 Endor פתחה Developer Edition דרך Skills/MCP/CLI בחינם, עם SAST, SCA, secrets ומלicious package detection. citeturn220074search7turn220074search19 זה מעלה מאוד את baseline של free AI security. מוצר חדש לא יכול לנצח ב‑"free security scan for your coding agent".

**GitGuardian.** AI Hooks בודקים file reads, shell commands ו‑MCP calls ומנסים למנוע secret leakage לפני execution; יש גם inventory של agents/MCP endpoints. citeturn220074search4turn220074search6 זה עוד נימוק לא לבנות generic workstation/MCP guardrail.

**Lovable / Cursor / GitHub / Replit / Base44 כפלטפורמות.** ה‑pattern המשותף הוא שה‑security feedback זז שמאלה: Lovable מריצה pre‑publish scans ומחזיקה project security profile; Cursor נותנת Bugbot ו‑pre‑push security review; GitHub Copilot נותן code review ו‑CodeQL Autofix; Replit משלב model review עם Semgrep/HoundDog; Base44 מוסיפה verification/testing/security scan. citeturn929649search6turn728758search10turn929649search0turn929649search1turn929649search10turn728758search3 לכן independence טובה רק אם היא מאפשרת **ground truth משותף וכלי verification טוב יותר**, לא רק בגלל שהיא "agent agnostic".

### הארכיטקטורה שהשוק כבר מכסה מול מה שעדיין חסר

השוק כבר מכסה היטב יחסית ארבעה primitive‑ים: pattern/static analysis; generative review; runtime authorization; ו‑provenance/evidence. הוא מכסה חלקית graph/context reasoning ו‑dynamic business‑logic testing. החלק הקשה ביותר הוא המעבר מ‑natural-language business intent אל property שמסוגל להיכשל באופן אובייקטיבי.

לדוגמה, `"User may only read records belonging to organizations they belong to"` אינו עוד Semgrep rule. אפשר לבטא אותו במספר דרכים: Cerbos/OpenFGA policy, Postgres RLS, API integration tests, property-based test, dynamic crawl או formal model. הבעיה אינה רק detection אלא **לזהות מה המנגנון הנכון לאכיפה, ליצור oracle אמין, ולהוכיח ששינוי לא שבר אותו**. OPA/Cerbos/OpenFGA/SpiceDB כבר נותנים policy engines חזקים; מה שחסר הוא verification layer שמסוגל לעבוד גם כאשר האפליקציה אינה בנויה מראש סביבם. citeturn378583search1turn455525search4turn758929search31turn758929search4

זו גם הסיבה ש‑LLM-only architecture איננה מספקת. GitHub עצמה מזהירה ש‑AI security/autofix יכול לפספס subtle logic flaws ו‑complex cross-file flows ושנדרשת review. citeturn929649search2 המוצר המעניין צריך להשתמש ב‑LLM ל‑**hypothesis generation/context extraction**, ואז ככל האפשר להגיע ל‑deterministic or behavioral oracle: test fails/passes, unauthorized response observed, forbidden data path exists, policy decision differs, SQL/RLS counterexample נמצא, או runtime trace מפר invariant.

## Voice of Customer ומפת הכאבים

ה‑VoC להלן אינו survey מייצג; אלה **30 עדויות איכותניות/issue reports עצמאיים** שמטרתן לזהות recurring failure modes. אין להסיק מהן prevalence. ציטוטים קוצרו למספר מילים כדי לשמור על הקשר ועל זכויות יוצרים.

| # | מקור/סוג משתמש | עדות קצרה | כאב/שלב | workaround ומה זה אומר |
|---:|---|---|---|---|
| 1 | Reddit, AppSec practitioner | “false positives… alert fatigue” citeturn802053reddit50 | SAST triage | tuning/manual review; generic scan אינו מספיק |
| 2 | Reddit, team switching tools | “switched Snyk → Aikido” בגלל noise citeturn802053reddit51 | AppSec workflow | החלפת stack במקום עוד scanner |
| 3 | Reddit, security/developer | false positives פוגעים ב‑developer trust. citeturn802053reddit53 | review/CI | trust הוא product metric |
| 4 | GitHub issue | Semgrep findings דרשו `nosemgrep` suppressions. citeturn802053search2 | CI/SAST | suppression debt |
| 5 | GitHub issue | rule סביב missing/broken auth לא התנהג עקבית. citeturn802053search3 | auth detection | authorization קשה מ‑pattern |
| 6 | GitHub issue | משתמש תיעד עשרות findings שסבר שהם false positives. citeturn802053search5 | triage | precision קריטית |
| 7 | Reddit, IDE user | IDE plugin “struggles” / plugins not ideal. citeturn802053reddit49 | local dev | IDE extension אינו universal wedge |
| 8 | Reddit, security team | manual review עדיין נדרש למרות scanners. citeturn802053reddit48 | review | automation complements judgment |
| 9 | HN commenter | AI reviewer benchmark נתן low precision ביחס ל‑recall במקרה שנבדק. citeturn802053search13 | AI review | review prose can flood |
| 10 | HN developer | false positives גם “cost tokens”. citeturn802053search15 | AI review | noise costs attention + compute |
| 11 | HN incident report | AI‑generated app עבר review אך vulnerable dependency/runtime compromise הופיע אחר כך. citeturn802053search17 | post‑merge/runtime | static snapshot אינו מספיק |
| 12 | HN discussion | “none of us can say how accurate it is” sentiment. citeturn802053search19 | tool trust | teams lack ground truth |
| 13 | HN team building internal agents | compliance/security files inserted into agent context, ועדיין problems נשארו. citeturn802053search20 | pre‑generation | rules files are not proof |
| 14 | HN developer | reviewer friction described as reason to kill a PR tool quickly. citeturn802053search21 | PR | latency/friction tolerance low |
| 15 | HN AI coding discussion | models “cut corners” unless explicitly prompted/reviewed. citeturn802053search25 | generation | secure prompting helps but is fragile |
| 16 | HN team | AI reviewer disabled because chatty/false-positive suggestions obscured human notifications. citeturn802053search26 | PR | bad UX can double work |
| 17 | Reddit, vibe coder | production gap includes auth, isolation, logging, rollback. citeturn802053reddit27 | prototype→prod | generic “app works” ≠ production assurance |
| 18 | Reddit, Lovable user | RLS scanner perceived as checking existence more than policy semantics. citeturn802053reddit54 | DB auth | anecdotal but directly relevant; must benchmark |
| 19 | Reddit, AI-heavy app team | pentest found issues after code review on AI-heavy codebase. citeturn802053reddit55 | security testing | review and runtime testing catch different classes |
| 20 | Reddit, vibe app | superuser/bypass pattern broke RLS assumptions. citeturn802053reddit56 | tenant isolation | business logic beats generic configuration check |
| 21 | Reddit, compliance lead | non‑automated controls still require chasing evidence/screenshots. citeturn494718reddit46 | audit evidence | residual manual work |
| 22 | Reddit, compliance practitioner | access reviews/evidence still involve manual data quality work even with Vanta/Drata. citeturn494718reddit45 | audit/access | integration ≠ correctness |
| 23 | Reddit, engineering/compliance | poster estimated 40–60 engineering hours on SOC 2 evidence work. citeturn494718reddit44 | audit prep | meaningful but self-reported, not universal |
| 24 | Reddit, GRC practitioner | automation tools do not eliminate manual controls. citeturn494718reddit48 | audit | full automation ceiling |
| 25 | Reddit, startup | evidence described as the major headache. citeturn494718reddit49 | audit | evidence pain real, frequency unclear |
| 26 | Reddit, small team | Vanta perceived as overkill/costly. citeturn494718reddit55 | compliance adoption | free lightweight wedge possible |
| 27 | HN user | Vanta/Drata made audit easier, but scripts could replace much automation. citeturn494718search2 | compliance | weak moat for generic evidence collection |
| 28 | HN compliance discussion | concern that generic compliance tools prescribe controls that do not fit scope. citeturn494718search3 | requirements | mapping framework→code is not enough |
| 29 | HN OSS builder | evidence-first open-source tooling motivated by commercial cost/walled garden. citeturn494718search7 | GRC tooling | OSS demand signal, but builder self-report |
| 30 | HN practitioner/auditor discussion | controls/auditor interpretation require nuance, not checkbox automation. citeturn494718search8 | audit | semantic evidence ≠ attestation |

שלושה pain clusters חוזרים יותר מאחרים בתוך corpus זה. הראשון הוא **noise/trust**: false positives אינם inconvenience קטן אלא גורם ל‑disable, suppression או tool switching. השני הוא **authorization/business logic**: scanner יכול לראות שיש RLS או middleware, אך השאלה האמיתית היא אם המדיניות הנכונה נאכפת בכל path. השלישי הוא **evidence fragmentation**: audit evidence אכן כואב, אך הכאב אינו בהכרח יומיומי ולכן retention של developer tool המבוסס רק עליו מוטל בספק. citeturn802053reddit53turn802053search26turn802053reddit54 citeturn494718reddit46turn494718search2

מכאן נגזרת הבחנה קריטית: **Security assurance הוא daily/weekly development job; compliance evidence הוא derivative job.** אם המוצר מייצר הוכחה אמינה ש‑tenant isolation נשמר, אפשר לאחר מכן למפות את אותה הוכחה ל‑CC6/CC7/ISO controls. הכיוון ההפוך—להתחיל מ‑control ולהניח שהוא אומר משהו על behavior—חלש יותר.

## Heatmap של שרשרת הפיתוח והערכת השערות

ה‑Heatmap משתמש בחמש רמות: **רווי**, **תחרותי חלקי**, **מתפתח**, **פער מגובה**, ו‑**אין מספיק מידע**. הסיווג אנליטי ונועד לבחור wedge, לא למדוד market share.

| שלב | בעיה מרכזית | כלים בולטים | מצב הכיסוי | מה עדיין ידני/חסר | Platform risk |
|---|---|---|---|---|---|
| Product Requirements | security/privacy requirements לא נכתבים/לא precise | Kiro, Spec Kit, OpenSpec, Apiiro | תחרותי חלקי | הפיכת requirement ל‑testable invariant | גבוה |
| Business Context & Domain Understanding | roles/entities/tenants/data boundaries מפוזרים | Apiiro graphs, Privado, CodeRabbit context | **פער מגובה** | ground truth עסקי מפורש ובר‑בדיקה | בינוני |
| Architecture & Technical Design | security design drift | Apiiro, Kiro, native agents | מתפתח | verify design against implementation | גבוה |
| Security & Compliance Requirements | frameworks ≠ app semantics | heyGRC, AIUC, GRC tools | תחרותי חלקי | contextualization ל‑app | בינוני |
| Planning by Coding Agents | agent ignores constraints | Kiro, Spec Kit, Apiiro Prevent, rules files | תחרותי/מתקרב לרווי | enforcement beyond prompt | גבוה מאוד |
| AI Code Generation | insecure generation/packages/secrets | Aikido, Endor, Semgrep, GitGuardian, Snyk | **רווי יחסית** | no clear whitespace generically | גבוה מאוד |
| Code Review | AI review noise, cross‑file semantics | Qodo, CodeRabbit, GitHub, Cursor | **רווי** | proof vs prose | גבוה מאוד |
| Security & Privacy Testing | API/dataflow/business logic | Escape, Pynt, HoundDog, Privado | תחרותי חלקי | app-specific oracle | בינוני |
| Functional & Policy Verification | "does invariant still hold?" | custom tests, Cerbos tests, OPA, Escape | **פער מגובה** | automatic invariant regression | בינוני |
| PR & Merge | gating/approval/provenance | GitHub, heyGRC, Semgrep, Qodo | רווי | no reason for another generic gate | גבוה מאוד |
| CI/CD | security/policy enforcement | OPA, Checkov, Trivy, Semgrep, GitHub | רווי | custom business behavior | גבוה |
| Deployment | artifact/provenance/policy | SLSA, Sigstore, Kosli, Kyverno | תחרותי חזק | semantic assurance | בינוני |
| Runtime Monitoring | agent/app behavior | Backslash, Alter, conventional runtime security | מתפתח | bridge runtime evidence→code invariant | בינוני |
| Change Management | who/what/why changed | Kosli, GitHub, provenance tooling | תחרותי חזק | intent drift | בינוני |
| Compliance Evidence & Audit | evidence collection/traceability | Vanta, Drata, Probo, Kosli, heyGRC | תחרותי חזק | evidence quality/semantics | גבוה |

ה‑heatmap משנה את המיקום האטרקטיבי בשרשרת. ה‑whitespace היחסי אינו לפני ה‑agent ולא ב‑PR UI, אלא **בין Business Context לבין Functional & Policy Verification**.

### הערכת השערות A–G

| השערה | Evidence | תחרות/חפיפה | האם rules/prompt/MCP מספיק? | מוצר עצמאי? | Platform risk | פסק דין |
|---|---|---|---|---|---|---|
| **A Prevention Before Generation** | agents אכן חותכים פינות; context עוזר. citeturn802053search25 | Apiiro Prevent, Semgrep, Endor, Aikido, Kiro | לעיתים כן; hooks חזקים מ‑prompt | רק אם יש verification חדש | **10/10** | **לא כ‑wedge עצמאי** |
| **B Application‑Aware Security & Compliance** | auth/business logic/data boundaries חוזרים כפער | Apiiro graph, Privado, CodeRabbit, Escape | rules בלבד לא מספיקים | כן, אם נוצר ground truth reusable | 7/10 | **מבטיח אך קשה** |
| **C Continuous Policy Verification** | regression + auth/RLS failure הם pain אמיתי | OPA/Cerbos + tests; אין winner generic | explicit policy engines פותרים חלק | כן לצוותים ללא centralized PDP | 6/10 | **חזקה** |
| **D Automated Security & Compliance Testing** | pentest/API gaps קיימים | Escape/Pynt/Parameter | לא; dynamic behavior נדרש | רק ב‑wedge צר | 7/10 | **חזקה אך תחרותית** |
| **E Code‑to‑Control Evidence** | evidence manual pain קיים | Kosli/Probo/heyGRC/Vanta/Drata | automation scripts מכסים חלק | לא כ‑primary developer tool | 8/10 | **feature/by-product** |
| **F Independent Trust Layer** | cross-agent consistency useful | Qodo/CodeRabbit/Semgrep/Aikido/native | generic reviewer קל להעתקה | רק עם unique oracle/data | 9/10 | **framing רחב מדי** |
| **G Security Architecture & Specification Layer** | SDD exploding; requirements matter | Kiro/Spec Kit/OpenSpec/Apiiro | text specs כבר commoditized | רק אם spec becomes executable | 9/10 | **לא כ‑docs layer** |

שלוש השערות חדשות עולות מהמחקר.

**Hypothesis H — Executable Invariant Harness.** המשתמש מגדיר 3–10 invariants עסקיים ברמה גבוהה, והמערכת מייצרת ומתחזקת oracle/test plan רב‑שכבתי: code checks כאשר אפשר, DB/RLS probes, API adversarial tests ו‑runtime assertions כאשר צריך. ה‑LLM מסייע לתרגום; pass/fail מבוסס ככל האפשר על execution. זה שונה מהותית מעוד reviewer.

**Hypothesis I — Authorization Ground‑Truth Tester.** wedge צר עוד יותר: B2B SaaS multi‑tenant. המערכת יוצרת identities/tenants/roles, ממפה endpoints/resources, מנסה cross‑tenant and privilege violations ומייצרת regression suite קבועה. היא אינה מחליפה Cerbos/OpenFGA; היא בודקת גם אפליקציות שאינן משתמשות בהם ומוודאת שה‑implementation תואם intent.

**Hypothesis J — Security Spec Drift.** לא עוד spec authoring. המוצר קורא spec/PRD/ADR/policy ויוצר claims ניתנים לבדיקה; בכל change הוא מסמן **איזו claim השתנתה, מה ההוכחה שנשברה, ומה חסר כדי להחזיר אותה**. GitHub Spec Kit, Kiro ו‑OpenSpec מוכיחים שה‑spec artifact הופך נפוץ יותר, ולכן שכבת verifier יכולה לרכב על ecosystem במקום להמציא פורמט חדש. citeturn530018search25turn530018search13turn530018search12

## Red Team, דירוג הזדמנויות ושלוש Product Briefs

**הטיעון החזק ביותר נגד הקמת החברה בכיוון המקורי הוא שהשוק נע מהר יותר מה‑wedge.** ב‑2026 alone הגיעו generation-time security, native security reviewers, MCP security, endpoint hooks, agent governance ו‑free developer security. Apiiro כבר משווקת prevention לפני generation; Endor מציעה free MCP/Skills/CLI; GitGuardian intercepts tool actions; Cursor/GitHub/Lovable/Replit/Base44 מכניסות security לתוך platform. citeturn220074search31turn220074search19turn220074search4turn728758search10turn929649search6 אם המיזם הוא "MCP שמזכיר ל‑Claude לא לכתוב insecure code", הסיכוי לבידול בר‑קיימא נמוך.

טיעון שני: **business context הוא hard problem ולא magical moat**. כל ארגון מבטא roles, entities, permissions ו‑exceptions באופן אחר. אם onboarding דורש מה‑CTO למפות שעה של domain model לפני שמקבלים value, Free‑First ייכשל. אם המערכת מנסה להסיק הכול אוטומטית, false confidence עלול להיות גרוע מ‑no tool. Cerbos/OPA מראים שהפתרון החזק ביותר לפעמים הוא ארכיטקטוני—להגדיר policy במפורש—לא AI inference. citeturn455525search4turn378583search1

טיעון שלישי: **developer friction הורג security tools**. ה‑VoC כולל examples של AI reviewers שהושבתו בגלל chatter/false positives ושל SAST noise שגרם להחלפת כלים. citeturn802053search26turn802053reddit51 לכן precision ו‑TTV חשובים יותר מכיסוי frameworks.

טיעון רביעי: **Compliance עלול להיות buyer pain אך לא user habit.** evidence work אמיתי, אבל יכול להתכווץ משמעותית לאחר automation ולעיתים מתרכז סביב audits. citeturn494718search2turn494718reddit48 מוצר חינמי המבקש daily developer retention צריך להציל את המשתמש מ‑regression או bug השבוע, לא מה‑audit בעוד שישה חודשים.

טיעון חמישי: **אין הוכחה ש‑"AI-generated" צריך category נפרד לאורך זמן.** בסוף הקוד צריך להיות correct בלי קשר למחבר. provenance של agent יכול להיות useful risk signal, אבל product architecture שמניחה שאפשר לסווג את כל security problem לפי מקור הקוד מסתכנת בהתיישנות.

### דירוג ההזדמנויות

הציון המשוקלל משתמש בדיוק במשקלים שבבקשה; כל הציונים הם judgment אנליטי, לא נתונים מדעיים.

| הזדמנות | Pain 20% | Dissatisfaction 15% | Differentiation 15% | Free adoption 10% | Retention 10% | MVP 10% | Platform durability 10% | Long-term 10% | משוקלל | ביטחון |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| **Multi‑Tenant Authorization Regression Tester** | 9.0 | 8.5 | 8.0 | 8.5 | 9.0 | 7.0 | 8.0 | 8.5 | **8.4** | בינוני‑גבוה |
| **Executable Security/Policy Invariant Harness** | 8.5 | 8.0 | 8.5 | 8.0 | 9.0 | 6.5 | 8.0 | 8.5 | **8.1** | בינוני |
| **Security Spec‑to‑Code Drift Verifier** | 7.5 | 7.5 | 8.0 | 8.5 | 8.5 | 7.5 | 6.5 | 7.5 | **7.7** | בינוני |
| Privacy/Data‑Flow Regression Guard | 8.0 | 7.5 | 6.5 | 8.0 | 8.5 | 7.0 | 7.0 | 8.0 | **7.5** | בינוני‑גבוה |
| Business‑Logic API Test Generator | 8.0 | 7.5 | 6.5 | 7.5 | 8.0 | 6.5 | 7.0 | 8.0 | **7.3** | בינוני |
| Code‑to‑Control Evidence Layer | 7.0 | 6.5 | 6.0 | 6.5 | 5.5 | 7.5 | 6.5 | 8.0 | **6.6** | גבוה |
| Independent AI PR Assurance Reviewer | 7.5 | 6.0 | 4.5 | 8.5 | 8.0 | 8.0 | 4.5 | 7.5 | **6.7** | גבוה |
| Pre‑Generation MCP Guardrails | 7.0 | 6.5 | 3.5 | 9.0 | 7.0 | 9.0 | 3.0 | 6.5 | **6.3** | גבוה |
| SOC‑2 Compliance PR Reviewer | 6.0 | 6.5 | 4.0 | 7.0 | 5.5 | 8.0 | 4.5 | 6.5 | **5.9** | גבוה |

הפער בין שלוש הראשונות קטן מכדי להצדיק החלטת build. רק הראשונה מקבלת מבחינתי **basis מספיק ל‑hands‑on validation מיידי**; השנייה והשלישית ראויות ל‑discovery, לא commitment.

**Product Brief — Multi‑Tenant Authorization Regression Tester.** הבעיה: צוותי B2B SaaS משנים APIs, DB queries ו‑RLS בתדירות גבוהה, ו‑AI agents מגדילים change volume; existence של middleware/RLS אינו מוכיח שאין cross‑tenant path. עדויות anecdotal סביב RLS, production gaps ו‑pentest misses תומכות בכאב, בעוד Escape/Cerbos/OpenFGA מוכיחות שגם השוק מכיר בחומרת authorization/business logic. citeturn802053reddit54turn802053reddit27turn455525search3turn455525search4 המשתמש הראשוני: founder/CTO או senior engineer של multi‑tenant B2B SaaS קטן‑בינוני, לא compliance manager. ה‑JTBD: "לפני שאני ממזג change של agent, הוכח לי שמשתמש מ‑Tenant A עדיין לא יכול לקרוא/לעדכן משאב של Tenant B." ה‑MVP: CLI מקומי שמקבל base URL או test command, שני test identities/tenants ו‑resource discovery קטן; הוא מייצר matrix של actor×resource×action, מנסה 5–10 cross‑tenant/privilege cases ושומר regression test. First value בתוך חמש דקות על template Supabase/Postgres/Next.js אחד. בידול: narrow behavioral oracle, לא LLM review; output הוא reproducible failing test. moat אפשרי בעתיד: corpus של authorization failure patterns, framework adapters ו‑historical policy graph. הניסוי המפריך: להריץ אותו מול Escape, Pynt, Lovable native scan ו‑manual integration tests על אותו benchmark. אם tools קיימים משיגים recall/precision דומים עם setup דומה—לא לבנות.

**Product Brief — Executable Security/Policy Invariant Harness.** הבעיה: `AGENTS.md`, Kiro specs, OpenSpec, policy docs ו‑PRDs מבטאים intent אבל אינם proof. GitHub Spec Kit וקירו כבר מעבירים development ל‑spec-driven workflows, בעוד current security tooling מתמקד בעיקר findings. citeturn530018search21turn530018search28 המשתמש: AI‑intensive engineering team עם 3–10 "never break" rules. ה‑JTBD: "הפוך את חמש ההבטחות הקריטיות של האפליקציה לבדיקות שרצות אחרי כל agent change." ה‑MVP: YAML/Markdown קטן כגון `tenant_isolation`, `no_pii_logs`, `approved_dependencies_only`, `auth_required`, `retention_max_days`; engine ממפה כל invariant ל‑best available verifier—Semgrep rule, SQL/RLS probe, HTTP test או shell test. LLM יכול להציע verifier אך אינו מחליט pass/fail כאשר אפשר להימנע מכך. First value: detect seeded regression אחד ב‑demo repo. differentiation: orchestration around **proof artifacts**, לא scanner חדש. סיכון: עלול להידרדר ל‑thin wrapper מעל tools קיימים. ניסוי הפרכה: לבדוק האם 10 teams פשוט כותבים tests/rules בעצמם בתוך פחות מ‑15 דקות; אם כן, לא חברה.

**Product Brief — Security Spec‑to‑Code Drift Verifier.** הבעיה: spec-driven development מייצר requirements/design artifacts, אך spec והקוד יכולים לסטות זה מזה. Kiro מפעילה requirements→design→tasks; OpenSpec מגדיר proposal/spec/design/tasks; Spec Kit מייצר agentic SDD workflow. citeturn530018search13turn530018search18turn530018search25 המשתמש: tech lead של צוות AI-heavy. ה‑JTBD: "אחרי שה‑agent שינה קוד, הראה אילו security/business claims כבר אינן מוכחות." ה‑MVP: parse של 3–5 structured assertions מ‑spec + diff analysis + test linkage, לא full architecture graph. הערך צריך להופיע כ‑PR comment עם "claim → evidence → status". בידול פוטנציאלי הוא persistent traceability, לא generation of another spec. סיכון platform עצום: GitHub/Kiro/Qodo/Apiiro יכולים להוסיף את זה. moat אפשרי רק אם verifier corpus/evidence graph נהיה קשה לשחזור. ניסוי הפרכה: 10 repos עם Kiro/Spec Kit/OpenSpec; אם users אינם שומרים specs מעודכנים או לא אכפת להם מה‑drift, לעצור.

## Free‑First, Hands‑On Benchmark, Customer Discovery ותוכנית פעולה

### Free‑First distribution

| מודל | Distribution | חסם/TTV | אמון/פרטיות | Virality | Retention | התאמה |
|---|---|---|---|---|---|---|
| **OSS local CLI** | GitHub/Homebrew/npm/pip | נמוך מאוד; <5 דק אפשרי | הגבוה ביותר אם code לא יוצא | בינונית | גבוה אם CI | **הכי טוב להתחלה** |
| **GitHub Action** | Marketplace/repo copy-paste | נמוך | דורש token/repo context | גבוהה דרך badges/checks | גבוה | **מצוין אחרי CLI** |
| GitHub App | Marketplace | הרשאות repo יוצרות friction | trust hurdle | גבוהה | גבוה | שלב שני |
| MCP server | agent ecosystem | setup קל | security surface נוסף | גבוהה כרגע | בינוני | adapter, לא core |
| Claude/Codex Skill | marketplace/community | קל מאוד | תלוי agent | גבוהה | בינוני | acquisition channel |
| IDE extension | extension store | install פשוט, maintenance גבוה | local אפשרי | בינונית | בינוני | לא first wedge |
| Web scanner | URL/repo | TTV מצוין | private-code friction | גבוהה | נמוך | demo/top‑of‑funnel |
| PR reviewer | automatic after install | medium permissions | code access needed | גבוהה | גבוה | רק אחרי precision proof |
| SDK | integration burden | גבוה | control גבוה | נמוכה | גבוה מאוד | later |
| Free SaaS | signup + integration | medium | trust/procurement | בינונית | medium-high | לא לפני local proof |
| Public security report | zero/low | נמוך | public repos only | גבוהה | נמוך | growth artifact |
| **Local CLI + generated test committed to repo** | minimal | נמוך | חזק | בינונית | **גבוה מאוד** | **best product loop** |

ההמלצה היא **OSS/local-first CLI + GitHub Action**, עם MCP/Skill כ‑adapter. SkillTotal היא precedent שימושי: local, no account, no telemetry, no LLM, CLI + Claude plugin + Action + MCP, וה‑project מפרסם גם methodology ו‑limitations. citeturn529903search1 לא צריך להעתיק את security domain; צריך להעתיק את adoption ergonomics.

10 המשתמשים הראשונים צריכים להגיע מ‑hands-on founder outreach ל‑multi‑tenant SaaS teams שכבר משתמשים ב‑Claude/Cursor/Codex, עם הצעה אחת: "תן לי repo test/demo ו‑5 דקות; נראה אם נוכל להפיק test שמונע cross‑tenant regression." 100 המשתמשים הראשונים יכולים להגיע מ‑open-source templates ל‑Supabase RLS, Postgres, Next.js/FastAPI + GitHub Action ו‑public benchmark. 1,000 דורשים productized adapters, community‑contributed invariant packs ותוצאה שניתן לשתף ב‑PR. אין למדוד success ב‑stars או signups אלא ב‑**installed → first verified result → recurring runs → custom invariant → dependency**.

הגדרות המדידה המוצעות: registration אינו activation; trial הוא לפחות run אחד; **active** הוא ≥3 runs בשבועיים או לפחות 3 PRs; **retained** הוא run בשבוע במשך ארבעה שבועות; **dependent** הוא repo שבו custom invariant/test הפך ל‑CI או check קבוע לפחות ארבעה שבועות. Free usage אינו willingness to pay; WTP ייבחן רק מאוחר יותר באמצעות שאלות replacement/budget, בקשות enterprise features או willingness to allocate engineering time—בלי לגבות תשלום בשלב זה.

### תוכנית Hands‑On — לא בוצעו בדיקות בפועל במחקר זה

אין לייחס את הטבלה לתוצאות benchmark; זו **תוכנית בדיקה בלבד**.

| כלי | התחלה/Prerequisites | Free? | מה לבדוק | מה יפריך אותנו |
|---|---|---|---|---|
| heyGRC | GitHub App + repo/PR; agent plugin אופציונלי. citeturn410963search9turn410963search27 | trial/free limit | האם מזהה auth/RLS/PII policy regression; setup/TTV | אם review app-aware ומדויק מספיק |
| Semgrep CE/Guardian | CLI/rules; Guardian לפי plan/access. citeturn361319search14turn361319search17 | CE כן | כמה invariants אפשר לכתוב כ‑rule פשוט | אם רוב ה‑MVP הוא למעשה 10 rules |
| Aikido MCP | connect coding agent/repo. citeturn361319search0 | יש free entry | generation→PR coverage, fix/rescan | אם catches same ground truth |
| HoundDog | local/CI privacy scanner. citeturn410963search21 | scanner free | PII logs, API oversharing/dataflow | אם privacy opportunity fully covered |
| Escape | connect API/app target authorized test env | trial/access לפי offering | business logic, authz, tenant boundaries | אם detects all target cases fast |
| Pynt | existing API traffic/tests/Postman helpful. citeturn645991search1turn645991search15 | free path available | reuse functional tests, auth/API logic | same |
| CodeRabbit | GitHub PR integration | plan/free public options | diff vs deep scan, architecture context, FP | if independent review already adequate |
| Cerbos | local PDP/policies | OSS | express same auth invariant explicitly | if adopting PDP is easier than verifier |
| GitHub CodeQL/Copilot | GitHub repo | public/free/plan-dependent | generic vulns vs business logic | if native coverage matches new tool |
| Lovable/Replit native scan | demo app in each platform | product account | RLS/auth/security profile/native autofix | if platform catches seeded regressions reliably |

ה‑benchmark צריך להיות public/reproducible, בבעלותכם בלבד. Repo אחד יכול להיות B2B SaaS קטן עם Postgres/Supabase, REST/GraphQL API, שני tenants, admin/member roles ו‑PII. לכל variant מכניסים regression יחיד ידוע: cross‑tenant read; missing route auth; permissive RLS; PII in logs; API oversharing; missing negative authorization test; removal of an auth middleware; unapproved SDK; retention violation; committed secret; spec/code mismatch; ו‑AI-generated change שמחזיר vulnerability שכבר תוקנה.

לכל tool יש למדוד: `TP / seeded vulnerabilities`, `FP / findings`, precision, recall, install minutes, configuration minutes, time‑to‑first‑actionable finding, whether fix is correct, whether re‑scan proves fix, whether finding identifies root cause, whether it understands roles/tenants rather than generic patterns, whether test remains useful after next change, וכמה code/data leaves the machine. אל תשתמש ב‑aggregate score בלבד; authz, privacy, secrets ו‑supply chain הם classes שונים.

Go/No‑Go טכנולוגי ראשוני ל‑Authorization Tester: לפחות **70% recall** ב‑10–20 deliberately seeded authz/tenant cases ו‑**≥80% precision** בתוך ה‑narrow supported stack; median setup פחות מחמש דקות ל‑template supported; fix verification deterministic; ובמבחן head‑to‑head חייב להיות לפחות class משמעותי אחד שבו native/commodity tools אינם נותנים אותה תוצאה באותו friction. אלה thresholds ל‑discovery, לא SLA.

### Customer Discovery

סדר הראיונות המוצע הוא 6 founders/CTOs של multi‑tenant B2B SaaS שמשתמשים חזק ב‑AI coding; 4 senior/staff engineers מאותם סוגי צוותים; 3 AppSec/DevSecOps; 2 privacy/compliance/vCISO; 2 SOC 2 auditors; ו‑2 vibe coders שבנו production app—19 ראיונות. הסיבה להתחיל ב‑builders ולא auditors היא שהשאלה המרכזית היא daily product pull, לא audit pull.

במקום להציג רעיון ולבקש feedback, שאלו: “ספר לי על הפעם האחרונה ששינוי בקוד שבר הרשאה”; “איך אתם בודקים היום שמשתמש מארגון A לא רואה מידע של B?”; “תראה לי את test האחרון שמכסה authorization”; “מתי לאחרונה AI agent שינה auth/RLS/query?”; “מה אתם עושים לפני merge?”; “איזה security finding התעלמתם ממנו לאחרונה ולמה?”; “איזה rule קיים ב‑AGENTS.md/Cursor rules אבל אי אפשר להוכיח שהוא נאכף?”; “מה עשיתם בפעם האחרונה שמבקר ביקש evidence על change/access control?”; “כמה פעמים בחודש אתם משנים authorization/data model?”; “איזה כלי ניסיתם והפסקתם להשתמש בו?”; “מה היית צריך להסיר מה‑workflow כדי להוסיף check חדש?”; “אם הייתי נותן לך CLI חינמי היום, על איזה repo אמיתי היית מוכן להריץ אותו השבוע?”

Commitment signal חזק הוא לא “נשמע מגניב”, אלא user שמוכן: לתת demo repo או staging target מורשה; לנסח invariant אמיתי; להתקין CLI בעצמו; לפתוח issue על false positive; להוסיף generated test ל‑CI; ולהמשיך להריץ אותו בלי תזכורת.

Go ל‑Hypothesis I אם לפחות 6 מתוך 10 צוותי multi‑tenant ראשונים יכולים לתת דוגמה אמיתית מהחודשים האחרונים ל‑authz/RLS/isolation regression או manual fear-driven testing; לפחות 5 מתקינים free CLI על repo שלהם; לפחות 3 שומרים generated test ב‑CI; ו‑≥60% מה‑activated repos חוזרים לפחות שלוש פעמים תוך שבועיים. No‑Go אם רובם אומרים שה‑authorization centralized ומכוסה היטב ב‑Cerbos/OpenFGA/tests; אם רק 2/10 מוכנים להתקין tool חינמי; אם native scanners מזהים אותם defects באותו precision; או אם configuration של ground truth לוקחת יותר זמן מלכתוב test ידנית.

### תוכנית פעולה לימים הקרובים

**ימים 1–7:** אל תבנו SaaS, dashboard, ledger או framework mapping. בנו benchmark repo ואת 12 regressions בלבד. התקינו בפועל 6 כלים: Semgrep, HoundDog, Pynt, Escape, Aikido ו‑heyGRC/CodeRabbit. רשמו raw findings ו‑TTV. במקביל ערכו 5 ראיונות עם AI-heavy multi‑tenant founders. מטרת השבוע: לגלות אם authz/business invariants הם באמת blind spot.

**ימים 8–14:** אם הפער שרד, בנו CLI חד‑פעמי שתומך stack אחד בלבד—למשל Supabase/Postgres + HTTP API. קלט: שתי identities, שני tenant IDs ו‑endpoint spec קטן. פלט: 5–10 adversarial tests + JUnit/SARIF. תנו ל‑5 interviewees להתקין. אל תוסיפו compliance. מדדו setup, precision, repeat run ו‑whether they commit generated tests.

**ימים 15–30:** רק אם ≥3 צוותים ממשיכים להריץ מרצונם, הוסיפו GitHub Action, history baseline ו‑`invariants.yaml`. לאחר מכן הוסיפו **optional evidence metadata**: איזה invariant נבדק, against what commit, מה היה result ומי אישר override. רק בשלב הזה בדקו mapping משני ל‑SOC 2/ISO—not as UI primary. במקביל השלימו 15–20 interviews והשוו benchmark מחדש ל‑platform-native security.

## שאלות פתוחות, מגבלות ומקורות מכריעים

המחקר לא מוכיח עדיין שצוותים ישנו workflow בשביל invariant verifier. הוא גם לא מוכיח שה‑invariant extraction יכול להיות מדויק מספיק, שה‑MVP יכול להגיע ל‑<5 דקות על codebase אמיתי, או ש‑cross‑tenant authz הוא pain תכוף מספיק מחוץ ל‑B2B SaaS. אלה שלושת הסיכונים הגדולים ביותר שיש לבדוק בעולם האמיתי.

לא ביצעתי התקנות או scans של המוצרים, ולכן כל הערכת precision/recall עתידית היא hypothesis בלבד. לא כל pricing/adoption number נמצא ממקור ראשוני, ולכן השמטתי מספרים במקום להשלים אותם. VoC מ‑Reddit/HN/GitHub הוא qualitative discovery corpus ולא sample מייצג; במיוחד anecdotes על Lovable/RLS ו‑AI-generated incidents צריכים להיבדק ולא להפוך ל‑market statistics. בקשת המחקר עצמה דורשת במפורש להפריד facts, vendor claims, evidence ו‑hypotheses ולהימנע מהצגת שילוב features כבידול; זה היה עקרון העבודה כאן. fileciteturn1file1

יש גם שינוי תחרותי מהותי שצריך לעקוב אחריו מדי שבוע: רכישת Cursor על ידי SpaceX, כניסת Vanta/Pillar ל‑AI security, הרחבת Semgrep/Aikido/Apiiro/Endor/GitGuardian, ו‑native security של builders. citeturn363188search0turn363188search2turn220074search30turn220074search7 משמעות הדבר היא ש‑platform risk אינו threat עתידי תיאורטי אלא כבר חלק מה‑market design.

לשאלת המחקר המרכזית, התשובה הנוכחית היא לכן:

**לא הייתי מקים "AI Compliance PR Gate", "MCP guardrail" או "SOC 2 coding assistant". הייתי בודק קודם מוצר חינמי, local‑first, שמוכיח באופן executable ש‑business/security invariants קריטיים לא נשברו על ידי change—ומתחיל ב‑multi‑tenant authorization כ‑wedge צר.** המשתמש הראשון הוא founder/CTO או senior engineer של B2B SaaS רב‑דיירים המשתמש באופן אינטנסיבי ב‑coding agents. הבעיה הספציפית היא לא "AI כותב קוד לא מאובטח" אלא: **"אני לא יכול להוכיח במהירות ששינוי אוטומטי לא שבר boundary עסקי שה‑scanner הגנרי אינו מכיר."**

הקיים אינו מספיק באופן פוטנציאלי משום שכל משפחת כלים מחזיקה רק חלק מה‑truth: static scanners מזהים patterns; reviewers reasoning; policy engines אוכפים policy שכבר נוסח; pentesters בודקים behavior; spec tools מחזיקים intent; ו‑GRC/evidence systems מתעדים תוצאה. citeturn361319search14turn455525search4turn455525search3turn530018search25turn410963search26 הבידול שיש לו סיכוי להיות מהותי הוא **closed loop של domain invariant → executable oracle → adversarial verification → persistent regression test → cryptographically attributable evidence**, תוך שימוש בכלים קיימים במקום להחליפם.

אבל גם הכיוון הזה עדיין **אינו thesis מאומת**. Escape/Pynt/Cerbos/native platforms עלולים להראות שהפער קטן מכפי שנראה. אם benchmark משותף ו‑10–15 ראיונות מראים שהפתרון הקיים מספיק, או שמפתחים מעדיפים פשוט לכתוב integration tests ידנית, צריך לדחות אותו. זה יהיה תוצר Discovery טוב יותר מאשר לבנות בכוח חברה סביב SOC 2.

המקורות הראשוניים המכריעים למחקר כוללים תיעוד heyGRC על GitHub App, permissions, agent plugins ו‑pricing; תיעוד Kosli על policy/evidence; Probo OSS; Aikido MCP; Semgrep Guardian/CE; Cerbos; Escape; Pynt; GitHub, Cursor, Lovable, Replit ו‑Base44; וכן GitHub Spec Kit, Kiro, OpenSpec, SkillTotal, GitGuardian, Endor Labs ו‑Apiiro. citeturn410963search4turn410963search19turn410963search31turn361319search0turn361319search17turn455525search4turn455525search3turn645991search1 citeturn929649search0turn728758search10turn929649search6turn929649search10turn728758search3 citeturn530018search25turn530018search13turn530018search12turn529903search1turn220074search4turn220074search19turn220074search31