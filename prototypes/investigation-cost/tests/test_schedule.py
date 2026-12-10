"""Offline tests for the preflight state, the request ceiling, the rate_limit_event check,
T1's line-count convention and usage-aware batch scheduling. No model, no network."""
import json
import os
import shutil
import tempfile
import unittest

from test_e5 import IDS, V, lines, wjson  # also sets sys.path
import test_runner
from test_runner import FakeProc

import analyze  # noqa: E402
import batch  # noqa: E402
import billing_gate  # noqa: E402
import e5conf as C  # noqa: E402
import run  # noqa: E402
import trace  # noqa: E402

INIT = lines("success.jsonl")[0]


def rate_event(util=0.3, resets=2000.0, **info):
    base = {"status": "allowed", "isUsingOverage": False, "overageStatus": "rejected",
            "unifiedWindows": {"five_hour": {"utilization": util, "resetsAt": resets, "status": "allowed"}}}
    base.update(info)
    return json.dumps({"type": "rate_limit_event", "rate_limit_info": base}) + "\n"


def requests(n):
    return [json.dumps({"type": "assistant", "parent_tool_use_id": None, "message": {
        "id": "r%d" % i, "model": "claude-sonnet-5-5", "content": [],
        "usage": {"input_tokens": 1, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0}}}) + "\n"
        for i in range(n)]


class States(unittest.TestCase):
    def test_preflight_state(self):
        t0 = trace.summarize(trace.parse(lines("maxturns.jsonl"), "/subj", ".", V), [], preflight=True)
        self.assertEqual(t0["state"], "preflight")
        t1 = trace.summarize(trace.parse(lines("t1.jsonl"), "/subj", ".", V), [], preflight=True)
        self.assertEqual(t1["state"], "preflight")   # no coverage check for preflight runs
        err = [l if '"type": "result"' not in l else
               json.dumps(dict(json.loads(l), subtype="error_during_execution")) + "\n" for l in lines("t1.jsonl")]
        self.assertEqual(trace.summarize(trace.parse(err, "/subj", ".", V), [], preflight=True)["state"], "invalid")

    def test_request_ceiling_is_censored(self):
        s = trace.summarize(trace.parse([INIT] + requests(C.MAX_REQUESTS + 1), "/subj", ".", V), IDS)
        self.assertEqual(s["state"], "censored")
        s = trace.summarize(trace.parse([INIT] + requests(C.MAX_REQUESTS), "/subj", ".", V), IDS)
        self.assertEqual(s["state"], "partial")

    def test_rate_event_check(self):
        self.assertIsNone(billing_gate.check_rate_event(json.loads(rate_event())))
        for bad in (rate_event(isUsingOverage=True), rate_event(overageStatus="allowed"),
                    rate_event(overageStatus=None), json.dumps({"type": "rate_limit_event"}) + "\n"):
            self.assertIsNotNone(billing_gate.check_rate_event(json.loads(bad)))
        s = trace.summarize(trace.parse([INIT, rate_event(isUsingOverage=True)] + lines("success.jsonl")[1:],
                                        "/subj", ".", V), IDS)
        self.assertEqual(s["state"], "invalid")
        ok = trace.summarize(trace.parse([INIT, rate_event(0.42)] + lines("success.jsonl")[1:], "/subj", ".", V), IDS)
        self.assertEqual((ok["state"], ok["five_hour_utilization"]), ("valid", 0.42))

    def test_t1_newline_convention(self):
        rec = trace.parse(lines("t1.jsonl"), "/subj", ".", V)   # every file shows 2 lines
        nl = {"f%d.ts" % i: {"lines": 1, "ends_with_newline": True} for i in range(5)}
        self.assertTrue(analyze.t1_valid(rec, nl))                                         # n + 1 accepted
        self.assertTrue(analyze.t1_valid(rec, {k: {"lines": 2, "ends_with_newline": True} for k in nl}))
        self.assertFalse(analyze.t1_valid(rec, {k: {"lines": 1, "ends_with_newline": False} for k in nl}))
        self.assertFalse(analyze.t1_valid(rec, {k: {"lines": 0, "ends_with_newline": True} for k in nl}))


