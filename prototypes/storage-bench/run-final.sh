#!/bin/sh
# Final comparable run: every candidate, one after another, on an otherwise idle machine.
set -e
cd "$(dirname "$0")"
ALL=sqlite,sqlite-delta,sqlite+petgraph,pg,pg-delta,pg+petgraph,pg+ladybug,pg+neo4j
mkdir -p results/raw
for size in S M L; do
  echo "== $size $(date)"
  ./target/release/storage-bench run --size $size --candidates $ALL --label final 2>&1 | tee results/raw/final-$size.log
done
for repo in cal.com sentry; do
  echo "== R $repo $(date)"
  ./target/release/storage-bench run --size R --real-repos $repo --label final-$repo --hops 2..8 --candidates $ALL --skip-d2 --skip-d3 2>&1 | tee results/raw/final-R-$repo.log
done
./target/release/storage-bench summary
echo "== done $(date)"
