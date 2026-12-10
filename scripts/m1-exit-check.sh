#!/usr/bin/env bash
# M1 exit check (decision 0015, issue #107). Prints one result line per exit
# condition and exits non-zero if any fails. Release build, so the timings are
# the ones to record. Needs the real pinned Opengrep and the tuning corpus.
#
#   scripts/m1-exit-check.sh
#
# Overrides: OPENGREP_BINARY, TUNING (the E1/E2 tuning workspace), CODU_ROOT.
set -uo pipefail
cd "$(dirname "$0")/.."
TUNING=${TUNING:-/Users/danielrispler/work/appintel-e12-tuning}
export OPENGREP_BINARY=${OPENGREP_BINARY:-/Users/danielrispler/work/appintel-e12-tools/opengrep/opengrep}
export CODU_ROOT=${CODU_ROOT:-$TUNING/corpus/codu}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failed=0
caffeinate -w $$ &

# Condition 1: security tests 1-3, 8 and 10-13, by test name.
cargo test --release --workspace 2>&1 | tee "$work/suite.txt" | grep -E '^test result|FAILED|panicked' | head -40
declare -a security=(
  "1|security_test_1_path_containment_sandboxed_probe security_1_walker_skips_symlinks"
  "2|security_test_2_sandbox_properties"
  "3|security_test_3_fail_closed"
  "8|an_open_store_has_no_tcp_socket refuses_data_inside_repository refuses_existing_folder_without_marker refuses_group_or_other_write refuses_foreign_owner"
  "10|security_test_10_resource_limits_kill_the_hung_process_group security_test_10_resource_limits_stop_a_sandboxed_engine"
  "11|repository_cannot_widen_any_trusted_setting"
  "12|security_12_invalid_locators_are_dropped_and_recorded"
  "13|security_test_13_an_identifier_absent_from_its_locator"
)
for entry in "${security[@]}"; do
  number=${entry%%|*}
  for name in ${entry#*|}; do
    line=$(grep -E "^test .*$name.* \.\.\. " "$work/suite.txt" | head -1)
    case "$line" in
      *" ... ok") echo "[1] security test $number: $name: pass" ;;
      "") echo "[1] security test $number: $name: GAP (no such test ran)"; failed=1 ;;
      *) echo "[1] security test $number: $name: FAIL ($line)"; failed=1 ;;
    esac
  done
done

# Condition 2: the ported extractor reproduces E2 arm X on the tuning corpus.
e2="$work/e2"
cargo run --release -q -p appintel-extractor-ts --example e2_emit -- \
  prototypes/static-analysis/corpus.json "$TUNING/corpus" "$e2" codu seanotes >/dev/null &&
python3 -I -B prototypes/static-analysis/scorer/e2.py --gold "$TUNING/gt/facts.jsonl" \
  --pred "$e2/pred.jsonl" --manifest "$e2/manifest.jsonl" --completion "$TUNING/gt/completion.jsonl" \
  --sample-dir prototypes/static-analysis/labelling/sample --repos codu,seanotes --out "$work/scores.json" &&
python3 -I -B - "$work/scores.json" prototypes/static-analysis/results/e2-x-tuning.json <<'PY'
import json, sys
new, ref = (json.load(open(p))["classes"] for p in sys.argv[1:3])
bad = 0
for cls, r in sorted(ref.items()):
    n = new.get(cls)
    for m in ("precision", "recall"):
        if m not in r:
            continue
        a, b = (n or {}).get(m, {}).get("rate"), r[m].get("rate")
        ok = a is not None and (b is None or a >= b - 1e-12)
        bad += not ok
        print("[2] %-22s %-9s new %s reference %s %s" % (cls, m, a, b, "ok" if ok else "BELOW"))
sys.exit(1 if bad else 0)
PY
[ $? -eq 0 ] && echo "[2] extractor reproduces E2 arm X: pass" || { echo "[2] extractor reproduces E2 arm X: FAIL"; failed=1; }

# Conditions 3 and 4, and init -> analyze -> export on codu, with timings.
cargo test --release -p appintel m1_exit_check -- --ignored --nocapture 2>&1 | tee "$work/codu.txt" | grep -E '^\[exit-check\]|^test |panicked'
if grep -q "m1_exit_check_on_codu ... ok" "$work/codu.txt"; then
  echo "[3] every claim has evidence whose locator reads back: pass"
  echo "[4] second run reuses extractor and Opengrep results, asked 0, identical claims: pass"
else
  echo "[3,4] codu run: FAIL"; failed=1
fi
[ $failed -eq 0 ] && echo "M1 exit check: PASS" || echo "M1 exit check: FAIL"
exit $failed
