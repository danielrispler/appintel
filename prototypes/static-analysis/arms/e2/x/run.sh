#!/bin/bash
# Run one isolated native process per explicitly named repository.
set -euo pipefail
if (( $# < 3 )); then echo 'usage: run.sh CORPUS NEW_OUTPUT_DIR REPO [REPO ...]' >&2; exit 2; fi
here=$(cd "$(dirname "$0")" && pwd -P)
corpus=$(cd "$1" && pwd -P)
out=$2
shift 2
out_parent=$(cd "$(dirname "$out")" && pwd -P)
out="$out_parent/$(basename "$out")"
case "$out/" in "$corpus/"*) echo 'output must be outside the corpus' >&2; exit 2;; esac
mkdir "$out"
bin="$here/target/release/appintel-e2-x"
for repo do
    case "$repo" in ''|.|..|*/*) echo 'expected a repository directory name' >&2; exit 2;; esac
    root=$(cd "$corpus/$repo" && pwd -P)
    [[ "$root" == "$corpus/$repo" ]] || { echo 'refusing a symlinked repository root' >&2; exit 2; }
    mkdir "$out/$repo"
    env -i PATH=/usr/bin:/bin /usr/bin/sandbox-exec -D "REPO=$root" -D "OUT=$out/$repo" -D "BIN=$bin" -f "$here/x.sb" "$bin" "$root" "$out/$repo"
done
for file in pred manifest declarations; do
    for repo do cat "$out/$repo/$file.jsonl"; done > "$out/$file.jsonl"
done
