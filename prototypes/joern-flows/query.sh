#!/usr/bin/env bash
# Run flows.sc against a saved CPG and record wall time and peak RSS.
# usage: query.sh <name> <lang> [depth] [sourceSet]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
mkdir -p "$OUT" && cd "$OUT"   # importCpg writes a workspace/ copy into the current directory
name=$1; lang=$2; depth=${3:-4}; set_=${4:-all}
tag="$name-d$depth-$set_"
log="$OUT/query-$tag.log"
/usr/bin/time -l joern -J-Xmx$HEAP --script "$here/flows.sc" \
  --param cpgFile="$CPG/$name.bin" --param outFile="$OUT/flows-$tag.jsonl" \
  --param lang="$lang" --param depth="$depth" --param sourceSet="$set_" >"$log" 2>&1 || {
  echo "query failed for $tag, see $log"; tail -40 "$log"; exit 1; }
real=$(grep -E ' real ' "$log" | awk '{print $1}')
rss=$(grep 'maximum resident set size' "$log" | awk '{printf "%.0f", $1/1048576}')
echo "$tag wall_s=$real peak_rss_mb=$rss $(grep '^TIMING load' "$log")" | tee -a "$OUT/query-summary.txt"
grep '^TIMING ' "$log" | grep -v load_ms
