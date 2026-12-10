"""Reproductions of Codex's RC2 re-check replays (rc2b), one test per item. No model, no network."""
import json
import os
import shutil
import tempfile
import unittest

from test_e5 import IDS, V, lines, make_gate, wjson  # also sets sys.path
import test_runner
from test_runner import FakeProc
from test_schedule import INIT, rate_event, requests

import analyze  # noqa: E402
import batch  # noqa: E402
import e5conf as C  # noqa: E402
import run  # noqa: E402
import trace  # noqa: E402

RESULT = lines("success.jsonl")[-1]


def no_billing(ls):
    return [l for l in ls if "rate_limit_event" not in l]


class Item1BillingBeforeCeiling(test_runner.RunnerSetup):
    def test_trace_with_ceiling_and_no_billing_is_invalid(self):
        ls = [INIT] + requests(C.MAX_REQUESTS + 1) + [RESULT]
        s = trace.summarize(trace.parse(ls, "/subj", ".", V), IDS)
        self.assertEqual(s["state"], "invalid")

    def test_runner_stops_on_it(self):
        with self.assertRaises(run.Stop):
            self.go([INIT] + requests(C.MAX_REQUESTS + 1) + [RESULT])
        self.assertTrue(self.stopped())
        self.assertEqual(self.attempt_states(), ["invalid"])


class Rc2cItem1TerminateAtSixty(test_runner.RunnerSetup):
    def test_termination_begins_when_the_60th_request_is_admitted(self):
        proc = FakeProc([INIT, rate_event()] + requests(C.MAX_REQUESTS))   # exactly 60, nothing more
        rec, proc, _ = self.go(None, proc=proc)
        self.assertTrue(proc.killed)               # the old code waited for a 61st response
        self.assertEqual((rec["state"], rec["requests"]), ("censored", C.MAX_REQUESTS))
        self.assertFalse(self.stopped())


class Rc2cItem4CountersBeforeCensoring(test_runner.RunnerSetup):
    def replay(self):
        res = json.loads(RESULT)
        del res["modelUsage"]["claude-sonnet-5-5"]["outputTokens"]
        res["subtype"] = "error_max_turns"
        return [INIT, rate_event()] + requests(C.MAX_REQUESTS + 1) + [json.dumps(res) + "\n"]

    def test_trace_is_invalid_not_censored(self):
        s = trace.summarize(trace.parse(self.replay(), "/subj", ".", V), IDS)
        self.assertEqual(s["state"], "invalid")

    def test_runner_writes_stop(self):
        with self.assertRaises(run.Stop):
            self.go(self.replay())
        self.assertTrue(self.stopped())
        self.assertEqual(self.attempt_states(), ["invalid"])


