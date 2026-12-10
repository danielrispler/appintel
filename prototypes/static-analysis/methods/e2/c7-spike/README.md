# C7 native checker spike

A compiled Go host queries the TypeScript 7.1.1-rc executable over stdio. Two Node hosts replay the same 10 call sites and 5 imports through `typescript/sync` and TypeScript 6.0.3. The fixture is positional test data from codu. The hosts take query positions as input.

From the worktree root on macOS, build the three clients with the pinned tool packages:

```sh
cd prototypes/static-analysis/methods/e2/c7-spike
npm ci --ignore-scripts --no-audit --no-fund
mkdir -p target
GOCACHE=/private/tmp/appintel-c7-gocache GOTELEMETRY=off go build -o target/native native.go
```

From that directory, one command runs all three clients, checks answer equality and invokes the repository scorer:

```sh
python3 -I -B run.py /Users/danielrispler/work/appintel-e12-tuning/corpus /Users/danielrispler/work/appintel-e12-tuning/gt
```

An optional third directory receives `raw/` and `results/` in place of the kit directory. Run from a context that permits macOS to apply Seatbelt. The harness exits on sandbox startup failure. It checks that the project is link-free and has no installed dependency tree. Only the build step needs npm or network access.

Tested with macOS 27.2.1 arm64, Go 1.26.2 (BSD-3-Clause), Node 22.23.1 (MIT with bundled third-party notices), npm 12.2.0 (Artistic-2.0) and Python 3.9.6 (PSF). Both TypeScript versions and the platform compiler package are Apache-2.0. Go uses its standard library. Python orchestrates measurement and scoring.

All 13 resolved tuning predictions matched. Cross-file calls had P 6/6 and R 6/23, same-file calls P 3/3 and R 3/12, and imports P 4/4 and R 4/99. The remaining populations had zero resolved predictions. Recall uses the complete codu sample even though the spike queries only 15 positions. [Results, limits and cost order](RESULT.md) · [All scorer counts and Wilson intervals](../../../results/c7-spike-codu.json)
