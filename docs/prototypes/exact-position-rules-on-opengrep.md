# Exact-position rules on Opengrep (spike #190)

Status: done, 2026-12-15. About 10 minutes of the 1-hour limit, $0, no model calls. Development evidence only.

The decision, arms, fresh set, pass rule and stop condition were fixed in #190 before any fresh flow was run or opened. The rules were frozen in a commit (`01b084d`) before the one scored run.

## Result

**No-go. The engine stays as it is.** Exact-position rules confirm false flows on new code: 7 of 28 negatives, against a limit of 0.10. External-response handling works, but it did not change a single fresh answer.

| Arm | Tuning: credited (of 12) | Tuning: false (of 10) | Fresh: credited (of 53) | Fresh: false (of 28) |
|---|---:|---:|---:|---:|
| O1 (today) | 2 | 0 | 1 | 0 |
| EP (exact-position) | 5 | 1 | 4 | 7 |
| **EP+R (primary: EP plus external-response handling)** | **5** | **0** | **4** | **7** |

The fresh set is 94 flows: 53 whole positives, 13 halves of client-server pairs, which the scorer counts apart (EP and EP+R credit 1, O1 none), and 28 negatives. Scores: `results/tuning/ep-tuning.json`, `results/development/ep-fresh.json` and `ep-fresh-two-family.json` under `prototypes/static-analysis/`.

| # | Condition set in advance | EP+R | Met |
|---|---|---|---|
| 1 | At least 3 more credited positives than O1 | 4 against 1 | yes, exactly at the limit |
| 2 | False confirmation rate at most 0.10, and no N2 confirmed | 0.25, with 4 N2 | **no** |
| 3 | At least 0.90 evaluable | 81 of 81 (the halves are outside this count) | yes |
| 4 | Conditions 1 and 2 on ecom and chadnext alone | 4 against 1; 5 of 20 false | **no** |
| 5 | Tuning: none false, at least 5 credited | 0 and 5 | yes |

## What this changes

1. **#108's gain did not carry over.** Exact positions credited 5 of 12 on the tuning repositories and 4 of 53 on three others.
2. **O1's clean record is silence, not judgement.** On all 28 fresh negatives, no O1 finding starts on the source's line (verified from the raw traces; 7 of 10 on tuning). O1 was never in a position to confirm them wrongly. So "0 false confirmations" in decision 0015, and in M2's ecom score, does not show that the engine tells a real flow from a false one. Asked directly, the same engine gets 7 of 28 wrong.
3. **The safe rule still holds:** a confirmation raises standing and never verifies, and no confirmation means unknown.

## The seven false confirmations

Each trace was read against the code and its label. None looks like a labelling error.

| Flow | What the engine treated as the value | Cause |
|---|---|---|
| EP-F-007, EP-F-021 (chadnext, N2) | `sha256(token)` from `@oslojs/crypto`, hex-encoded, used as the session ID | A hash the transformation catalogue does not list |
| EP-F-085 (ecom, N2) | `crypto.createHash("sha256").update(token).digest("hex")` | The same: Node's own hash API is not listed |
| EP-F-091 (ecom, N2) | `passwordUtils.hashPassword(password)`, a wrapper around `bcryptjs.hash` | The hash is listed, but the wrapper is not seen through. Inferred: the import goes through a re-exported namespace that Opengrep does not resolve, so it treats the call as unknown and passes the value on |
| EP-F-054 (chadnext, N1) | `newUser.id`, after the avatar URL was written with `prisma.user.create` | A write's result counts as everything written. Writes were left out of the handling in advance, because a write can return the stored value |
| EP-F-033 (skateshop, N3) | `row.email`, chosen with `find((a) => a.id === primaryId)` | A value used only to select counts as the value selected |
| EP-F-045 (skateshop, N4) | `row.email`, from an object that also holds the image URL | Fields of an object returned by a function are not kept apart |

The last three are about how the engine carries taint, not about a missing catalogue entry.

## External-response handling

The result of `fetch`, `axios`, `ky`, `got` and Prisma or Drizzle query reads no longer carries the value sent, while the arguments still do. `arms/e1/ep/test_exact.py` checks this on 15 synthetic cases. It removes #108's one false confirmation and keeps all 5 tuning positives. On the fresh set, EP and EP+R give the same answers and the same traces, so it is neither harmful nor useful there.

## Recommendation

1. **Change nothing in the engine, and open no integration ticket.**
2. **Stop looking for recall in Opengrep rules for now.** #108 and this spike tried both cheap options. Adding the missing hashes would fix 3 of the 7 and would prove nothing on these examples, which are now spent. At 4 of 53, the gain is small even without the errors.
3. **Read "0 false confirmations" with care.** Any later engine or rule change should be judged on negatives whose source the rules actually reach.

M0 and M4 are unaffected.

## Limits and remaining uncertainty

- **Labels:** ecom's are adjudicated and frozen (#134). On chadnext, Codex proposed and Claude's verdict agrees on all 19. skateshop's 28 come from Codex alone. Without skateshop the result is the same no-go (5 of 20 false).
- **Not a held-out score.** It does not replace M2's one ecom score. The chadnext and skateshop flow labels are now spent.
- **The 49 uncredited positives were not investigated:** 48 missed, and 1 confirmed through a path the label does not accept. By type: all 18 Express-to-Prisma flows, all 7 form-field flows and all 6 re-export flows were missed.
- "No finding starts on the source's line" counts reported findings. A source O1 matched without reporting a flow also counts as silent.
- **One scored run**, as the bounds require. The fresh scans took 0.8 to 5.2 s per repository for EP and EP+R, and 2.2 to 146.8 s for O1.

## Re-run

From `prototypes/static-analysis/`, with the pinned Opengrep 2.1.0 (`$OG`), the corpus (`$C`) and the label folder (`$GT`). This run used Claude Code's command sandbox, with no network.

```sh
W=$(cd "$(mktemp -d)" && pwd -P)
python3 -IB arms/e1/ep/test_exact.py "$OG"
python3 -IB arms/e1/ep/fresh.py "$C" "$GT" "$W/fresh"
sandbox-exec -D "SCRATCH=$W" -f arms/e1/prerun.sb \
  python3 -IB arms/e1/ep/run.py "$C" "$W/fresh/candidates.jsonl" "$W/run" "$OG"
python3 -IB scorer/e1.py --gold "$W/fresh/gold.jsonl" --arm "O1=$W/run/O1.jsonl" \
  --arm "EP=$W/run/EP.jsonl" --arm "EP+R=$W/run/EP+R.jsonl" --out "$W/ep-fresh.json"
```

Raw rows and timings: `prototypes/static-analysis/raw/EP/`. The labels stay outside the repository.
