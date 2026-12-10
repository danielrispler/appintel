"""Offline tests for the init check and the runner (run.py). No model, no network."""
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import unittest

from test_e5 import CHILD_KEYS, IDS, V, lines, make_gate, wjson  # also sets sys.path

import billing_gate  # noqa: E402
import e5conf as C  # noqa: E402
import run  # noqa: E402


class Init(unittest.TestCase):
    def test_init_check(self):
        ok = json.loads(lines("success.jsonl")[0])
        self.assertIsNone(billing_gate.check_init(ok, V))
        self.assertIn("apiKeySource", billing_gate.check_init(json.loads(lines("apikey.jsonl")[0]), V))
        self.assertIsNotNone(billing_gate.check_init({"type": "system", "subtype": "init"}, V))
        self.assertIn("tools", billing_gate.check_init(dict(ok, tools=["Read", "Bash", "Grep", "Glob"]), V))
        self.assertIn("model", billing_gate.check_init(dict(ok, model="claude-opus-5-5"), V))
        self.assertIn("model", billing_gate.check_init(dict(ok, model="claude-sonnet-5-5-latest"), V))  # exact ID
        self.assertIn("version", billing_gate.check_init(dict(ok, claude_code_version="2.1.333"), V))
        self.assertIsNotNone(billing_gate.check_init(ok, None))       # no frozen version: fail
        self.assertIsNotNone(billing_gate.check_init(dict(ok, tools=["Read"]), V))
        for k in ("apiKeySource", "claude_code_version"):
            e = dict(ok)
            del e[k]
            self.assertIn(k, billing_gate.check_init(e, V))           # a missing field fails


class FakeProc:
    """Streams lines; ignores SIGTERM; dies only on kill(). With raise_after, the stream
    raises an exception after that many lines."""

    def __init__(self, out_lines, raise_after=None):
        self._lines, self.raise_after = list(out_lines), raise_after
        self.signals, self.returncode, self.killed = [], None, False

    @property
    def stdout(self):
        def gen():
            for i, l in enumerate(self._lines):
                if self.raise_after is not None and i == self.raise_after:
                    raise RuntimeError("stream broke")
                yield l
        return gen()

    def send_signal(self, s):
        self.signals.append(s)

    def poll(self):
        return self.returncode

    def kill(self):
        self.killed, self.returncode = True, -9

    def wait(self, timeout=None):
        if self.returncode is None and timeout is not None:
            raise subprocess.TimeoutExpired("claude", timeout)
        if self.returncode is None:
            self.returncode = 0
        return self.returncode


def with_result(fixture, **change):
    out = []
    for l in lines(fixture):
        ev = json.loads(l)
        out.append(json.dumps(dict(ev, **change)) + "\n" if ev.get("type") == "result" else l)
    return out


class RunnerSetup(unittest.TestCase):
    """Fixtures and helpers for runner tests (no tests of its own)."""

    def setUp(self):
        self.home = tempfile.mkdtemp()
        self._old_home, C.E5_HOME = C.E5_HOME, self.home   # the one experiment home
        self.subject = tempfile.mkdtemp()
        self.inputs = {"scope_root": self.subject, "app_root": self.subject, "scope": ".",
                       "needs_prior": False, "item_ids": IDS}
        self.write_frozen(self.inputs)
        open(os.path.join(self.home, "rc2-accepted.json"), "w").close()
        self.gate = make_gate(self.home)

    def tearDown(self):
        C.E5_HOME = self._old_home
        shutil.rmtree(self.home)
        shutil.rmtree(self.subject)

    def write_frozen(self, inputs, repo="R1", rid="ARCH-R1-M"):
        fz = os.path.join(self.home, "frozen", repo, rid)
        os.makedirs(fz, exist_ok=True)
        lockp = os.path.join(self.home, "frozen", "lock.json")
        lock = (json.loads(run.slurp(lockp)) if os.path.exists(lockp)
                else {"inputs": {}, "subjects": {}, "cli_version": V})
        for n, t in (("user.md", "prompt {prior_path}"), ("system.md", "sys"), ("schema.json", "{}"),
                     ("inputs.json", json.dumps(inputs))):
            with open(os.path.join(fz, n), "w") as f:
                f.write(t)
            lock["inputs"]["%s/%s/%s" % (repo, rid, n)] = hashlib.sha256(t.encode()).hexdigest()
        wjson(lockp, lock)

    def set_prior(self, text):
        with open(os.path.join(self.home, "frozen", "R1", "prior.json"), "w") as f:
            f.write(text)
        lock = json.loads(run.slurp(os.path.join(self.home, "frozen", "lock.json")))
        lock["inputs"]["R1/prior.json"] = hashlib.sha256(text.encode()).hexdigest()
        wjson(os.path.join(self.home, "frozen", "lock.json"), lock)

    def go(self, fixture_lines, rid="ARCH-R1-M", proc=None, **kw):
        proc = proc or FakeProc(fixture_lines)
        calls = []

        def popen(argv, **k):
            calls.append((argv, k))
            return proc
        with run.hold_lock(batch=True) as lock:   # measured runs are launched by batch.py
            rec = run.run(rid, gate=self.gate, popen=popen, grace=0.01, lock=lock, **kw)
        return rec, proc, calls

    def stopped(self):
        return os.path.exists(os.path.join(self.home, "STOP"))

    def attempt_states(self, rid="ARCH-R1-M"):
        return [a["state"] for _, a in run.attempts(os.path.join(self.home, "runs", rid))]


