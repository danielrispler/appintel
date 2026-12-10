#!/usr/bin/env bash
# M2 exit check (#135, spec #110). Prints one result line per exit condition
# and exits non-zero if any fails. Release build, no API credits, no paid runs.
# Needs the real pinned Opengrep, the development corpus, the E1/E2 tuning
# workspace (for the M1 conditions) and the frozen ecom labels.
#
#   scripts/m2-exit-check.sh
#
# Conditions:
#   [0]   the five corpus checkouts match their pinned content hashes;
#   [1-4] scripts/m1-exit-check.sh, unchanged (condition 2 is E2 arm X on the
#         tuning corpus not regressing);
#   [5]   init -> analyze --deterministic-only -> export on all five, every
#         claim's evidence locator reads back, the second run reuses all
#         results; writes $OUT/corpus-summary.json (claims by type, coverage
#         by support level, unresolved fields, timings);
#   [6]   ecom scored once against the frozen held-out labels (E2 facts per
#         class, E1 flows for O1). Scoring runs only when $OUT holds no ecom
#         score yet: ecom is scored once, never re-scored after a change.
#
# Overrides: OPENGREP_BINARY, CORPUS (the five checkouts), GT (the E1/E2
# ground-truth workspace), OUT (where the summary and scores are written),
# and TUNING and CODU_ROOT, which scripts/m1-exit-check.sh reads.
set -uo pipefail
cd "$(dirname "$0")/.."
CORPUS=${CORPUS:-/Users/danielrispler/work/appintel-e12-corpus}
GT=${GT:-/Users/danielrispler/work/appintel-e12-gt}
OUT=${OUT:-docs/planning/m2-exit}
export OPENGREP_BINARY=${OPENGREP_BINARY:-/Users/danielrispler/work/appintel-e12-tools/opengrep/opengrep}
FROZEN=$GT/adjudication/ecom-heldout/frozen/accepted-heldout-ecom.jsonl
FROZEN_SHA256=c7be9d4960f89f107d994787727da3a6f9606946f603130df9194f48066be529
LOCK=prototypes/static-analysis/corpus.json
KIT=prototypes/static-analysis/kit
SCORER=prototypes/static-analysis/scorer
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failed=0
mkdir -p "$OUT" && OUT=$(cd "$OUT" && pwd)
caffeinate -w $$ &

# Condition 0: each checkout is its pinned commit, by the corpus lock's
# content hash over in-scope files (the checkouts are tarballs, not clones).
python3 -I -B - "$KIT" "$CORPUS" <<'PY' || failed=1
import os, sys
sys.path.insert(0, sys.argv[1])
from corpus import lock, scope_files
from common import tree_manifest
lk, bad = lock(), 0
for name in ("codu", "seanotes", "skateshop", "ecom", "chadnext"):
    cfg = next(r for r in lk["repos"] if r["name"] == name)
    files = scope_files(os.path.join(sys.argv[2], name), cfg, lk)
    digest, _ = tree_manifest(os.path.join(sys.argv[2], name), files)
    ok = digest == cfg["content_sha256"]
    bad += not ok
    print("[0] %-9s %s@%s %d files: %s" % (name, cfg["repo"], cfg["commit"][:7], len(files), "pass" if ok else "FAIL (content differs from the pin)"))
sys.exit(1 if bad else 0)
PY

# Conditions 1-4: the M1 exit check, unchanged.
scripts/m1-exit-check.sh || failed=1

# Condition 5: the five development-corpus repositories through the CLI seam.
CORPUS_DIR=$CORPUS M2_EXIT_SUMMARY=$OUT/corpus-summary.json \
  cargo test --release -p appintel m2_exit_check -- --ignored --nocapture 2>&1 |
  tee "$work/corpus.txt" | grep -E '^test |panicked' | cut -c1-400
if grep -q "m2_exit_check_on_the_development_corpus ... ok" "$work/corpus.txt"; then
  echo "[5] five repositories: init, analyze, export; every evidence locator reads back; second run reuses all results: pass"
  python3 -I -B - "$OUT/corpus-summary.json" <<'PY'
