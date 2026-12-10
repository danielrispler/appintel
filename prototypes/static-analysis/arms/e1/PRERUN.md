# E1 pre-run checks for #75

Verified on macOS arm64, 2026-12-10. Each analysis used Seatbelt with network denied and writes restricted to scratch outside the inputs. The diagnostics and their JSON are in the tuning workspace under `prerun/`. The probes test parser, file-selection and trace capabilities. J1/O1 tuning time was zero. The builder session ran from approximately 13:23 to 13:43 UTC, about 20 minutes elapsed including C0, source inspection, setup, checks and documentation.

## Joern file selection

The stock v4.0.705 CLI exposes excludes. Its bundled JavaScript astgen 3.57.0 unconditionally skips directory names including `docs`. Scala separately drops some transpiled JS siblings, and its config pass adds unrelated files to the scan report. An exclusion regex alone cannot implement the protocol. [Pinned astgen traversal](https://github.com/joernio/astgen-monorepo/blob/9a5f7a7cfa11ef454ea1403b869fc9b3ccd4b9f3/javascript-astgen/src/FileUtils.ts) · [Frontend filters](https://github.com/joernio/joern/blob/v4.0.705/joern-cli/frontends/jssrc2cpg/src/main/scala/io/joern/jssrc2cpg/utils/AstGenRunner.scala) · [Config pass](https://github.com/joernio/joern/blob/v4.0.705/joern-cli/frontends/jssrc2cpg/src/main/scala/io/joern/jssrc2cpg/passes/ConfigPass.scala)

The generator reuses `kit.corpus.scope_files` and the locked component mapping. Its JSON array contains absolute file paths for one component. The pinned helper reads that array during traversal. Its original file-size, content and parse limits still apply. A Scala classpath overlay admits listed transpiled siblings and restricts config-file records to the same list. The launcher excludes EJS preprocessing, outside the protocol's six extensions. Both J arms must use the same launcher for comparable inputs. The parser, source text, paths, type extraction and flow semantics come from the pinned releases.

| Probe | Stock | Explicit list |
|---|---|---|
| Copy of a tuning file under `docs/`, a JS/TS sibling pair with a source-map comment, and an excluded `public/` decoy | Generated CPG records for the TS sibling and the decoy | Generated records for the file under `docs/` and both siblings. All 3 listed files, zero extras |
| Real Codu lambdas component | — | 6/6 listed files generated CPG records, 925 LOC, zero extras, errors or warnings. See `prerun/joern-out/component-verified-report.json` |

To reproduce file selection, run from the repository root. The prepared tools directory is already built. To rebuild into a fresh directory, set `SA_INCLUDE_TOOLS` to the new path and run `"$M/build-joern-include.sh" "$SA_INCLUDE_TOOLS"` before generating the list.

```sh
T=/Users/danielrispler/work/appintel-e12-tuning
TOOLS=/Users/danielrispler/work/appintel-e12-tools
M="$PWD/prototypes/static-analysis/methods/e1"
SB="$PWD/prototypes/static-analysis/arms/e1/prerun.sb"
export JAVA_HOME="$TOOLS/jdk/jdk-21.0.13.1+2/Contents/Home"
export JOERN_CLI="$TOOLS/joern/joern-cli" PATH="$TOOLS/shim:$PATH"
export SA_INCLUDE_TOOLS="$TOOLS/astgen-include-3.57.0"
export SA_INCLUDE_LIST="$T/prerun/codu-lambdas.json"
python3 -IB "$M/include_list.py" "$T/corpus" codu --component lambdas > "$SA_INCLUDE_LIST"
scratch=$(mktemp -d "$T/prerun/joern-XXXXXX")
export TMPDIR="$scratch/" JAVA_TOOL_OPTIONS="-Djava.io.tmpdir=$scratch -XX:-UsePerfData -Xmx2g"
(cd "$scratch" && sandbox-exec -D "SCRATCH=$scratch" -f "$SB" \
  "$M/jssrc2cpg-include.sh" --report-json-file "$scratch/report.json" \
  -o "$scratch/component.cpg" "$T/corpus/codu")
```

For each import, resolve the report's `files[].path` against `inputPath` and compare rows with `cpgGenerated: true` to the explicit list. A successful process exit alone does not establish coverage.

## Opengrep

Installed the official `opengrep_osx_arm64` asset as `$TOOLS/opengrep/opengrep`. The release's SHA-256 and the local digest both equal `0beb60121c3f1702c0aee34c0a7ca02599902f16676f54e4a95f317838f19bdd`. The executable reported 2.1.0. [Release and checksums](https://github.com/opengrep/opengrep/releases/expanded_assets/v2.1.0)

Every probe used `--enable-interfile --dataflow-traces --json` and `options: {taint_interfile: true}`. No project dependencies were installed. The scan operated on unchanged copies of the named source files. Reproduce with the prepared probe inputs:

```sh
P="$T/prerun"
"$P/opengrep-probe.sh" trace ../trace.yaml
"$P/opengrep-probe.sh" tsx ../tsx.yaml
"$P/opengrep-probe.sh" tsx-alias-a rule.yaml
"$P/opengrep-probe.sh" tsx-alias-b rule.yaml
```

- **Trace.** A generic request-JSON source and a focused call-argument property sink produced one finding on SeaNotes `application/src/app/api/reset-password/route.ts`. The real candidate E1-T-008 has source 16:33–16:49 and sink 31:79–31:93. The JSON trace starts and ends at exactly those spans, with two intermediate nodes. This diagnostic intentionally has no sanitiser. The candidate is a hashed negative. R2 still needs an example from the frozen O1 rules.
- **TSX.** SeaNotes `application/src/app/api/forgot-password/route.tsx` contains a multiline JSX element. Opengrep scanned it with zero parse errors and emitted three findings. One trace goes from the request JSON at 35:23 to an argument at 41:44.
- **tsconfig paths.** A two-line TS caller imported the tuning TSX handler through `probe/route`. Two identical copies of the real handler were present in both runs. Changing only the wildcard mapping from `./left/*` to `./right/*` moved the sole interfile sink from `left/route.tsx` to `right/route.tsx`, both at 35:29. The two runs of the upstream TypeScript control likewise selected `src/svc.ts` and `outside/svc.ts`. This verifies simple wildcard paths for this version. [Upstream control](https://github.com/opengrep/opengrep/tree/v2.1.0/tests/interfile/typescript/tsconfig_paths_binds_file)
- **JSON shape.** `extra.dataflow_trace` is a list. Each node has a `location`, and interfile nodes can have nested `children`. The sink of the upstream interfile finding was a child of `sink_in_call`. Raw evidence is in `prerun/logs/{trace,tsx,tsx-left,tsx-right,paths-src,paths-outside}.json`.

## Licences

| Component used | Version and licence evidence |
|---|---|
| Joern and jssrc2cpg | v4.0.705, Apache-2.0. Two Scala classes are locally rebuilt with the file-selection patch. [Joern licence](https://github.com/joernio/joern/blob/v4.0.705/LICENSE) |
| JavaScript astgen helper | 3.57.0 at `9a5f7a7cfa11ef454ea1403b869fc9b3ccd4b9f3`, Apache-2.0. The stock arm64 binary SHA-256 is `22fc64e1383668b0315839ef147768194a4f5f4f5a7f9b2790b84a730a9ba077`. The local file-list build uses the upstream lockfile. [Helper licence](https://raw.githubusercontent.com/joernio/astgen-monorepo/9a5f7a7cfa11ef454ea1403b869fc9b3ccd4b9f3/javascript-astgen/LICENSE) |
| Helper runtime | Bun 1.4.5, MIT for Bun itself. Its binary includes JavaScriptCore/WebKit under LGPL-2 and other components under the licences in Bun's inventory. The helper uses Babel parser 8.1.0 (MIT) and TypeScript 6.0.3 (Apache-2.0). [Bundled runtime licences](https://github.com/oven-sh/bun/blob/bun-v1.4.5/LICENSE.md) |
| JDK | Eclipse Temurin OpenJDK 21.0.13.1+2-LTS. The installed `release` file gives vendor, version and source revision. `legal/java.base/LICENSE` is GPLv2 with the Classpath Exception for designated files. `ADDITIONAL_LICENSE_INFO`, `ASSEMBLY_EXCEPTION` and module-specific third-party notices ship in `legal/`. |
| Opengrep | v2.1.0 engine, LGPL-2.1. Diagnostic taint patterns were written for this check. [Engine licence](https://github.com/opengrep/opengrep/blob/v2.1.0/LICENSE) |
| Launcher shim | The supplied `shim/greadlink` is a two-line shell script invoking the system `/usr/bin/readlink`. No GNU coreutils binary is bundled in it. |
