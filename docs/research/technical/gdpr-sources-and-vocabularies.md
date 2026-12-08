Status: draft
Date: 2026-12-08
Ticket: [#7 GDPR sources and machine-readable privacy vocabularies](https://github.com/danielrispler/appintel/issues/7)

# GDPR sources and machine-readable privacy vocabularies

This is an engineering sort of sources and articles for building a requirements pack. It is not legal advice, and nothing here claims that an application is, or can be certified as, GDPR compliant.

Labels: **[verified]** (read in the primary source, path or URL given), **[vendor claim]**, **[assumption]**, **[proposal]**.

## Short answer

1. **Legal text.** The Publications Office serves the GDPR in XHTML and Formex XML with stable ELI and CELEX identifiers. We can pull it without EUR-Lex's website, which blocks scripted clients. The article, paragraph and recital ids are stable enough to key requirements on. Reuse is allowed under the Commission's CC BY 4.0 policy, but only the Official Journal text is authentic.
2. **Vocabularies.** W3C DPV 2.3 (with its EU GDPR extension) is the only maintained machine-readable source. It covers legal bases, data subject rights, principles, breach, DPIA and transfers as concepts. It models these as taxonomies and does not model obligations with applicability conditions, and it has no concepts for Arts. 25, 30 or 32. GDPRtEXT gives the text as RDF with per-clause ids, but it has had no commit since 2020-03-31. Use DPV as a naming and tagging vocabulary, not as a rule source.
3. **Guidance.** EDPB guidelines are reusable with attribution (EDPB copyright page). The CNIL developer guide is the one regulator document written for developers, with 16 sheets and a GPLv3 plus Etalab Open Licence 2.0 grant. It has had no commit since 2021-10-06.
4. **Existing catalogues.** I found no maintained open catalogue of GDPR obligations with applicability conditions. CISO Assistant's GDPR library is the regulation text as a flat checklist (no conditions) under a repository AGPLv3 licence. An OSCAL GDPR catalogue exists only in an unvetted single-author repository. The NIST OSCAL content repository has no GDPR content.
5. **Sorting.** Of the 99 articles, roughly a dozen can be tested largely from code, configuration or runtime. About 35 need declared business context first, and most of the rest are organisational, supervisory or procedural, with a human or legal judgment as the only test (table below).

**Recommendation.** Build the pack's own obligation catalogue by hand, keyed to ELI/article/paragraph ids from the Publications Office XHTML. Tag each requirement with DPV concept IRIs, which adds interoperability at little cost. Take CNIL sheets and EDPB guidelines as the reading source for what "evidence" means per requirement. Do not adopt a third-party obligation catalogue.

## 1. Question

Which authoritative GDPR sources and machine-readable vocabularies can the requirements pack be built from, what does each cover, and on what terms may it be reused? (Ticket #7.)

## 2. Alternatives considered

| Candidate | Role | Verdict |
|---|---|---|
| Publications Office XHTML/Formex of Reg. 2016/679 | Legal text, ids | Use as the text source |
| W3C DPV 2.3 + EU GDPR extension | Concept vocabulary | Use for tags and naming |
| GDPRtEXT | GDPR as RDF + SKOS glossary | Do not depend on; DPV supersedes for concepts (see section 4) |
| EDPB guidelines | Interpretation | Reading source, cited per requirement |
| CNIL developer guide | Developer-facing measures | Reading source for evidence ideas |
| CISO Assistant GDPR library | Text as checklist | Not a rule catalogue; licence caveats |
| OSCAL GDPR catalogue (grcwarlock) | Text in OSCAL | Unvetted; do not adopt |
| SCF STRM GDPR mapping | Control crosswalk | Licence unclear; skip for now |
| NIST oscal-content | OSCAL examples | No GDPR content; use only for OSCAL format questions |

## 3. Official GDPR text (EUR-Lex / Publications Office)

- **Identifiers.** CELEX 32016R0679; ELI `http://eur-lex.europa.eu/eli/reg/2016/679/oj` (cited as the source by GDPRtEXT: `GDPRtEXT/gdpr.ttl`, `dcterms:source`) and per-article ELIs such as `https://eur-lex.europa.eu/eli/reg/2016/679/art_13/oj` (used in `dpv/2.3/legal/eu/gdpr/eu-gdpr.ttl`). [verified]
- **Formats I retrieved.** `curl` against the Publications Office resolver, 2026-12-08:
  `GET https://publications.europa.eu/resource/celex/32016R0679` with `Accept: application/xhtml+xml` and `Accept-Language: eng` returned 806,864 bytes (sha256 prefix `962539af03738bf5`). It redirects to `cellar/3e485e15-11bd-11e6-ba9a-01aa75ed71a1.0006.03/DOC_1`, `Last-Modified: 2025-02-05`. The XHTML carries a header comment "converter_version:9.16.1 ... generated_on:20241211-1357 ELI version:0.2". [verified]
  With `Accept: application/zip;mtype=fmx4` it returned a 90,312-byte Formex 4 zip (`L_2016119EN.01000101.xml`, with `ARTICLE IDENTIFIER="001"` style ids). [verified]
- **Structure.** The XHTML has 99 `id="art_N"` elements, 173 `id="rct_N"` recitals, and paragraph ids such as `001.001`. Article titles used in section 8 were extracted from it. [verified]
- **Blocked route.** `https://eur-lex.europa.eu/...` answered `curl` with HTTP 202 and an AWS WAF JavaScript challenge, so EUR-Lex pages cannot be fetched by a script. I did not try to bypass it. The Publications Office resolver above worked without any challenge. [verified] Whether the resolver is a supported bulk interface (rate limits, terms) is not confirmed. [unverified]
- **Reuse terms.** The Commission's legal notice (https://commission.europa.eu/legal-notice_en) states that reuse follows Decision 2011/833/EU, EU-owned content is CC BY 4.0 ("provided appropriate credit is given and changes are indicated"), third-party material may need extra clearance, and only the Official Journal is authentic, so online copies "may not exactly match" the adopted text. I could not open the EUR-Lex legal notice itself (WAF), so the application of this policy to EUR-Lex specifically is [assumption], though standard. Note: this was read through a summarising fetch tool, not the raw page. [verified with that caveat]
- **Limits.** Text only. The Regulation has no applicability conditions in machine form; they are in prose (for example Art. 2, 3, 30(5), 37(1), 35(3)).

## 4. Machine-readable vocabularies

### W3C DPV (Data Privacy Vocabulary)

- **Source.** `https://github.com/w3c/dpv`, commit `689d32c0f7c571d32f7f8635ae548fcc1c3ff695` (2026-11-18), shallow clone, read only. Version 2.3 (`2.3/dpv/dpv.ttl`: `owl:versionInfo "2.3"`). [verified]
- **Licence.** `LICENSE.md` points to the W3C Software and Document licence (2023): copy, modify and distribute for any purpose with notice and a statement of changes. README says contributors provide work under it. [verified]
- **Formats.** Each module is published as TTL, RDF/XML, JSON-LD, N3, OWL (`*-owl.*`), CSV and HTML (`2.3/legal/eu/gdpr/`). [verified]
- **Size.** `dpv.ttl` 1,176 `skos:Concept` matches, `tech.ttl` 194, `pd.ttl` 234, `eu-gdpr.ttl` 268 (counts of the string `skos:Concept`, an approximation of concept count). [verified, approximate]
- **GDPR extension** (`2.3/legal/eu/gdpr/`, modules `compliance`, `data_breach`, `data_transfers`, `dpia`, `entities`, `legal_basis`, `legal_basis_special`, `legal_basis_data_transfer`, `legal_basis_rights_mapping`, `principles`, `proportionality`, `purpose_compatibility`, `rights`, `rights_impacts`, `rights_justifications`): concept IRIs for the A6 legal bases (`eu-gdpr:A6-1-a`...), A7 consent, A9, rights A13-A22, A45/A46/A49 transfer tools, A77-A79, the seven Art. 5 principles plus accountability (`eu-gdpr:LawfulnessPrinciple` ... `AccountabilityPrinciple`), and classes for breach notification, DPIA outcomes and breach reports. Only these article ids appear as `eu-gdpr:A<n>`: 6, 7, 9, 12-22, 45, 46, 49, 77, 78, 79. [verified]
- **Not covered as concepts:** I found no `eu-gdpr:A25`, `A30`, `A32`, `A33`, `A34` or `A35` article-level concept in `eu-gdpr.ttl`. DPIA and breach appear as process and outcome classes instead. [verified by grep; the module list may express them under other names]
- **Beyond the GDPR extension.** Core DPV has purposes, processing operations, personal data categories (`pd`), technical and organisational measures (`tech`), risk, justifications, and guides for ROPA, DPIA and breach (`guides/gdpr-ropa.html`, `gdpr-dpia.html`, `gdpr-data-breach.html`). The tech measures taxonomy is the closest thing to a vocabulary for "evidence of a control". [verified by directory; contents of `tech` not read in depth]
- **Obligations.** DPV models concepts and rights and their exercise. A grep for applicability-style properties (`isApplicableFor`, `hasApplicab`) in `eu-gdpr.ttl` returned 2 hits. I did not find obligation-with-condition rules (for example "if X then Art. 30 records are required"). [verified by grep; shallow]
- **Maintenance.** Last commit 2026-11-18, version 2.3 with older versions 1.0-2.2 kept side by side. [verified]
- **Risk.** The rights and justification classes encode the DPVCG's modelling of the articles, not the legal text. A requirement should cite the article, not only a DPV IRI. [proposal]

### GDPRtEXT

- **Source.** `https://github.com/coolharsh55/GDPRtEXT`, commit `b7bbb4ed02f0eefc0f5c19534444db97eeb640aa` (2020-03-31). [verified]
- **Content.** `gdpr.ttl` (and `.rdf`, `.json`, `.jsonld`, `.n3`, `.nt`, `.owl`, `.xml`, `.html`) encode the English text with an id per clause: 99 article resources and ids like `gdpr:article13-1` typed `eli:LegalResourceSubdivision`, with `dcterms:source` the ELI of the Regulation. `docs/ontology.ttl` is a SKOS glossary of terms linked to clauses, ontology `owl:versionInfo 0.7`. Paper: ESWC 2018, https://doi.org/10.1007/978-3-319-93417-4_31. [verified]
- **Licence.** README states CC-BY-4.0. I did not find a LICENSE file in the clone; the claim rests on the README. [verified (README), no standalone licence file seen]
- **Limits.** Text as of 2018, no commits since 2020, no obligations or conditions. Its value is already covered by the Publications Office ids, so it is optional. [verified for dates; the last clause is a proposal]

### Other

- No other maintained GDPR ontology with obligations or legal bases turned up. I did not search academic ontologies (for example GDPRov, PrOnto, GConsent) beyond DPV and GDPRtEXT, so this is a gap, not a negative. [unverified]

## 5. Regulator guidance

### EDPB

- **Reuse.** https://www.edpb.europa.eu/copyright_en: reuse "authorized for commercial and non-commercial purposes" if the source is acknowledged, the meaning is not distorted and the EDPB is not held liable. [verified]
- **Listing page not machine-readable here.** The "guidelines, recommendations, best practices" URL redirects to the public consultations page, so I could not list all final guidelines from one page. The entries below come from individual EDPB pages or search results. [verified where the URL is a document page, otherwise noted]

| Guideline | Relevant to | Status found |
|---|---|---|
| 4/2019 Art. 25 data protection by design and by default | Arts. 25, 5 | v2.0, 20 Oct 2020, EDPB page https://edpb.europa.eu/our-work-tools/our-documents/guidelines/guidelines-42019-article-25-data-protection-design-and_en [verified] |
| 07/2020 concepts of controller and processor | Arts. 4, 24, 26, 28 | v2.1, 7 Jul 2021 (search result, EDPB PDF URL) [verified via search listing] |
| 01/2022 right of access | Arts. 12, 15 | v2.1, 28 Mar 2023 (search result) [verified via search listing] |
| 9/2022 personal data breach notification | Arts. 33, 34 | consultation draft 10 Oct 2022; final adoption date not found [unverified] |
| 05/2020 consent | Arts. 4(11), 6, 7 | current adoption date not found [unverified] |
| 3/2018 territorial scope | Art. 3 | not found in my searches [unverified] |
| 05/2021 interplay of Art. 3 and Chapter V | Arts. 44-49 | final, 2023 (one source says 2024) [conflicting, unverified] |
| 03/2022 deceptive design patterns | Arts. 5, 12, 25 | final 24 Feb 2023 [search result, unverified] |
| 2/2023 technical scope of Art. 5(3) ePrivacy | cookies, device access (ePrivacy, not GDPR) | v2.0, 7 Oct 2024 [search result] |

Newer EDPB items visible on the consultations page: Guidelines 02/2026 anonymisation, 03/2026 web scraping for generative AI, 04/2026 fines, templates for DPIA and breach notification (consultation, https://www.edpb.europa.eu/public-consultations_en). These are drafts under consultation at the time of reading. [verified for existence and titles]

Task for a follow-up: pin each final guideline to its EDPB document page and PDF with version and date before citing it in a requirement.

### CNIL GDPR developer guide

- **Source.** `https://github.com/LINCnil/GDPR-Developer-Guide`, commit `ee71299c282e020e87533b6e176a37744fdca368` (2021-10-06). The French version (`LINCnil/Guide-RGPD-du-developpeur`) is stated to be the authentic one; I did not clone it. [verified from README]
- **Content.** 16 sheets: identify personal data; prepare your development; secure environment; source code; architecture; secure websites/apps/servers; minimise collection; user profiles; libraries and SDKs; code quality and documentation; testing; inform users; people's rights; retention periods; legal basis in implementation; analytics. Example evidence-type advice in sheet 7: purge mechanisms at end of retention, retention per data category, minimise log data. The sheets cite few article numbers (only Arts. 6, 9 and 29 appear), so each needs manual mapping to articles. [verified]
- **Licence.** `LICENSE` is GPLv3. README says the guide is published under GPLv3 and under Etalab Open Licence 2.0 (stated compatible with CC BY 4.0 FR). Prose guidance under GPLv3 is awkward for copying text; the Etalab licence is the practical route, with attribution. [verified from README and LICENSE; legal effect of the dual grant is [assumption]]
- **Limits.** Its own README says the practices are not exhaustive or prescriptive. Last commit 2021, so check against newer CNIL material (for example the CNIL cookie and tracker recommendations) before relying on it. [verified for the first, assumption for the second]

## 6. Existing catalogues and crosswalks

- **CISO Assistant GDPR library.** `https://github.com/intuitem/ciso-assistant-community`, commit `8ea0457af6369ca2e849853f04f7017475b2eaab`; files `backend/library/libraries/gdpr.yaml` (19,097 lines, `publication_date: 2025-09-24`, `copyright: European Union law`, 287 `assessable: true` nodes) and `gdpr-checklist.yaml` (the gdpr.eu checklist; its `copyright` field embeds the gdpr.eu terms of service by Proton Technologies AG, so do not reuse that file). The `gdpr.yaml` library is recitals and articles as a requirement tree, with translations, with no applicability conditions that I found. The repo is AGPLv3 outside `enterprise/` (`LICENSE.md`); whether an AGPL licence attaches to the library data, versus EU-law text, is not stated. [verified for content; legal effect assumption]
- **OSCAL.** `usnistgov/oscal-content`, commit `f0de6d8d8c059d374f15e0ae07508d82e370fc1d` (2026-10-22): `nist.gov/` holds AI100-1, CSF, SP800-171/172/218/53 only; no GDPR. [verified] A third-party repo, `grcwarlock/oscal-catalog-library`, commit `ea49c4c05c8c62098b3766fd8f26b862fb5181f4`, MIT per the GitHub API, lists a `gdpr-oscal/` catalogue in OSCAL 1.1.2 among 14 frameworks. I read only its README, not the catalogue. Single author, unvetted. [verified for existence; quality unverified]
- **SCF (Secure Controls Framework).** Publishes an STRM mapping PDF for GDPR (`content.securecontrolsframework.com/strm/scf-strm-emea-eu-gdpr-2016.pdf`). Licence statements conflict across sources (CC BY 4.0 on one page, CC BY-ND 4.0 for the commercial licence on another; the GitHub repo has no licence field, README says "free via Creative Commons"). Not adopted. [conflicting; unverified]
- **OpenCRE** (`OWASP/OpenCRE`, repo licence CC0-1.0 per GitHub API, commit `2402133d177e7a86a88ef5862cb87882b55e8606`): I did not confirm that it carries GDPR content. [unverified]
- **Gap.** None of these gives "if the application does X, Article Y applies and requires Z". That layer must be authored. [assumption, based on what I read]

## 7. Implementation notes for the pack

- **Key.** Use ELI/article/paragraph keys (for example `reg/2016/679/art_33/par_1`) plus the XHTML `id` (`art_33`, `033.001`), and pin the CELLAR manifestation (`...0006.03/DOC_1`, last modified 2025-02-05) used. [proposal]
- **Tags.** Add DPV IRIs only where DPV has a matching concept (legal bases, rights, principles, transfer tools, breach, DPIA); leave others untagged rather than inventing IRIs. [proposal]
- **Reusable as is:** XHTML/Formex text (CC BY 4.0 with attribution), DPV TTL/JSON-LD (W3C licence), EDPB text quotations (attribution). **Needs care:** CNIL text (GPLv3/Etalab), CISO Assistant data (AGPL repo), SCF. **Do not use:** the gdpr.eu checklist file.
- **Epistemics.** Keep requirement text (legal source), interpretation (EDPB/CNIL) and evidence tests (ours) as separate fields so an AI proposal never overwrites the legal source. [proposal, consistent with `AGENTS.md`]

## 8. First sorting of articles

Classes. **E**: evidenceable from an application's code, configuration or runtime (what the engine can observe). **C**: needs declared business context first (roles, purposes, legal basis, jurisdictions, data categories) and then can be partly checked against evidence. **J**: human or legal judgment only (organisational, procedural, legal assessment, or about authorities). This is [proposal], my own reading of the article titles and text in the XHTML above, not a regulator mapping. Verification of the text of each article is [verified] against `gdpr.xhtml`; the class is not.

| Class | Articles | Note |
|---|---|---|
| E (partly) | 5(1)(c)(e)(f), 25, 32, 17, 15, 20, 7(3), 12(3) | Minimisation, storage limitation, security measures (encryption, access control, logging), erasure and export endpoints, consent withdrawal as easy as giving it, response timing. Evidence shows a mechanism exists, not that it is adequate. |
| E | 33(1) technical side, 5(1)(d), 16, 21 | Breach detection and logging hooks, rectification and objection paths. The 72-hour decision itself is J. |
| C | 3, 4, 6, 7(1)(2), 8, 9, 10, 11, 13, 14, 18, 19, 22, 24, 26, 27, 28, 29, 30, 35, 44-46, 49 | Depend on roles (controller or processor), purposes, legal basis, special categories, children, third-country recipients, automated decisions. For example: Art. 13/14 notice content depends on declared purposes and recipients; Arts. 44-49 on declared destinations; Art. 28 on the processor contract; Art. 30 on records. The engine can compare declared against observed, for example an undeclared third-country SDK. |
| C | 2, 12, 23, 87-89 | Scope and national-law carve-outs: need declaration. |
| J | 1, 5(1)(a)(b), 5(2), 6(1)(f) balancing, 9(2) exceptions, 22 lawfulness, 34, 36-43, 47-48 | Fairness, purpose compatibility, legitimate interest balancing, whether a DPIA is required, high-risk threshold for notifying data subjects, DPO appointment and position, codes, certification, BCRs, third-country law conflicts. |
| J (not applicable to an application) | 50-99 (except 77-82 as data subject remedies) | Supervisory authorities, EDPB, procedure, penalties, delegated acts, entry into force. |

Remarks on the sort.
- **Recitals** carry interpretive weight (for example Recital 78 on technical and organisational measures is quoted by the CNIL README) but are not obligations. Keep them as context fields. [verified, `cnil-guide/README.md`]
- **Mixed articles** (5, 6, 9, 22, 25, 32, 33) split across classes at paragraph level. The pack should classify paragraphs, not articles. [proposal]
- **ePrivacy** (cookies, device access) is outside the GDPR but drives much observable web behaviour; EDPB Guidelines 2/2023 cover Art. 5(3). The brief should decide whether the pack covers it. [assumption]
- **Counts.** The summary figures (about a dozen E, about 35 C) are counted from this table and are rough. [proposal]

## 9. Limits and risks

- EUR-Lex website is not scriptable; the Publications Office resolver is the route used, and its terms for bulk use are unconfirmed.
- EDPB guideline final versions and dates were partly taken from search listings, not each EDPB page.
- The DPV GDPR extension's article coverage was checked by grep only.
- GDPRtEXT is stale. CNIL guide last updated 2021. Both may lag current EDPB and CNIL positions.
- The article sorting is one engineer's reading; a lawyer should review before it drives any requirement.

## 10. Remaining uncertainty

1. Bulk-access terms of the Publications Office resolver, and whether EUR-Lex's legal notice applies as read via the Commission page.
2. Exact final EDPB documents and versions for consent, breach notification, territorial scope and Art. 3/Chapter V; these need one pass over each EDPB document page.
3. Whether DPV `tech` and `risk` modules map cleanly onto evidence types the engine can produce (not read in depth).
4. Whether any maintained academic GDPR ontology with obligations exists (not searched).
5. Licence effect of AGPL on CISO Assistant library data, and the SCF licence.
6. Whether the project brief assumes an existing obligation catalogue with applicability conditions: this research found none.

## Sources

- Publications Office resolver, `https://publications.europa.eu/resource/celex/32016R0679` (fetched 2026-12-08)
- https://commission.europa.eu/legal-notice_en
- https://www.edpb.europa.eu/copyright_en
- https://edpb.europa.eu/our-work-tools/our-documents/guidelines/guidelines-42019-article-25-data-protection-design-and_en
- https://github.com/w3c/dpv @ 689d32c, https://github.com/coolharsh55/GDPRtEXT @ b7bbb4e, https://github.com/LINCnil/GDPR-Developer-Guide @ ee71299, https://github.com/usnistgov/oscal-content @ f0de6d8, https://github.com/intuitem/ciso-assistant-community @ 8ea0457, https://github.com/grcwarlock/oscal-catalog-library @ ea49c4c, https://github.com/OWASP/OpenCRE @ 2402133
