# E3 counted-matrix estimate (from the S smoke, revision 3, before R0)

Not counted data. Smoke wall times at S per candidate are in `timing.txt` (Apple M5, 2026-12-10). The crash smoke used 2 random trials; the cold-start smoke used 3 repetitions.

**S smoke outcome:**
- Every action passed its gates except the crash smoke. Its random trials at S are **invalid**, not failed: a 400-commit chain at S is written in under 1.5 s, before the registered kill window ends.
  - The deterministic and kill-postmaster trials are valid, with no failure.
  - At L, commits take about 10 ms, so the chain lasts about 4 s [A], longer than the window.
- `crash` exited with status 3 for that reason; the first crash run also hit a signal-detection bug (a zombie writer counted as alive), which is fixed, and the rerun is the recorded one.

At L, data-dependent parts scale with the original run's L timings [A]:

| Item | Estimate |
|---|---|
| One `e3 run` at L | 10–12 min |
| One `e3 run` at Cal.com | about 5 min |
| P1–P5, 2 candidates × 3 blocks × (L + Cal.com) | about 1.7 h |
| Near-threshold extra blocks (worst case) | +1.1 h |
| `[normal]` information arm, 1 block at L | 12 min |
| Fixtures at L (2) | about 6 min |
| P7 CLI at L, 3 runs × 2 candidates | about 30 min |
| P8 crash at L (12 + 36 trials; about 10–15 s each with the content oracle) | about 12 min |
| P9 cold start at L, 3 runs × (20 × 6 cells) | about 18 min |
| P10 install, 3 runs × 2 candidates (PostgreSQL about 5 s per run at S) | about 3 min, network-dependent |
| P11 migration at L (table content digests on both engines) | about 8 min |
| D3 (cut first) | not planned |

Total machine time: about 3.2 h, or 4.5 h with every near-threshold rerun. It fits within one working day of machine time, inside the 3-day cap.