class RunnerChecks(test_runner.RunnerSetup):
    def test_argv_ceiling(self):
        _, _, calls = self.go(lines("success.jsonl"))
        argv = calls[0][0]
        self.assertEqual(argv[argv.index("--max-turns") + 1], "150")

    def test_request_ceiling_terminates_without_stop(self):
        proc = FakeProc([INIT] + requests(C.MAX_REQUESTS + 5))
        rec, proc, _ = self.go(None, proc=proc)
        self.assertEqual(rec["state"], "censored")
        self.assertTrue(proc.killed)
        self.assertFalse(self.stopped())
        self.assertEqual(rec["requests"], C.MAX_REQUESTS + 1)

    def test_overage_event_stops(self):
        for ev in (rate_event(isUsingOverage=True), rate_event(overageStatus="allowed")):
            shutil.rmtree(os.path.join(self.home, "runs"), ignore_errors=True)
            if self.stopped():
                os.remove(os.path.join(self.home, "STOP"))
            proc = FakeProc([INIT, ev] + lines("success.jsonl")[1:])
            with self.assertRaises(run.Stop):
                self.go(None, proc=proc)
            self.assertTrue(self.stopped() and proc.killed)

    def test_utilisation_recorded(self):
        rec, _, _ = self.go([INIT, rate_event(0.37)] + lines("success.jsonl")[1:])
        self.assertEqual(rec["five_hour_utilization"], 0.37)


class Scheduling(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp()
        self.clock = [1000.0]
        self.slept = []

    def tearDown(self):
        shutil.rmtree(self.home)

    def now(self):
        return self.clock[0]

    def sleep(self, s):
        self.slept.append(s)
        self.clock[0] += s

    def attempt(self, rid, started, util=None, resets=5000.0, state="valid"):
        d = os.path.join(self.home, "runs", rid, "attempt-01")
        os.makedirs(d)
        wjson(os.path.join(d, "attempt.json"), {"state": state, "started": started, "discarded": False})
        with open(os.path.join(d, "stream.jsonl"), "w") as f:
            f.write(INIT + (rate_event(util, resets) if util is not None else ""))

    def test_batches_at_most_six(self):
        for b in range(1, 6):
            self.assertLessEqual(len(batch.batch_rows(b, include_optional=True)), 6)

    def test_latest_reading_wins(self):
        self.attempt("T0-R1", 10, 0.7)
        self.attempt("T1-R1", 20, 0.3)
        self.assertEqual(batch.latest_five_hour(self.home)[0], 0.3)

    def test_below_limit_starts_at_once(self):
        self.attempt("T1-R1", 20, 0.49)
        batch.wait_for_window(self.home, self.now, self.sleep)
        self.assertEqual(self.slept, [])

    def test_at_or_above_limit_pauses_until_reset(self):
        self.attempt("T1-R1", 20, 0.62, resets=4000.0)
        batch.wait_for_window(self.home, self.now, self.sleep)
        self.assertEqual(self.slept, [4000.0 - 1000.0 + 60])
        self.assertIn("pause", run.slurp(os.path.join(self.home, "schedule.log")))

    def test_batch_gap(self):
        with open(os.path.join(self.home, "schedule.log"), "w") as f:
            f.write(json.dumps({"event": "batch_end", "at": 900.0}) + "\n")
        batch.wait_for_window(self.home, self.now, self.sleep)
        self.assertEqual(self.slept, [C.BATCH_GAP_S - 100.0])

    def test_run_batch_skips_logs_and_stops_on_rate_limit(self):
        self.attempt("T0-R1", 10, 0.2)
        self.attempt("T1-R1", 20, 0.2)
        seen = []

        def runner(rid):
            seen.append(rid)
            return {"state": "rate_limit" if rid == "FLOW-R1-M" else "valid", "five_hour_utilization": 0.3}
        done = batch.run_batch(1, self.home, runner=runner, now=self.now, sleep=self.sleep)
        self.assertEqual(seen, ["ARCH-R1-M", "INV-R1-H", "FLOW-R1-M"])   # T0, T1 already ran; stop at limit
        self.assertEqual(done[-1], ("FLOW-R1-M", "rate_limit"))
        log = [json.loads(l) for l in run.slurp(os.path.join(self.home, "schedule.log")).splitlines()]
        self.assertEqual([e["event"] for e in log], ["batch_start", "run", "run", "run", "batch_end"])
        self.assertTrue(all("five_hour" in e for e in log if e["event"] == "run"))


if __name__ == "__main__":
    unittest.main()
