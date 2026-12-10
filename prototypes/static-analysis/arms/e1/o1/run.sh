#!/bin/sh
set -eu
if [ "$#" -ne 3 ]; then
    echo 'usage: run.sh CORPUS CANDIDATES.jsonl NEW_OUTPUT_DIR' >&2
    exit 2
fi
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
corpus=$(CDPATH='' cd -- "$1" && pwd -P)
candidates=$(CDPATH='' cd -- "$(dirname -- "$2")" && pwd -P)/$(basename -- "$2")
parent=$(CDPATH='' cd -- "$(dirname -- "$3")" && pwd -P)
out="$parent/$(basename -- "$3")"
case "$out/" in "$corpus/"*) echo 'output must be outside the corpus' >&2; exit 2;; esac
bin="${OPENGREP:-/Users/danielrispler/work/appintel-e12-tools/opengrep/opengrep}"
python=$(/usr/bin/python3 -IB -c 'import sys; print(sys.base_prefix + "/Resources/Python.app/Contents/MacOS/Python")')
mkdir -m 700 "$out"
exec /usr/bin/sandbox-exec -D "CORPUS=$corpus" -D "CANDIDATES=$candidates" -D "OUT=$out" \
    -D "ARM=$here" -D "SA=$(cd "$here/../../.." && pwd -P)" -D "ENGINE=$bin" -D "PYTHON=$python" \
    -f "$here/read-only.sb" "$python" -IB "$here/run.py" "$corpus" "$candidates" "$out" "$bin"
