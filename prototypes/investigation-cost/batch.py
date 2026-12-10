"""The only launcher for measured runs, with usage-aware scheduling.

  python3 batch.py BATCH [--include-optional]     run one matrix batch
  python3 batch.py --rerun RUN_ID REASON          a one-run batch that discards RUN_ID's live attempt

The global launch lock (E5_HOME/launch.lock) is held for the whole batch, so no other launch
can start meanwhile. Before the first run:
- at least BATCH_GAP_S must have passed since the previous batch ended;
- no attempt may show an overage (any found writes STOP);
- the five-hour utilisation from the most recent attempt must exist and be below UTIL_LIMIT.
  Above it, the batch waits until that window resets (a pause, not a failure). If the most
  recent attempt has no reading, the batch does not start; older readings are never reused.

Runs go one at a time, in matrix order; runs that already have a live attempt are skipped.
The batch ends at the first Stop or rate-limited attempt. Every run's utilisation is logged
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


def matrix_rows():
    with open(os.path.join(HERE, "matrix.csv")) as f:
        return list(csv.DictReader(f))


def batch_rows(batch, include_optional=False):
    rows = [r for r in matrix_rows() if r["batch"] == str(batch)]
    rows = [r for r in rows if include_optional or r["optional"] == "no"]
    if len(rows) > 6:
        raise run.Stop("batch %s has more than 6 runs" % batch)
    return sorted(rows, key=lambda r: int(r["order"]))


def _events(d):
    out = []
    with open(os.path.join(d, "stream.jsonl")) as f:
        for line in f:
            try:
                ev = json.loads(line)
            except ValueError:
                continue
            if isinstance(ev, dict):
                out.append(ev)
    return out


def all_attempts():
    runs_dir = C.home_path("runs")
    return [(d, a) for rid in (os.listdir(runs_dir) if os.path.isdir(runs_dir) else [])
            for d, a in run.attempts(os.path.join(runs_dir, rid))]


def audit_billing():
    """Any overage in any attempt, including interrupted ones, writes STOP and refuses."""
    for d, _ in all_attempts():
        for ev in _events(d):
            if ev.get("type") == "rate_limit_event":
                problem = billing_gate.check_rate_event(ev)
                if problem:
                    run.write_stop(C.E5_HOME, "batch audit %s: %s" % (d, problem))
                    raise run.Stop("STOPPED: %s in %s" % (problem, d))


def latest_five_hour():
    """(utilisation, resetsAt, started) from the most recent attempt only. If that attempt has
    no five-hour reading, None: an older reading is never reused."""
    atts = all_attempts()
    if not atts:
        return None
    d, a = max(atts, key=lambda x: x[1].get("started", 0))
    fh = None
    for ev in _events(d):
        if ev.get("type") == "rate_limit_event":
            fh = billing_gate.five_hour(ev) or fh
    return (fh[0], fh[1], a.get("started", 0)) if fh else None


def log(entry):
    with open(C.home_path("schedule.log"), "a") as f:
        f.write(json.dumps(dict(entry, at=time.time())) + "\n")


def last_batch_end():
    p = C.home_path("schedule.log")
    if not os.path.exists(p):
        return None
    with open(p) as f:
        ends = [e["at"] for e in map(json.loads, f.read().splitlines()) if e.get("event") == "batch_end"]
    return max(ends) if ends else None


def wait_for_window(now=time.time, sleep=time.sleep):
    """Pause until the batch gap has passed and the five-hour utilisation is below the limit."""
    while True:
        end = last_batch_end()
        if end is not None and now() - end < C.BATCH_GAP_S:
            wait = C.BATCH_GAP_S - (now() - end)
            log({"event": "pause", "reason": "batch gap", "seconds": wait})
            sleep(wait)
            continue
        audit_billing()
        fh = latest_five_hour()
        if fh is None:
            log({"event": "pause", "reason": "no five-hour reading"})
            raise run.Stop("the most recent attempt has no five-hour reading; not starting")
        if fh[0] < C.UTIL_LIMIT or now() >= fh[1]:
            return fh   # below the limit, or that window has reset since the reading
        wait = fh[1] - now() + 60
        log({"event": "pause", "reason": "five-hour utilisation %.2f" % fh[0], "seconds": wait})
        sleep(wait)


def ensure_prior(row):
    """Before the first dependent run of a repository, build its prior bundle (freeze.py prior;
    deterministic, no model). It refuses unless the three source attempts are valid."""
    import freeze
    if row["type"] not in run.PRIOR_USERS or os.path.exists(C.home_path(os.path.join("frozen", row["repo"],
                                                                                      "prior.json"))):
        return
    try:
        freeze.build_prior(row["repo"])
    except SystemExit as e:
        raise run.Stop("prior bundle for %s cannot be built: %s" % (row["repo"], e))
    log({"event": "prior_built", "repo": row["repo"]})


def run_batch(rows, rerun_reason=None, runner=run.run, now=time.time, sleep=time.sleep, label=None):
    with run.hold_lock(batch=True) as lock:
        fh = wait_for_window(now, sleep)
        log({"event": "batch_start", "batch": label, "five_hour": fh[0]})
        done = []
        try:
            for r in rows:
                live = [a for _, a in run.attempts(os.path.join(C.home_path("runs"), r["id"])) if not a.get("discarded")]
                if live and not rerun_reason:
                    continue
                ensure_prior(r)
                rec = runner(r["id"], rerun_reason=rerun_reason, lock=lock)
                log({"event": "run", "id": r["id"], "state": rec.get("state"),
                     "five_hour": rec.get("five_hour_utilization")})
                done.append((r["id"], rec.get("state")))
                if rec.get("state") == "rate_limit":
                    break
        finally:
            log({"event": "batch_end", "batch": label})
        return done


if __name__ == "__main__":
    try:
        if sys.argv[1:2] == ["--rerun"] and len(sys.argv) == 4:
            rows = [r for r in matrix_rows() if r["id"] == sys.argv[2]]
            if not rows:
                raise run.Stop("unknown run id %s" % sys.argv[2])
            print(json.dumps(run_batch(rows, rerun_reason=sys.argv[3], label="rerun " + sys.argv[2])))
        elif len(sys.argv) >= 2 and sys.argv[1].isdigit():
            b = int(sys.argv[1])
            print(json.dumps(run_batch(batch_rows(b, "--include-optional" in sys.argv), label=b)))
        else:
            raise SystemExit(__doc__)
    except run.Stop as e:
        raise SystemExit(str(e))
