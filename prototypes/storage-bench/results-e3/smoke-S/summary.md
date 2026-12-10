# E3 summary (generated from `/Users/danielrispler/work/appintel/.claude/worktrees/agent-ad6e4e26c4cb547aa/prototypes/storage-bench/results-e3/smoke-S` only)

Times are milliseconds (p95 unless marked). Gate fields come from the raw files.

## P1–P5

| file | G1 | Q1 paths 6 | Q1 paths 12 | Q3 | Q4 | Q6 neighbourhood | Q5 p50 | Q7 | small commit | D2 reader |
|---|---|---|---|---|---|---|---|---|---|---|
| S-pg-full-rep0.json | true | 0.33 | 4.30 | 1.65 | 3.64 | 2.00 | 5.25 | 2.90 | 1.46 | 8.08 |
| S-sqlite-full-rep0.json | true | 0.23 | 4.09 | 0.47 | 4.27 | 0.82 | 5.10 | 17.18 | 0.85 | 12.93 |

## P7 CLI-shaped

| file | pass | failures |
|---|---|---|
| S-pg-full-run0.json | true | 0 |
| S-sqlite-full-run0.json | true | 0 |

## P8 crash

| file | pass | failures |
|---|---|---|
| S-pg-full-run0.json | true | 0 |
| S-sqlite-full-run0.json | true | 0 |

## P9 cold start

| file | pass | failures |
|---|---|---|
| S-pg-full-run0.json | true | 0 |
| S-sqlite-full-run0.json | true | 0 |

## P10 install

| file | pass | failures |
|---|---|---|
| pg-run0.json | true | 0 |
| sqlite-run0.json | true | 0 |

## P11 migration

| file | pass | failures |
|---|---|---|
| S.json | true | 0 |
