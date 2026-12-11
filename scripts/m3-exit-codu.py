"""Score codu's M3 export against the reviewed fixtures (#164, #165).

    python3 -I -B scripts/m3-exit-codu.py FIXTURE_JSON EXPORT_JSON OUT_JSON

FIXTURE_JSON is docs/planning/m3-exit/codu-admissible.yaml as JSON (the
exit script converts it); EXPORT_JSON is codu's `appintel export`. The
fixture is the oracle: this script applies its "HOW #165 SCORES A CHECK"
steps and never accepts a value the derivation does not give. Per check it
reports the run's value, the derived value, spurious items, evidence
errors, whether the required question is present, and the detection misses
(which do not fail the exit, open point O4). There is no numeric score.

What the export carries and what this script reads (#165 report, section 4):
- coverage items: the natural keys a result lists in its coverage
  statement ("<query>: N items (k1, k2, ...)");
- established evidence: the run's claims at supported or verified; the
  personal-data signals, which the evaluation derives from data_field claims
  and does not export as claims, are read from the statements that cite
  them ("by name signal: ...");
- per-item values: the result's children where the check is a whole facet;
  for a check inside an all_of facet only its own value is exported, so the
  item values are derived from the statement's lists.
Exit status 1 when any check is not admissible.
"""
import json
import re
import sys

fixture, export = (json.load(open(p)) for p in sys.argv[1:3])
out_path = sys.argv[3]
run, evaluation = export["run"], export["evaluation"]
claims = [c for c in run["claims"] if c["standing"] in ("supported", "verified")]
questions = evaluation["questions"]


def value_of(claim):
    target = claim["target"]
    return target.get("value") if isinstance(target, dict) else None


def site(claim):
    locator = claim["evidence"][0]["locator"]
    return "%s:%s" % (locator.get("path"), locator.get("sl"))


# Results by check id: (value, statement, children) from the facet that is
# the check, or the facet's child that names it.
results, applicability = {}, {}
for requirement in evaluation["requirements"]:
    applicability[requirement["requirement"]] = requirement["applicability"]
    for facet in requirement["facets"].values():
        if facet["label"] != "all_of":
            results[facet["label"]] = (facet["value"], facet["coverage"]["statement"], facet["children"])
        for child in facet["children"]:
            if facet["label"] == "all_of":
                results[child["label"]] = (child["value"], child["coverage"]["statement"], None)


def items(statement):
    """The natural keys each "<query> found: N items (...)" lists."""
    found = []
    for m in re.finditer(r"found: (\d+) items?(?: \(([^)]*)\))?", statement):
        keys = [k for k in (m.group(2) or "").split(", ") if k]
        assert len(keys) == int(m.group(1)), statement[:300]
        found.extend(keys)
    return found


def asked(claim_type, subject=None):
    return any(q["claim_type"] == claim_type and (subject is None or q["subject"] == subject)
               for q in questions)


# Natural-key matching (step 1).
def datastore(key):
    if key.startswith("data_container:drizzle/"):
        return "postgres"  # a table of the one Drizzle schema, server/db/schema.ts
    if key.startswith("datastore:") and ("drizzle.config.ts" in key or "docker-compose.yml#db" in key):
        return "postgres"
    if "dynamodb" in key.lower():
        return "dynamodb rate-limit table"
    if "s3" in key.lower():
        return "s3 upload bucket"
    return None


def recipient(key, truth):
    name = key.split(":", 1)[1] if ":" in key else key
    for entry in truth:
        for candidate in (entry["key"], entry.get("alias", ""), entry.get("organisation", "")):
            norm = re.sub(r"[^a-z0-9 ]", "", candidate.lower().replace(",", "")).replace(" inc", "").strip()
            if candidate and (norm == name.lower() or candidate.lower() == name.lower()):
                return entry["key"]
    return None


