#!/usr/bin/env bash
# Build one CPG and record wall time and peak RSS.
# usage: build.sh <name> <language> [extra joern-parse frontend args...]
#   name     directory under $SRC (e.g. juice-shop, otel-checkout)
#   language joern-parse --language value (jssrc, golang, csharpsrc, rubysrc, ...)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
mkdir -p "$OUT" && cd "$OUT"   # importCpg writes a workspace/ copy into the current directory
name=$1; lang=$2; shift 2
mkdir -p "$CPG" "$OUT"
log="$OUT/build-$name.log"
# /usr/bin/time -l prints "maximum resident set size" in bytes on macOS.
/usr/bin/time -l joern-parse -J-Xmx$HEAP "$SRC/$name" --language "$lang" --output "$CPG/$name.bin" "$@" >"$log" 2>&1 || {
  echo "joern-parse failed for $name, see $log"; tail -30 "$log"; exit 1; }
real=$(grep -E ' real ' "$log" | awk '{print $1}')
rss=$(grep 'maximum resident set size' "$log" | awk '{printf "%.0f", $1/1048576}')
size=$(du -k "$CPG/$name.bin" | awk '{printf "%.1f", $1/1024}')
echo "$name lang=$lang build_s=$real peak_rss_mb=$rss cpg_mb=$size" | tee -a "$OUT/build-summary.txt"
