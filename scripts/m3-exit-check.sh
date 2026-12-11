#!/usr/bin/env bash
# M3 exit check (#165, spec #111). Prints one result line per exit condition
# and exits non-zero if any fails. Release build, deterministic only: no API
# credits, no paid runs. Needs what scripts/m2-exit-check.sh needs, plus Ruby
# (its YAML reader turns the codu fixture into JSON).
#
#   scripts/m3-exit-check.sh
#
# Conditions:
#   [0-6] scripts/m2-exit-check.sh, unchanged, which runs
#         scripts/m1-exit-check.sh (condition 2 is E2 arm X on the tuning
#         corpus not regressing). Its summary goes to a throwaway folder
#         holding copies of the recorded ecom scores, so ecom is not scored
#         again and the M2 record is not rewritten;
#   [7]   init -> analyze -> evaluate -> export -> report on all five
#         repositories, each analysed within the corpus lock's scan scope
#         (global_exclude and its own exclude in
#         prototypes/static-analysis/corpus.json, passed as --exclude; owner
#         ruling on #165, 2026-12-11), codu with docs/planning/m3-exit/codu-declarations.yaml
#         approved through trusted configuration (its notice path made
#         absolute under $CORPUS/codu); every locator reads back (code,
#         catalogue, declaration, document); the second run reuses every
#         result. Writes $OUT/corpus-summary.json;
#   [8]   codu's export scored against docs/planning/m3-exit/codu-admissible.yaml
#         by scripts/m3-exit-codu.py; writes $OUT/codu-score.json.
#
# Overrides: OPENGREP_BINARY, CORPUS, GT, TUNING, CODU_ROOT (as for the M2
# script), OUT (default docs/planning/m3-exit) and M2_SCORES (the folder
# with ecom's recorded scores, default docs/planning/m2-exit).
set -uo pipefail
cd "$(dirname "$0")/.."
export CORPUS=${CORPUS:-/Users/danielrispler/work/appintel-e12-corpus}
export OPENGREP_BINARY=${OPENGREP_BINARY:-/Users/danielrispler/work/appintel-e12-tools/opengrep/opengrep}
OUT=${OUT:-docs/planning/m3-exit}
M2_SCORES=${M2_SCORES:-docs/planning/m2-exit}
FIXTURES=docs/planning/m3-exit
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failed=0
mkdir -p "$OUT" && OUT=$(cd "$OUT" && pwd)
caffeinate -w $$ &

# Conditions 0-6: the M2 exit check, unchanged.
mkdir "$work/m2" && cp "$M2_SCORES"/ecom-e1.json "$M2_SCORES"/ecom-e2.json "$work/m2/" &&
  OUT="$work/m2" scripts/m2-exit-check.sh || failed=1

# Condition 7: the five repositories evaluated and reported.
CORPUS_DIR=$CORPUS CORPUS_LOCK=$PWD/prototypes/static-analysis/corpus.json CODU_DECLARATIONS=$PWD/$FIXTURES/codu-declarations.yaml \
  M3_EXIT_EXPORTS=$work/exports M3_EXIT_SUMMARY=$OUT/corpus-summary.json \
  cargo test --release -p appintel m3_exit_check -- --ignored --nocapture 2>&1 |
  tee "$work/corpus.txt" | grep -E '^test |panicked' | cut -c1-400
if grep -q "m3_exit_check_on_the_development_corpus ... ok" "$work/corpus.txt"; then
  echo "[7] five repositories: analyze, evaluate, export, report; every locator reads back; second run reuses every result: pass"
  python3 -I -B - "$OUT/corpus-summary.json" <<'PY'
import json, sys
for name, r in json.load(open(sys.argv[1])).items():
    t = r["timings_s"]
    print("[7] %-9s claims %d, locators %d; analyze %.1f s, again %.1f s, report %.2f s; questions %d; context %s; %d paths out of scope" % (
        name, r["claims"], r["locators_read_back"], t["first_analyze"], t["second_analyze"], t["report"],
        r["evaluation_questions"], (r["approved_context_hash"] or "none")[:12], r["paths_not_examined"]))
PY
else
  echo "[7] five repositories: FAIL (see the test output above)"; failed=1
fi

# Condition 8: codu against the reviewed fixtures.
if [ -e "$work/exports/codu.json" ] &&
  ruby -ryaml -rjson -e 'puts JSON.dump(YAML.load_file(ARGV[0]))' "$FIXTURES/codu-admissible.yaml" >"$work/fixture.json"; then
  if python3 -I -B scripts/m3-exit-codu.py "$work/fixture.json" "$work/exports/codu.json" "$OUT/codu-score.json"; then
    echo "[8] codu: every check admissible: pass"
  else
    echo "[8] codu: FAIL (not admissible above; details in $OUT/codu-score.json)"; failed=1
  fi
else
  echo "[8] codu: FAIL (no export or the fixture does not parse)"; failed=1
fi

[ $failed -eq 0 ] && echo "M3 exit check: PASS" || echo "M3 exit check: FAIL"
exit $failed