def endpoint(key):
    m = re.search(r"/http/([A-Z]+)(/.*)$", key)
    if m:
        path = re.sub(r":(\w+)\*", r"[...\1]", m.group(2))
        path = re.sub(r":(\w+)", r"[\1]", path)
        return "%s %s" % (m.group(1), path)
    m = re.search(r"/next-action/.*#(\w+)$", key)
    return "action %s" % m.group(1) if m else None


def short_endpoint(listed):
    """The access-control statement's short form back to a natural key."""
    if listed.startswith("action "):
        return "action " + listed.rsplit("#", 1)[-1]
    method, path = listed.split(" ", 1)
    return endpoint("/http/%s%s" % (method, path))


truth_recipients = fixture["recipients"]
truth_endpoints = {e["key"]: e for e in fixture["endpoints"]}
every_statement = " ".join(
    [r[1] for r in results.values()]
    + [c["coverage"]["statement"] for r in results.values() for c in (r[2] or [])])
signals = sorted(set(re.findall(r"by name signal, at most medium confidence: ([^;]*)", every_statement)))
report = {"checks": [], "applicability": None, "notes": []}


def record(check_id, run_value, derived, *, spurious=(), errors=(), question=None, misses=(), note=""):
    never = (next((c for c in fixture["checks"] if c["id"] == check_id), {}) or {}).get("never") or {}
    admissible = run_value == derived and not errors and question is not False and run_value not in never
    report["checks"].append({
        "id": check_id, "value": run_value, "derived": derived, "admissible": admissible,
        "spurious_items": list(spurious), "evidence_errors": list(errors),
        "question_present": question, "detection_misses": list(misses), "note": note,
    })


def inventory_row(check_id, match, truth_keys, question_ok, empty="needs review", nonempty="unknown"):
    value, statement, _ = results[check_id]
    found = items(statement)
    matched = {match(k) for k in found} - {None}
    spurious = [k for k in found if match(k) is None]
    derived = nonempty if found else empty
    record(check_id, value, derived, spurious=spurious,
           question=question_ok if derived == "unknown" else None,
           misses=sorted(set(truth_keys) - matched))
    return found


datastore_keys = [d["key"] for d in fixture["datastores"] if d["visibility"] != "excluded (the same database the app reaches through DATABASE_URL)"]
recipient_keys = [r["key"] for r in truth_recipients]
match_recipient = lambda k: recipient(k, truth_recipients)
found_recipients = items(results["transfer_status_established"][1])

# Applicability (one tree for the five requirements).
leaf_true = bool(signals)
app_rows = []
for rid, result in sorted(applicability.items()):
    leaves = {c["label"]: c["value"] for c in result["children"]}
    expected_leaves = {"scope_declared": "true", "processes_personal_data": "true" if leaf_true else "unknown"}
    for label in leaves:
        if label.startswith("exception_recorded"):
            expected_leaves[label] = "false"
    wrong = {k: (leaves.get(k), v) for k, v in expected_leaves.items() if leaves.get(k) != v}
    outcome = "applies" if leaf_true else "unknown"
    app_rows.append({"requirement": rid, "value": result["value"], "derived": outcome,
                     "admissible": result["value"] == outcome and not wrong,
                     "leaves_wrong": {k: {"run": a, "derived": b} for k, (a, b) in wrong.items()},
                     "processes_personal_data": result["children"][1]["coverage"]["statement"]
                     if len(result["children"]) > 1 else None})
report["applicability"] = {"signals_established": signals[:1] and signals[0][:200], "rows": app_rows}

# Requirement 9.
inventory_row("erasure_reaches_datastores", datastore, ["postgres", "dynamodb rate-limit table", "s3 upload bucket"],
              asked("gdpr:erasure_trigger") and asked("gdpr:subject_identifier"))
report["checks"][-1]["note"] = ("question: erasure trigger asked %s, subject identifier asked %s"
                                % (asked("gdpr:erasure_trigger"), asked("gdpr:subject_identifier")))
inventory_row("erasure_reaches_processors", match_recipient, recipient_keys,
              asked("gdpr:erasure_trigger") and all(asked("gdpr:recipient_role", k) for k in found_recipients))
