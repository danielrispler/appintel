#!/bin/sh
# E3 smoke at size S (not counted): every action for both candidates, with wall times, to
# estimate the counted matrix. Output: results-e3/smoke-S/. Exit status 3 from an action means a
# gate or validity check in its output failed (see the log).
cd "$(dirname "$0")"
B=./target/release/storage-bench
O=results-e3/smoke-S
rm -rf "$O"
mkdir -p "$O"
: > "$O/timing.txt"
for c in sqlite pg; do
  for step in fixture run cli crash cold install migrate; do
    [ "$step" = migrate ] && [ "$c" = pg ] && continue
    extra=""
    [ "$step" = crash ] && extra="--trials 2"
    [ "$step" = cold ] && extra="--reps 3"
    s=$(date +%s)
    $B e3 $step --size S --cand $c --out "$O" $extra > "$O/log-$c-$step.txt" 2>&1
    rc=$?
    e=$(date +%s)
    echo "$c $step $((e - s))s exit=$rc" >> "$O/timing.txt"
  done
done
$B e3 summary --out "$O" > "$O/log-summary.txt" 2>&1
echo "summary exit=$?" >> "$O/timing.txt"