class Runner(RunnerSetup):
    def test_measured_run_needs_batch_lock(self):
        called = []
        with self.assertRaises(run.Stop) as cm:
            run.run("ARCH-R1-M", gate=self.gate, popen=lambda *a, **k: called.append(1))
        self.assertIn("batch.py", str(cm.exception))
        with self.assertRaises(run.Stop), run.hold_lock(batch=False) as lock:   # a non-batch lock
            run.run("ARCH-R1-M", gate=self.gate, popen=lambda *a, **k: called.append(1), lock=lock)
        self.assertEqual(called, [])

    def test_concurrent_launch_refused(self):
        with run.hold_lock(batch=True):
            with self.assertRaises(run.Stop) as cm:
                with run.hold_lock(batch=True):
                    pass
            self.assertIn("another E5 launcher", str(cm.exception))
            with self.assertRaises(run.Stop):   # a preflight run also needs the lock
                run.run("T0-R1", gate=self.gate, popen=lambda *a, **k: None)

    def test_preflight_takes_the_lock_itself(self):
        self.write_frozen(dict(self.inputs, item_ids=[]), rid="T0-R1")
        proc = FakeProc(lines("maxturns.jsonl"))
        rec = run.run("T0-R1", gate=self.gate, popen=lambda *a, **k: proc, grace=0.01)
        self.assertEqual(rec["state"], "preflight")

    def test_stop_written_meanwhile_is_seen(self):
        open(C.home_path("STOP"), "w").close()   # one home: the runner and the gate read the same STOP
        with self.assertRaises(run.Stop) as cm:
            self.go(lines("success.jsonl"))
        self.assertIn("STOP", str(cm.exception))
        self.assertFalse(os.path.exists(C.home_path("runs")))

    def test_valid_attempt(self):
        rec, proc, calls = self.go(lines("success.jsonl"))
        self.assertEqual(rec["state"], "valid")
        argv, kw = calls[0]
        self.assertEqual(argv[0], "/opt/claude/bin/claude")
        self.assertEqual(set(kw["env"]), CHILD_KEYS)
        self.assertEqual(kw["cwd"], self.subject)
        for flag in ("--restricted", "--safe-mode", "--strict-mcp-config", "--no-session-persistence"):
            self.assertIn(flag, argv)
        self.assertFalse(run.inside(os.path.join(self.home, "runs"), self.subject))

    def test_refusal_never_launches(self):
        def refuse(cwd):
            raise billing_gate.Refused("no")
        called = []
        with self.assertRaises(run.Stop), run.hold_lock(batch=True) as lock:
            run.run("ARCH-R1-M", gate=refuse, popen=lambda *a, **k: called.append(1), lock=lock)
        self.assertEqual(called, [])
        self.assertFalse(os.path.exists(os.path.join(self.home, "runs")))

    def test_measured_runs_wait_for_rc2(self):
        os.remove(os.path.join(self.home, "rc2-accepted.json"))
        with self.assertRaises(run.Stop) as cm:
            self.go(lines("success.jsonl"))
        self.assertIn("RC2", str(cm.exception))
        self.assertFalse(os.path.exists(os.path.join(self.home, "runs")))

    def test_launch_requires_cleared(self):
        with self.assertRaises(run.Stop):
            run.launch(object(), "p", [], self.home, 60, V)

    def test_hash_mismatch_refuses(self):
        with open(os.path.join(self.home, "frozen", "R1", "ARCH-R1-M", "user.md"), "a") as f:
            f.write("tampered")
        with self.assertRaises(run.Stop):
            self.go(lines("success.jsonl"))

    def test_init_problem_kills_and_stops(self):
        with self.assertRaises(run.Stop):
            self.go(lines("apikey.jsonl"))
        self.assertTrue(self.stopped())
        self.assertEqual(self.attempt_states(), ["invalid"])
        with self.assertRaises(run.Stop) as cm:   # later invocations respect the marker
            self.go(lines("success.jsonl"), rerun_reason="retry")
        self.assertIn("STOP", str(cm.exception))

    def test_non_object_line_stops(self):
        proc = FakeProc(lines("success.jsonl")[:1] + ["[]\n"] + lines("success.jsonl")[1:])
        with self.assertRaises(run.Stop):
            self.go(None, proc=proc)
        self.assertTrue(self.stopped() and proc.killed)
        self.assertEqual(self.attempt_states(), ["invalid"])

    def test_exception_in_stream_stops(self):
        proc = FakeProc(lines("success.jsonl"), raise_after=3)
        with self.assertRaises(run.Stop) as cm:
            self.go(None, proc=proc)
        self.assertIn("runner error", str(cm.exception))
        self.assertTrue(self.stopped() and proc.killed)

    def test_wrong_cli_version_stops(self):
        init = json.dumps(dict(json.loads(lines("success.jsonl")[0]), claude_code_version="9.9.9")) + "\n"
        with self.assertRaises(run.Stop):
            self.go([init] + lines("success.jsonl")[1:])
        self.assertTrue(self.stopped())

    def test_no_init_and_term_escalation(self):
        proc = FakeProc(lines("noinit.jsonl"))
        cl = self.gate(self.subject)
        d = tempfile.mkdtemp()
        try:
            problem, _ = run.launch(cl, "p", [], d, 60, V, popen=lambda *a, **k: proc, grace=0.01)
        finally:
            shutil.rmtree(d)
        self.assertIn("before init", problem)
        self.assertTrue(proc.signals and proc.killed)   # SIGTERM ignored, then SIGKILL

    def test_explicit_error_is_invalid(self):
        with self.assertRaises(run.Stop):
            self.go(with_result("success.jsonl", subtype="error_during_execution", is_error=True))
        self.assertEqual(self.attempt_states(), ["invalid"])
        self.assertTrue(self.stopped())

    def test_rerun_discards_and_launch_limit(self):
        self.go(lines("ratelimit.jsonl"))
        with self.assertRaises(run.Stop):
            self.go(lines("success.jsonl"))
        self.go(lines("success.jsonl"), rerun_reason="rate limit")
        atts = run.attempts(os.path.join(self.home, "runs", "ARCH-R1-M"))
        self.assertEqual([a["discarded"] for _, a in atts], [True, False])
        self.assertEqual(atts[0][1]["state"], "rate_limit")
        old = C.MAX_LAUNCHES
        C.MAX_LAUNCHES = 2
        try:
            with self.assertRaises(run.Stop):
                self.go(lines("success.jsonl"), rerun_reason="again")
        finally:
            C.MAX_LAUNCHES = old

    def test_two_rate_limits_stop(self):
        self.go(lines("ratelimit.jsonl"))
        with self.assertRaises(run.Stop) as cm:
            self.go(lines("ratelimit.jsonl"), rerun_reason="rate limit")
        self.assertIn("subscription limit", str(cm.exception))
        self.assertTrue(self.stopped())

    def test_prior_verified_and_sources_live(self):
        self.write_frozen(dict(self.inputs, needs_prior=True), rid="GDPR-R1-M")
        with self.assertRaises(run.Stop):   # prior missing
            self.go(lines("success.jsonl"), rid="GDPR-R1-M")
        with open(os.path.join(self.home, "frozen", "R1", "prior.json"), "w") as f:
            f.write("{}")
        with self.assertRaises(run.Stop):   # prior not in the lock
            self.go(lines("success.jsonl"), rid="GDPR-R1-M")
        self.go(lines("success.jsonl"))     # the source run ARCH-R1-M, attempt-01, valid
        self.set_prior(json.dumps({"sources": [{"run": "ARCH-R1-M", "attempt": "attempt-01"}], "claims": []}))
        rec, _, calls = self.go(lines("success.jsonl"), rid="GDPR-R1-M")
        self.assertIn(os.path.join("attempt-01", "fixtures", "prior.json"), calls[0][0][2])
        with self.assertRaises(run.Stop) as cm:   # a source cannot be rerun once a dependent launched
            self.go(lines("success.jsonl"), rerun_reason="x")
        self.assertIn("prior bundle", str(cm.exception))
        a = os.path.join(self.home, "runs", "ARCH-R1-M", "attempt-01", "attempt.json")
        wjson(a, dict(json.loads(run.slurp(a)), discarded=True))
        with self.assertRaises(run.Stop) as cm:   # the dependent refuses: its source is no longer live
            self.go(lines("success.jsonl"), rid="GDPR-R1-M", rerun_reason="y")
        self.assertIn("prior source", str(cm.exception))


if __name__ == "__main__":
    unittest.main()