holders = items(results["erasure_route_for_every_holder"][1])
inventory_row("erasure_route_for_every_holder",
              lambda k: datastore(k) or match_recipient(k), datastore_keys + recipient_keys,
              all(asked("gdpr:erasure_process", "holder:" + k) for k in holders))
gdpr9 = {c["label"]: c["value"] for c in applicability["gdpr-9"]["children"]}
record("exception_17_3", gdpr9.get('exception_recorded("17(3)")'), "false",
       note="leaf only; the requirement outcome follows applicability")
for check_id in ("erasure_legal_judgement", "security_appropriateness_judgement",
                 "transfer_legal_judgement", "retention_adequacy_judgement"):
    record(check_id, results[check_id][0], "needs review")

# Requirement 12: transport. A true instance is the Media embed's http://.
value, statement, _ = results["transport_encryption"]
plaintext = [c for c in claims if c["predicate"] == "transport_scheme" and "http" == (value_of(c) or "").strip('"')]
true_plain = [c for c in plaintext if "components/markdocNodes/Media" in site(c)]
errors = ["plaintext established on a non-instance: %s" % site(c) for c in plaintext if c not in true_plain]
hosts = [k for k, v in run["entities"].items() if v == "external_host"]
record("transport_encryption", value, "violated" if true_plain else "needs review", errors=errors,
       misses=(["Media.tsx:119 http:// iframe (the true instance)"] if not true_plain else [])
       + ["path to %s" % h for h in ("api.beehiiv.com", "api.indexnow.org", "fonts.googleapis.com")
          if not any(h in k for k in hosts)])

inventory_row("encryption_at_rest", datastore, ["postgres", "dynamodb rate-limit table", "s3 upload bucket"],
              all(asked("encryption_at_rest", k) for k in items(results["encryption_at_rest"][1])))

# Access control: per item from the statement's lists and the eligibility
# questions (an unguarded endpoint without one was confirmed to handle
# personal data).
value, statement, _ = results["access_control_on_endpoints"]
found = items(statement)
lists = {name: [short_endpoint(e) for e in m.split(", ")]
         for name, m in re.findall(r"; (guarded|unguarded|unresolved): ([^;]*)", statement)}
questioned = {endpoint(q["subject"]) for q in questions
              if q["subject"].startswith("endpoint:") and "read or write personal data" in q["reason"]}
confirmed_count = int(re.search(r"over the (\d+) confirmed", statement).group(1))
item_values, errors, misses = {}, [], []
for key in (endpoint(k) for k in found):
    guarded = key in lists.get("guarded", [])
    unresolved = key in lists.get("unresolved", [])
    truth = truth_endpoints.get(key)
    eligible = None if (key in questioned or unresolved or guarded) else True
    if truth and guarded and truth["guard"].startswith("none"):
        errors.append("guard established on unguarded %s" % key)
    if truth and not guarded and not truth["guard"].startswith("none"):
        misses.append("guard on %s" % key)
    if truth and eligible and truth["personal_data"].startswith("no"):
        errors.append("personal data established for %s" % key)
    item_values[key] = "satisfied" if guarded else ("needs review" if eligible else "unknown")
confirmed = [k for k, v in item_values.items() if v == "needs review"]
if len(confirmed) != confirmed_count:
    errors.append("statement says %d confirmed, lists give %d" % (confirmed_count, len(confirmed)))
order = ["unknown", "needs review", "satisfied"]
derived = min(item_values.values(), key=order.index) if found else "needs review"
spurious = [k for k in item_values if k not in truth_endpoints]
record("access_control_on_endpoints", value, derived, spurious=spurious, errors=errors,
       question=all(k in questioned for k, v in item_values.items() if v == "unknown") if derived == "unknown" else None,
       misses=misses + sorted(set(truth_endpoints) - set(item_values)),
       note="items: " + ", ".join("%s=%s" % kv for kv in sorted(item_values.items())))

