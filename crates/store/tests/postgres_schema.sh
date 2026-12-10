#!/bin/sh
# Exercise the actual knowledge DDL using PostgreSQL's standalone backend.
# Usage: sh crates/store/tests/postgres_schema.sh /path/to/postgresql/bin
set -eu
bin=${1:?pass the PostgreSQL bin directory}
migrations=$(dirname "$0")/../migrations
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$bin/initdb" --no-locale --no-sync -A trust -D "$work/data" > "$work/init.log"

# -j accepts multiline commands terminated by a semicolon and a blank line.
# A standalone backend can continue after SQL errors, so check its log too.
(
    cat "$migrations"/*.sql
    printf '\nSELECT COUNT(*) FROM claim JOIN evidence USING (run_id, claim_no);\n\n'
) | "$bin/postgres" --single -j -D "$work/data" postgres > "$work/output" 2>&1
if grep -E 'ERROR:|FATAL:|PANIC:' "$work/output"; then
    exit 1
fi
grep -q 'count = "0"' "$work/output"
echo "Knowledge schema accepted by $("$bin/postgres" --version)"
