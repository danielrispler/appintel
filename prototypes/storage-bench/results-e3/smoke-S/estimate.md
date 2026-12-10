# E3 counted-matrix estimate (from the S smoke, before R0)

Not counted data. Smoke wall times at S, per candidate (`timing.txt`; Apple M5, 2026-12-10). The crash and cold-start smoke runs used 2 random trials and 3 repetitions:

| Action | SQLite | PostgreSQL |
|---|---|---|
| fixture | 1 s | 1 s |
| run (P1–P5; D2 has a 10 s idle and a 20 s window) | 36 s | 39 s |
| cli (6 rounds, N 1/4/8, conflict, observer, stress) | 3 s | 5 s |
| crash | 3 s (4 trials) | 18 s (12 trials) |
| cold | 1 s | 15 s |

At L the fixed windows stay the same, and the data-dependent parts scale with the original run's L timings [A]:
- dataset generation with the longer D2 chain and the E3 payloads: about 2 min per process;
- history replay about 10 s; reference build;
- P2: Q5 at 3.7 s × 35 calls ≈ 2 min, export ≈ 2 min, Q2 on-demand builds ≈ 15 s;
- P3/P4 rebuild checks (fresh build and two Q5 traversals each) ≈ 1 min;
- P5 ≈ 40 s.

| Item | Estimate |
|---|---|
| One `e3 run` at L | 10–12 min |
| One `e3 run` at Cal.com | about 5 min |
| P1–P5, 2 candidates × 3 blocks × (L + Cal.com) | about 1.7 h |
| Near-threshold extra blocks (worst case) | +1.1 h |
| `[normal]` information arm, 1 block at L | 12 min |
| Fixtures at L (2) | about 6 min |
| P7 CLI at L (2 × (78 + 78) processes + extras) | about 10 min |
| P8 crash at L (12 + 36 trials) | about 12 min |
| P9 cold start at L (20 × 6 cells) | about 6 min |
| P10 install (3 first runs) | about 5 min, network-dependent |
| P11 migration at L | about 5 min |
| D3 (cut first) | not planned; about 10 min per block if added |

Total machine time: about 2.7 h, or 3.8 h with every near-threshold rerun. It fits within one working day of machine time, inside the 3-day cap.