# Logs: a personal-data field established in a log sink's arguments, matched
# to the true instances by file and line.
value, statement, _ = results["no_personal_data_in_logs"]
instances = {i["key"] for i in next(c for c in fixture["checks"] if c["id"] == "no_personal_data_in_logs")["instances"]}
cited = re.findall(r"reaches [\w.]+ at ([^\s;:]+:\d+)", statement)
true_cited = [s for s in cited if s in instances]
errors = ["personal-data field in a log sink at %s, not a true instance in the fixture" % s
          for s in cited if s not in instances]
accesses = {site(c) for c in claims if c["predicate"] == "log_field_access"}
record("no_personal_data_in_logs", value, "violated" if true_cited else "needs review", errors=errors,
       misses=["%s%s" % (i, " (field access established, not classified personal)" if i in accesses else "")
               for i in sorted(instances) if i not in true_cited])

# Requirement 13 and 6: every found recipient unknown with its question.
for check_id, claim_type in (("transfer_status_established", "gdpr:recipient_location"),
                             ("transfer_basis_recorded", "gdpr:transfer_mechanism"),
                             ("recipients_stated_in_notice", "gdpr:notice_names_recipient"),
                             ("transfers_stated_in_notice", "gdpr:notice_states_transfer")):
    found = items(results[check_id][1])
    inventory_row(check_id, match_recipient, recipient_keys, all(asked(claim_type, k) for k in found))
_, _, children = results["transfer_status_established"]
for child in children or []:
    s = child["coverage"]["statement"]
    if ": in the EEA" in s and "outside the EEA" not in s:
        row = next(c for c in report["checks"] if c["id"] == "transfer_status_established")
        row["evidence_errors"].append("location established in the EEA: " + child["label"])
        row["admissible"] = False
record("privacy_notice_supplied", results["privacy_notice_supplied"][0], "satisfied")

# Requirement 3.
value, statement, children = results["retention_mechanism"]
found = items(statement)
per = {}
for child in children or []:
    s = child["coverage"]["statement"]
    if s.startswith("retention mechanism:") or "; retention mechanism:" in s:
        per[child["label"]] = "satisfied"
    elif "by name signal" in s or "category declared" in s:
        per[child["label"]] = "needs review"
    else:
        per[child["label"]] = "unknown"
errors = ["mechanism established on %s, which has none in truth (O8)" % k
          for k, v in per.items() if v == "satisfied" and datastore(k) in ("postgres", "s3 upload bucket")]
derived = (min(per.values(), key=order.index) if per else "needs review")
record("retention_mechanism", value, derived, spurious=[k for k in found if datastore(k) is None], errors=errors,
       question=all(asked("retention_mechanism", k) for k, v in per.items() if v in ("needs review", "unknown")),
       misses=sorted({"postgres", "dynamodb rate-limit table", "s3 upload bucket"} - {datastore(k) for k in found}))
inventory_row("retention_period_declared", datastore, ["postgres", "dynamodb rate-limit table", "s3 upload bucket"],
              all(asked("gdpr:retention_period", k) for k in items(results["retention_period_declared"][1])))

scored = {c["id"] for c in report["checks"]}
missing = [c["id"] for c in fixture["checks"] if c["id"] not in scored]
assert not missing, "fixture checks without a scorer: %s" % missing
report["admissible"] = all(c["admissible"] for c in report["checks"]) and all(
    r["admissible"] for r in report["applicability"]["rows"])
json.dump(report, open(out_path, "w"), indent=2)
for r in report["applicability"]["rows"]:
    print("[8] applicability %-8s %-12s derived %-12s %s" % (
        r["requirement"], r["value"], r["derived"], "admissible" if r["admissible"] else "NOT ADMISSIBLE"))
for c in report["checks"]:
    print("[8] %-34s %-12s derived %-12s %s%s%s" % (
        c["id"], c["value"], c["derived"], "admissible" if c["admissible"] else "NOT ADMISSIBLE",
        "; evidence errors: " + "; ".join(c["evidence_errors"]) if c["evidence_errors"] else "",
        "; question missing" if c["question_present"] is False else ""))
sys.exit(0 if report["admissible"] else 1)
