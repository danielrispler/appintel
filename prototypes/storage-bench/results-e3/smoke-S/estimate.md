# E3 counted-matrix estimate (from the S smoke, revision 4, before R0)

Not counted data. Smoke wall times at S per candidate are in `timing.txt` (Apple M5, 2026-12-10). The crash smoke used 2 random trials per variant; the cold-start smoke used 3 repetitions.

**S smoke outcome:**
- Every action exits 0 on both engines.
- The crash calibration counted 1,100 (SQLite) and 954 (PostgreSQL) commits in the 1.5 s window, against a 3,000-commit chain: margins of 2.7× and 3.1×.
- At L commits are slower [A], so the margin should be larger. It is measured again in every counted run, and a margin below 2× makes the run invalid (S3).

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
| P8 crash at L (calibration + 12 + 36 trials, content oracle on submitted commits) | about 15 min |
| P9 cold start at L, 3 runs × (20 × 6 cells) | about 18 min |
| P10 install, 3 runs × 2 candidates | about 3 min, network-dependent |
| P11 migration at L (table content digests on both engines) | about 8 min |
| D3 (cut first) | not planned |

Total machine time: about 3.2 h, or 4.5 h with every near-threshold rerun. It fits within one working day of machine time, inside the 3-day cap.

The 3,000-commit crash chain adds about 1.9 GB to every E3 process at L (generator plus reference) [A]. That fits in 32 GB.
