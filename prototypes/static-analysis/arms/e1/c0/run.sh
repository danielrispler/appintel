#!/bin/sh
set -eu
if [ "$#" -ne 2 ]; then
    echo 'usage: run.sh CORPUS CANDIDATES.jsonl > rows.jsonl' >&2
    exit 2
fi
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
root=$(CDPATH='' cd -- "$1" && pwd -P)
candidates=$(CDPATH='' cd -- "$(dirname -- "$2")" && pwd -P)/$(basename -- "$2")
binary="$here/target/release/e1-c0"
exec /usr/bin/sandbox-exec -D "CORPUS=$root" -D "BINARY=$binary" -D "CANDIDATES=$candidates" \
    -f "$here/readonly.sb" "$binary" "$root" < "$2"
