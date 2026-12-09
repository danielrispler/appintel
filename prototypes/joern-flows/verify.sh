#!/usr/bin/env bash
# Targeted verification of the labelled flows for one CPG.
# usage: verify.sh <name> [depth] [lineOffset]   (lineOffset 1 for csharpsrc CPGs)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
mkdir -p "$OUT" && cd "$OUT"   # importCpg writes a workspace/ copy into the current directory
name=$1; depth=${2:-4}; off=${3:-0}
log="$OUT/verify-$name-d$depth.log"
/usr/bin/time -l joern -J-Xmx$HEAP --script "$here/verify.sc" \
  --param cpgFile="$CPG/$name.bin" --param labels="$here/labelled-flows.tsv" --param cpgName="$name" \
  --param outFile="$OUT/verify-$name-d$depth.jsonl" --param depth="$depth" --param lineOffset="$off" >"$log" 2>&1 || {
  echo "verify failed for $name, see $log"; tail -40 "$log"; exit 1; }
grep '^VERIFY' "$log"
echo "$name d$depth wall_s=$(grep -E ' real ' "$log" | awk '{print $1}') peak_rss_mb=$(grep 'maximum resident set size' "$log" | awk '{printf "%.0f", $1/1048576}')"
