"""Run one matrix batch with usage-aware scheduling: python3 batch.py BATCH [--include-optional]

Before the batch starts:
- at least BATCH_GAP_S must have passed since the previous batch ended;
- the latest five-hour utilisation (from the newest rate_limit_event of any attempt) must be
  below UTIL_LIMIT. Otherwise the batch waits until that window resets: a pause, not a failure.

Runs go one at a time, in matrix order. Runs that already have a live attempt are skipped.
The batch stops at the first Stop or rate-limited attempt. Every run's utilisation is logged
to E5_HOME/schedule.log (JSON lines).
"""
import csv
import json
import os
import sys
import time

import billing_gate
import e5conf as C
import run

HERE = os.path.dirname(os.path.abspath(__file__))


def batch_rows(batch, include_optional=False):
    with open(os.path.join(HERE, "matrix.csv")) as f:
        rows = [r for r in csv.DictReader(f) if r["batch"] == str(batch)]
    rows = [r for r in rows if include_optional or r["optional"] == "no"]
    if len(rows) > 6:
        raise run.Stop("batch %s has more than 6 runs" % batch)
    return sorted(rows, key=lambda r: int(r["order"]))


def latest_five_hour(home):
    """(utilisation, resetsAt, attempt started) from the newest attempt with a rate_limit_event."""
    best = None
    runs_dir = os.path.join(home, "runs")
    for rid in os.listdir(runs_dir) if os.path.isdir(runs_dir) else []:
        for d, a in run.attempts(os.path.join(runs_dir, rid)):
            fh = None
            with open(os.path.join(d, "stream.jsonl")) as f:
                for line in f:
                    try:
                        ev = json.loads(line)
                    except ValueError:
                        continue
                    if isinstance(ev, dict) and ev.get("type") == "rate_limit_event":
                        fh = billing_gate.five_hour(ev) or fh
            if fh and (best is None or a.get("started", 0) > best[2]):
                best = (fh[0], fh[1], a.get("started", 0))
    return best


def log(home, entry):
    with open(os.path.join(home, "schedule.log"), "a") as f:
        f.write(json.dumps(dict(entry, at=time.time())) + "\n")


def last_batch_end(home):
    p = os.path.join(home, "schedule.log")
    if not os.path.exists(p):
        return None
    with open(p) as f:
        ends = [e["at"] for e in map(json.loads, f.read().splitlines()) if e.get("event") == "batch_end"]
    return max(ends) if ends else None


def wait_for_window(home, now=time.time, sleep=time.sleep):
    """Pause until the batch gap has passed and the five-hour utilisation is below the limit."""
    while True:
        end = last_batch_end(home)
        if end is not None and now() - end < C.BATCH_GAP_S:
            wait = C.BATCH_GAP_S - (now() - end)
            log(home, {"event": "pause", "reason": "batch gap", "seconds": wait})
            sleep(wait)
            continue
        fh = latest_five_hour(home)
        if fh is None or fh[0] < C.UTIL_LIMIT:
            return fh
        if now() >= fh[1]:
            return fh   # the window has reset since that reading; the next run reads it again
        wait = fh[1] - now() + 60
        log(home, {"event": "pause", "reason": "five-hour utilisation %.2f" % fh[0], "seconds": wait})
        sleep(wait)
        if now() >= fh[1]:
            return fh


def run_batch(batch, home=None, include_optional=False, runner=run.run, now=time.time, sleep=time.sleep):
    home = home or C.E5_HOME
    rows = batch_rows(batch, include_optional)
    fh = wait_for_window(home, now, sleep)
    log(home, {"event": "batch_start", "batch": batch, "five_hour": fh and fh[0]})
    done = []
    try:
        for r in rows:
            if any(not a.get("discarded") for _, a in run.attempts(os.path.join(home, "runs", r["id"]))):
                continue
            rec = runner(r["id"])
            log(home, {"event": "run", "id": r["id"], "state": rec.get("state"),
                       "five_hour": rec.get("five_hour_utilization")})
            done.append((r["id"], rec.get("state")))
            if rec.get("state") == "rate_limit":
                break
    finally:
        log(home, {"event": "batch_end", "batch": batch})
    return done


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    try:
        print(json.dumps(run_batch(int(sys.argv[1]), include_optional="--include-optional" in sys.argv)))
    except run.Stop as e:
        raise SystemExit(str(e))