class PriorBuiltBeforeFirstDependent(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp()
        self._old, C.E5_HOME = C.E5_HOME, self.home

    def tearDown(self):
        C.E5_HOME = self._old
        shutil.rmtree(self.home)

    def test_ensure_prior(self):
        import freeze
        built, orig = [], freeze.build_prior
        freeze.build_prior = lambda repo, home=None: built.append(repo)
        try:
            batch.ensure_prior({"type": "ARCH", "repo": "R1"})      # not a dependent
            batch.ensure_prior({"type": "GDPR", "repo": "R1"})
            self.assertEqual(built, ["R1"])
            wjson(C.home_path(os.path.join("frozen", "R1", "prior.json")), {})
            batch.ensure_prior({"type": "TASK", "repo": "R1"})      # already built: not rebuilt
            self.assertEqual(built, ["R1"])
            freeze.build_prior = lambda repo, home=None: (_ for _ in ()).throw(SystemExit("source invalid"))
            with self.assertRaises(run.Stop):
                batch.ensure_prior({"type": "GDPR", "repo": "R2"})
        finally:
            freeze.build_prior = orig


class Item2StopBeforePopen(test_runner.RunnerSetup):
    def test_stop_placed_during_authentication(self):
        g = make_gate(self.home)

        def gate(cwd):
            cleared = g(cwd)
            with open(C.home_path("STOP"), "w") as f:   # appears while authentication runs
                f.write("placed during auth\n")
            return cleared
        called = []
        with self.assertRaises(run.Stop) as cm, run.hold_lock(batch=True) as lock:
            run.run("ARCH-R1-M", gate=gate, popen=lambda *a, **k: called.append(1), lock=lock)
        self.assertIn("STOP", str(cm.exception))
        self.assertEqual(called, [])
        self.assertEqual(run.launch_count(C.E5_HOME), 0)   # no attempt, no launch slot used


class Item3OverageAndScheduling(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp()
        self._old, C.E5_HOME = C.E5_HOME, self.home

    def tearDown(self):
        C.E5_HOME = self._old
        shutil.rmtree(self.home)

    def attempt(self, rid, started, body, state="valid"):
        d = os.path.join(self.home, "runs", rid, "attempt-01")
        os.makedirs(d)
        wjson(os.path.join(d, "attempt.json"), {"state": state, "started": started, "discarded": False})
        with open(os.path.join(d, "stream.jsonl"), "w") as f:
            f.write("".join(body))

    def test_interrupted_overage_without_reading_stops(self):
        self.attempt("T1-R1", 20, [INIT, rate_event(0.2)])
        overage = json.loads(rate_event(0.2, isUsingOverage=True))
        del overage["rate_limit_info"]["unifiedWindows"]          # no five-hour reading
        self.attempt("ARCH-R1-M", 30, [INIT, json.dumps(overage) + "\n"], state="launched")   # interrupted
        with self.assertRaises(run.Stop):
            batch.wait_for_window(lambda: 1000.0, lambda s: None)
        self.assertTrue(os.path.exists(C.home_path("STOP")))

    def test_most_recent_attempt_without_reading_pauses(self):
        self.attempt("T1-R1", 20, [INIT, rate_event(0.2)])
        self.attempt("ARCH-R1-M", 30, [INIT] + no_billing(lines("success.jsonl")[1:]), state="partial")
        self.assertIsNone(batch.latest_five_hour())                # the older 20% is never reused
        with self.assertRaises(run.Stop):
            batch.wait_for_window(lambda: 1000.0, lambda s: None)
        self.assertFalse(os.path.exists(C.home_path("STOP")))      # a pause, not a STOP

    def test_live_overage_writes_stop_before_the_record(self):
        sub = tempfile.mkdtemp()
        try:
            cl = make_gate(self.home)(sub)
            d = os.path.join(self.home, "a")
            os.makedirs(d)
            proc = FakeProc([INIT, rate_event(isUsingOverage=True)] + lines("success.jsonl")[1:])
            problem, _ = run.launch(cl, "p", [], d, 60, V, popen=lambda *a, **k: proc, grace=0.01)
        finally:
            shutil.rmtree(sub)
        self.assertIn("isUsingOverage", problem)
        self.assertTrue(os.path.exists(C.home_path("STOP")))      # written in launch() itself


class Item4AllCounters(unittest.TestCase):
    def test_missing_output_tokens_is_invalid(self):
        for field in ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"):
            out = []
            for l in lines("success.jsonl"):
                ev = json.loads(l)
                if ev.get("type") == "result":
                    del ev["modelUsage"]["claude-sonnet-5-5"][field]
                out.append(json.dumps(ev) + "\n")
            s = trace.summarize(trace.parse(out, "/subj", ".", V), IDS)
            self.assertEqual(s["state"], "invalid", field)


class Item5AnchoredGlobs(unittest.TestCase):
    def test_leading_slash_anchors_to_search_root(self):
        self.assertTrue(analyze.glob_match(".env.example", "/.env.example"))
        self.assertFalse(analyze.glob_match("config/.env.example", "/.env.example"))
        row = {"files": [], "globs": [],
               "greps": [{"pattern": "PORT", "root": "src", "glob": "/.env.example", "ignore_case": False}]}
        diff = analyze.parse_diff("diff --git a/src/.env.example b/src/.env.example\n"
                                  "--- a/src/.env.example\n+++ b/src/.env.example\n+PORT=3000\n+A=1\n+B=2\n")
        self.assertTrue(analyze.invalidated(row, diff))
        glob_row = {"files": [], "greps": [], "globs": [{"pattern": "/.env.example", "root": "src"}]}
        added = analyze.parse_diff("diff --git a/src/.env.example b/src/.env.example\nnew file mode 100644\n+A=1\n")
        self.assertTrue(analyze.invalidated(glob_row, added))


if __name__ == "__main__":
    unittest.main()