import json, sys
for name, r in json.load(open(sys.argv[1])).items():
    t = r["timings_s"]
    print("[5] %-9s claims %d, evidence %d; analyze %.1f s, again %.1f s; unresolved fields %d (M3 classes %d)" % (
        name, r["claims"], r["evidence_records"], t["first_analyze"], t["second_analyze"],
        r["unresolved"]["fields"], r["unresolved"]["fields_in_m3_classes"]))
PY
else
  echo "[5] five repositories: FAIL (see the test output above)"; failed=1
fi

# Condition 6: ecom scored once, against the frozen labels.
if [ -e "$OUT/ecom-e2.json" ] || [ -e "$OUT/ecom-e1.json" ]; then
  echo "[6] ecom already scored ($OUT/ecom-e2.json, $OUT/ecom-e1.json); not re-scored"
elif [ "$(shasum -a 256 "$FROZEN" | cut -d' ' -f1)" != "$FROZEN_SHA256" ]; then
  echo "[6] ecom: FAIL (frozen labels do not match their recorded hash)"; failed=1
else
  python3 -I -B - "$FROZEN" "$work/facts.jsonl" "$work/flows.jsonl" <<'PY'
import json, sys
rows = [json.loads(line) for line in open(sys.argv[1])]
for kind, path in (("fact", sys.argv[2]), ("flow", sys.argv[3])):
    with open(path, "w") as f:
        f.writelines(json.dumps(r) + "\n" for r in rows if r["kind"] == kind)
PY
  # E2: the tuning scores' emit path, the two families' completion merged.
  cargo run --release -q -p appintel-extractor-ts --example e2_emit -- \
    "$LOCK" "$CORPUS" "$work/e2" ecom >/dev/null &&
  python3 -I -B "$KIT/completion.py" merge --out "$work/completion.jsonl" \
    --completion "$GT/work/codex/completion.jsonl" "$GT/work/claude/completion.jsonl" >/dev/null &&
  python3 -I -B "$SCORER/e2.py" --gold "$work/facts.jsonl" --pred "$work/e2/pred.jsonl" \
    --manifest "$work/e2/manifest.jsonl" --completion "$work/completion.jsonl" \
    --sample-dir prototypes/static-analysis/labelling/sample --repos ecom --out "$OUT/ecom-e2.json" &&
  # E1: the frozen allocation's seeded draw, then O1 through the engine adapter.
  mkdir "$work/gt" && python3 -I -B "$KIT/draw.py" --accepted "$work/flows.jsonl" --gt-dir "$work/gt" >/dev/null &&
  cp "$work/gt/draw_report.json" "$OUT/ecom-e1-draw.json" &&
  cargo run --release -q -p appintel-engine --example e1_emit -- \
    "$LOCK" "$CORPUS" "$work/gt/candidates_held_out.jsonl" "$work/e1" "$OPENGREP_BINARY" 2>/dev/null &&
  python3 -I -B "$SCORER/e1.py" --gold "$work/gt/flows_held_out.jsonl" --arm "O1=$work/e1/rows.jsonl" \
    --out "$OUT/ecom-e1.json"
  if [ $? -eq 0 ]; then echo "[6] ecom scored once: pass"; else echo "[6] ecom scoring: FAIL"; failed=1; fi
fi
[ -e "$OUT/ecom-e2.json" ] && python3 -I -B - "$OUT/ecom-e2.json" "$OUT/ecom-e1.json" <<'PY'
import json, os, sys
rate = lambda r: "-" if r["rate"] is None else "%.2f" % r["rate"]
for cls, c in sorted(json.load(open(sys.argv[1]))["classes"].items()):
    print("[6] E2 %-22s precision %d/%d %s, recall %d/%d %s" % (
        cls, c["matched"], c["pred"], rate(c["precision"]), c["matched"], c["gold"], rate(c["recall"])))
if os.path.exists(sys.argv[2]):
    m = json.load(open(sys.argv[2]))["O1"]["metrics"]
    print("[6] E1 O1 credited %d of %d positives, %d false confirmations of %d negatives, evaluable %s" % (
        m["credited_positives"], m["positives"], m["false_confirmations"], m["negatives"], rate(m["evaluable_share"])))
PY

[ $failed -eq 0 ] && echo "M2 exit check: PASS" || echo "M2 exit check: FAIL"
exit $failed
