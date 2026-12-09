# Real-repository measurement

Produces `data/real/<name>/{commits,nodes,edges}.jsonl` and `stats.json` for
dataset `R`, and the numbers in
`docs/research/technical/real-repository-scale-measurements.md`.
Outputs under `data/` and tools under `.tools/` are not tracked.

Only git commands, file reads and Graphify's static parser touch the clones.
No repository code, build script, install or test is run. No LLM is called:
Graphify runs with `--code-only`, `GRAPHIFY_BACKEND=none`, and the four API-key
variables removed from its environment (`measure.py` does this itself).

Run from `prototypes/storage-bench/` (system `python3`, 3.9 is enough):

```sh
# 1. tools, isolated under .tools/ (no system install)
uv venv --python 3.13 .tools/gvenv
uv pip install --python .tools/gvenv/bin/python "graphifyy[sql,terraform,solidity]"   # 0.9.128 measured
gh release download v4.1.0 -R boyter/scc -p scc_Darwin_arm64.tar.gz -D .tools/scc_dl
mkdir -p .tools/scc && tar xzf .tools/scc_dl/scc_Darwin_arm64.tar.gz -C .tools/scc

# 2. clones (history only needs trees, so blobless is enough; HEAD is checked out)
cd data/real-src
git clone --filter=blob:none https://github.com/open-telemetry/opentelemetry-demo.git otel-demo
git clone --filter=blob:none https://github.com/GoogleCloudPlatform/microservices-demo.git
git clone --filter=blob:none https://github.com/juice-shop/juice-shop.git
git clone --filter=blob:none https://github.com/calcom/cal.com.git
git clone --filter=blob:none https://github.com/getsentry/sentry.git
cd ../..

# 3. measure (one repo at a time; ~2 s to ~2 min each)
python3 -I realdata/measure.py otel-demo
python3 -I realdata/measure.py microservices-demo
python3 -I realdata/measure.py juice-shop
python3 -I realdata/measure.py cal.com
python3 -I realdata/measure.py sentry
```

Options: `--no-graphify` (git and size statistics only), `--window N` (default
2000), `--graphify-timeout SEC` (default 1800), `--skip-size`.

The script validates its own output: JSONL parses, node ids are unique, every
edge endpoint is a node, parents precede children. A re-run of a later HEAD
gives different numbers; the measured SHAs are in each `stats.json`.
