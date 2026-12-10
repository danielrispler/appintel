"""Offline tests for the E5 runner, parser and arithmetic. No model, no network.

Run: python3 -m unittest discover -s prototypes/investigation-cost/tests
"""
import hashlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))

import analyze  # noqa: E402
import billing_gate  # noqa: E402
import cost  # noqa: E402
import e5conf as C  # noqa: E402
import freeze  # noqa: E402
import run  # noqa: E402
import trace  # noqa: E402

FIX = os.path.join(HERE, "fixtures")
IDS = ["ARCH-001", "ARCH-002", "ARCH-003", "ARCH-004"]


def lines(name):
    with open(os.path.join(FIX, name)) as f:
        return f.readlines()


def wjson(p, data):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        json.dump(data, f)


# The key set of the real `claude auth status --json` output (checked 2026-12-10); values are made up.
GOOD_STATUS = {"loggedIn": True, "authMethod": "claude.ai", "apiProvider": "firstParty", "analyticsDisabled": False,
               "projectsDirectory": "/h/.claude/projects", "configDirectory": "/h/.claude",
               "loginExpiresAt": "2027-01-01T00:00:00.000Z", "consoleProfileSignInOffered": False,
               "email": "o@x", "orgId": "org-1", "orgName": "Org", "subscriptionType": "max",
               "storedClaudeAiLogin": True, "planTier": "max"}
# What the CLI reports when the keychain login is not found (env -i PATH HOME).
LOGGED_OUT = dict(GOOD_STATUS, loggedIn=False, authMethod="none")
PARENT_ENV = {"HOME": "/h", "USER": "o", "LOGNAME": "o", "TMPDIR": "/tmp/x", "TERM": "xterm", "PATH": "/x",
              "ANTHROPIC_API_KEY": "k", "CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR": "3", "SECRET": "s"}
CHILD_KEYS = {"HOME", "USER", "LOGNAME", "TMPDIR", "TERM", "PATH"}


def make_gate(tmp, status=None, code=0, parent_env=None, settings=(), stop=None):
    conf = os.path.join(tmp, "conf.json")
    if not os.path.exists(conf):
        wjson(conf, {"extra_usage_disabled": True, "approved_auth": {"email": "o@x", "orgId": "org-1"}})
    seen = []

    def runner(exe, env, cwd):
        seen.append((exe, env, cwd))
        return json.dumps(status or GOOD_STATUS), code

    def g(cwd):
        return billing_gate.gate(cwd, parent_env=parent_env or PARENT_ENV,
                                 settings=list(settings), fragment_dir=os.path.join(tmp, "frag"), plists=[],
                                 profile_dir=os.path.join(tmp, "noprof"), confirmation=conf,
                                 stop_marker=stop or os.path.join(tmp, "STOP"),
                                 which=lambda n: "/opt/claude/bin/claude", auth_runner=runner)
    g.seen = seen
    return g


# ---------------------------------------------------------------- billing gate
class Gate(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def test_passes_with_constructed_env(self):
        g = make_gate(self.tmp)
        cl = g(self.tmp)
        self.assertTrue(billing_gate.is_cleared(cl))
        self.assertEqual(set(cl.env), CHILD_KEYS)                    # nothing else from the parent
        self.assertEqual(cl.env["USER"], "o")
        self.assertTrue(cl.env["PATH"].startswith("/opt/claude/bin:"))
        exe, env, cwd = g.seen[0]
        self.assertEqual((exe, env, cwd), (cl.exe, cl.env, cl.cwd))    # status uses the same triple

    def test_forged_cleared_rejected(self):
        self.assertFalse(billing_gate.is_cleared(billing_gate.Cleared(object(), {}, "x", "/", {})))

    def test_refuses_auth_status(self):
        for change in ({"authMethod": "api_key"}, {"authMethod": "api_key_helper"}, {"apiProvider": "bedrock"},
                       {"loggedIn": False}, {"loggedIn": 1}, {"subscriptionType": ""}, {"email": "other@x"},
                       {"orgId": "org-2"}):
            with self.assertRaises(billing_gate.Refused, msg=str(change)):
                make_gate(self.tmp, status=dict(GOOD_STATUS, **change))(self.tmp)
        with self.assertRaises(billing_gate.Refused):
            make_gate(self.tmp, status=LOGGED_OUT)(self.tmp)
        self.assertNotIn("apiKeySource", GOOD_STATUS)   # auth status has no such field; init carries it
        for missing in ("loggedIn", "authMethod", "apiProvider", "subscriptionType", "email", "orgId"):
            st = dict(GOOD_STATUS)
            del st[missing]
            with self.assertRaises(billing_gate.Refused, msg=missing):
                make_gate(self.tmp, status=st)(self.tmp)
        with self.assertRaises(billing_gate.Refused):
            make_gate(self.tmp, code=1)(self.tmp)

    def test_refuses_weak_confirmation(self):
        for conf in ({"extra_usage_disabled": False, "approved_auth": {"email": "o@x", "orgId": "1"}},
                     {"extra_usage_disabled": True, "approved_auth": {"loggedIn": True}},
                     {"extra_usage_disabled": True, "approved_auth": {"email": "o@x"}},
                     {"extra_usage_disabled": True, "approved_auth": {"email": " ", "orgId": "1"}},
                     {"extra_usage_disabled": True, "approved_auth": {"accountUuid": "a", "orgId": "1"}}):
            wjson(os.path.join(self.tmp, "conf.json"), conf)
            with self.assertRaises(billing_gate.Refused, msg=str(conf)):
                make_gate(self.tmp)(self.tmp)

    def test_refuses_settings_fragments_and_plists(self):
        s = os.path.join(self.tmp, "settings.json")
        for data in ({"apiKeyHelper": "/k"}, {"env": {"ANTHROPIC_BASE_URL": "u"}},
                     {"env": {"CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR": "3"}}, {"forceLoginMethod": "console"},
                     {"policyHelper": "x"}):
            wjson(s, data)
            with self.assertRaises(billing_gate.Refused, msg=str(data)):
                make_gate(self.tmp, settings=[s])(self.tmp)
        wjson(os.path.join(self.tmp, "frag", "10-x.json"), {"apiKeyHelper": "/k"})
        with self.assertRaises(billing_gate.Refused):
            make_gate(self.tmp)(self.tmp)
        with self.assertRaises(billing_gate.Refused):
            billing_gate.check_settings([], "/nonexistent", [s], lambda p: {"awsAuthRefresh": "x"})

    def test_refuses_stop_marker_and_profiles(self):
        stop = os.path.join(self.tmp, "STOP")
        open(stop, "w").close()
        with self.assertRaises(billing_gate.Refused):
            make_gate(self.tmp, stop=stop)(self.tmp)
        d = os.path.join(self.tmp, "configs")
        os.makedirs(d)
        open(os.path.join(d, "default"), "w").close()
        with self.assertRaises(billing_gate.Refused):
            billing_gate.check_profiles(d)

    def test_init_check(self):
        ok = json.loads(lines("success.jsonl")[0])
        self.assertIsNone(billing_gate.check_init(ok))
        self.assertIn("apiKeySource", billing_gate.check_init(json.loads(lines("apikey.jsonl")[0])))
        self.assertIsNotNone(billing_gate.check_init({"type": "system", "subtype": "init"}))
        self.assertIn("tools", billing_gate.check_init(dict(ok, tools=["Read", "Bash", "Grep", "Glob"])))
        self.assertIn("model", billing_gate.check_init(dict(ok, model="claude-opus-5-5")))
        self.assertIsNotNone(billing_gate.check_init(dict(ok, tools=["Read"])))
        no_src = dict(ok)
        del no_src["apiKeySource"]
        self.assertIn("apiKeySource", billing_gate.check_init(no_src))   # missing field fails


# ---------------------------------------------------------------- runner
class FakeProc:
    """Streams fixture lines; ignores SIGTERM; dies only on kill()."""

    def __init__(self, out_lines, ignore_term=True):
        self.stdout = io.StringIO("".join(out_lines))
        self.signals, self.returncode, self.killed, self.ignore_term = [], None, False, ignore_term

    def send_signal(self, s):
        self.signals.append(s)
        if not self.ignore_term:
            self.returncode = -s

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


class Runner(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp()
        self.subject = tempfile.mkdtemp()
        self.row = run.row_for("ARCH-R1-M")
        self.write_frozen({"scope_root": self.subject, "app_root": self.subject, "scope": ".",
                           "needs_prior": False, "item_ids": IDS})
        self.gate = make_gate(self.home)

    def tearDown(self):
        shutil.rmtree(self.home)
        shutil.rmtree(self.subject)

    def write_frozen(self, inputs, repo="R1", rid="ARCH-R1-M"):
        fz = os.path.join(self.home, "frozen", repo, rid)
        os.makedirs(fz, exist_ok=True)
        lockp = os.path.join(self.home, "frozen", "lock.json")
        lock = json.loads(run.slurp(lockp)) if os.path.exists(lockp) else {"inputs": {}, "subjects": {}}
        for n, t in (("user.md", "prompt {prior_path}"), ("system.md", "sys"), ("schema.json", "{}"),
                     ("inputs.json", json.dumps(inputs))):
            with open(os.path.join(fz, n), "w") as f:
                f.write(t)
            lock["inputs"]["%s/%s/%s" % (repo, rid, n)] = hashlib.sha256(t.encode()).hexdigest()
        wjson(lockp, lock)

    def go(self, fixture, **kw):
        proc = FakeProc(lines(fixture))
        calls = []

        def popen(argv, **k):
            calls.append((argv, k))
            return proc
        rec = run.run("ARCH-R1-M", gate=self.gate, popen=popen, home=self.home, grace=0.01, **kw)
        return rec, proc, calls

    def test_valid_attempt(self):
        rec, proc, calls = self.go("success.jsonl")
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
        with self.assertRaises(run.Stop):
            run.run("ARCH-R1-M", gate=refuse, popen=lambda *a, **k: called.append(1), home=self.home)
        self.assertEqual(called, [])
        self.assertFalse(os.path.exists(os.path.join(self.home, "runs")))

    def test_launch_requires_cleared(self):
        with self.assertRaises(run.Stop):
            run.launch(object(), "p", [], self.home, 60)

    def test_hash_mismatch_refuses(self):
        with open(os.path.join(self.home, "frozen", "R1", "ARCH-R1-M", "user.md"), "a") as f:
            f.write("tampered")
        with self.assertRaises(run.Stop):
            self.go("success.jsonl")

    def test_init_problem_kills_and_stops(self):
        with self.assertRaises(run.Stop):
            self.go("apikey.jsonl")
        self.assertTrue(os.path.exists(os.path.join(self.home, "STOP")))
        att = run.attempts(os.path.join(self.home, "runs", "ARCH-R1-M"))
        self.assertEqual(att[0][1]["state"], "invalid")
        with self.assertRaises(run.Stop) as cm:   # later invocations respect the marker
            self.go("success.jsonl", rerun_reason="retry")
        self.assertIn("STOP", str(cm.exception))

    def test_no_init_and_term_escalation(self):
        proc = FakeProc(lines("noinit.jsonl"))
        cl = self.gate(self.subject)
        d = tempfile.mkdtemp()
        try:
            problem, _ = run.launch(cl, "p", [], d, 60, popen=lambda *a, **k: proc, grace=0.01)
        finally:
            shutil.rmtree(d)
        self.assertIn("before init", problem)
        self.assertTrue(proc.signals and proc.killed)   # SIGTERM ignored, then SIGKILL

    def test_rerun_discards_and_limit(self):
        self.go("ratelimit.jsonl")
        with self.assertRaises(run.Stop):
            self.go("success.jsonl")
        rec, _, _ = self.go("success.jsonl", rerun_reason="rate limit")
        atts = run.attempts(os.path.join(self.home, "runs", "ARCH-R1-M"))
        self.assertEqual([a["discarded"] for _, a in atts], [True, False])
        self.assertEqual(atts[0][1]["state"], "rate_limit")
        old = C.MAX_LAUNCHES
        C.MAX_LAUNCHES = 2
        try:
            with self.assertRaises(run.Stop):
                self.go("success.jsonl", rerun_reason="again")
        finally:
            C.MAX_LAUNCHES = old

    def test_prior_verified(self):
        self.write_frozen({"scope_root": self.subject, "app_root": self.subject, "scope": ".",
                           "needs_prior": True, "item_ids": IDS})
        with self.assertRaises(run.Stop):   # prior missing
            self.go("success.jsonl")
        prior = os.path.join(self.home, "frozen", "R1", "prior.json")
        with open(prior, "w") as f:
            f.write("{}")
        with self.assertRaises(run.Stop):   # prior not in the lock
            self.go("success.jsonl")
        lock = json.loads(run.slurp(os.path.join(self.home, "frozen", "lock.json")))
        lock["inputs"]["R1/prior.json"] = hashlib.sha256(b"{}").hexdigest()
        wjson(os.path.join(self.home, "frozen", "lock.json"), lock)
        rec, _, calls = self.go("success.jsonl")
        self.assertIn(os.path.join("attempt-01", "fixtures", "prior.json"), calls[0][0][2])


# ---------------------------------------------------------------- parsing and cost
class Parse(unittest.TestCase):
    def setUp(self):
        self.rec = trace.parse(lines("success.jsonl"), "/subj")
        self.s = trace.summarize(self.rec, IDS)

    def test_turns_usage_state(self):
        self.assertEqual(self.s["turns"], 3)
        self.assertEqual(self.s["contexts"], [10010, 11010, 15010])
        self.assertEqual((self.s["I"], self.s["W"], self.s["R"], self.s["O"]), (30, 14000, 22000, 3000))
        self.assertAlmostEqual(self.s["reconcile_gap"], 0.0)
        self.assertEqual(self.s["helper_models"], ["claude-haiku-5-5"])
        self.assertEqual(self.s["helper_tokens"], 550)
        self.assertEqual(self.s["state"], "valid")

    def test_dispositions(self):
        d = self.s
        self.assertEqual((d["answered"], d["evidenced"], d["questions"], d["missing"]), (3, 2, 1, 0))
        self.assertTrue(d["coverage_valid"])
        bad = trace.summarize(trace.parse(lines("invalid_coverage.jsonl"), "/subj"), IDS)
        self.assertEqual((bad["duplicates"], bad["unknown_ids"], bad["malformed"]), (1, 1, 1))
        self.assertEqual(bad["state"], "incomplete")
        self.assertTrue(bad["fit_usable"] and bad["lower_bound"])
        empty = trace.dispositions({"items": []}, {}, IDS)
        self.assertFalse(empty["coverage_valid"])

    def test_states(self):
        for name, st in (("partial.jsonl", "partial"), ("ratelimit.jsonl", "rate_limit"),
                         ("noinit.jsonl", "invalid"), ("maxturns.jsonl", "censored")):
            s = trace.summarize(trace.parse(lines(name), "/subj"), IDS)
            self.assertEqual(s["state"], st, name)
        p = trace.summarize(trace.parse(lines("partial.jsonl"), "/subj"), IDS)
        self.assertEqual((p["I"], p["W"], p["R"], p["O"]), (30, 14000, 22000, 0))   # lower bound
        self.assertGreater(cost.raw(p), 0)
        bad = list(lines("success.jsonl"))
        bad.insert(2, "{not json\n")
        self.assertEqual(trace.summarize(trace.parse(bad, "/subj"), IDS)["state"], "invalid")

    def test_component_paths(self):
        rec = trace.parse(lines("component.jsonl"), "/app/src/server", "src/server")
        self.assertEqual(rec["files"], ["src/server/mail/send.ts", "src/server/orders.ts"])
        self.assertEqual(rec["greps"][0]["root"], "src/server/mail")
        s = trace.summarize(rec, ["ARCH-001", "ARCH-002"])
        self.assertEqual((s["answered"], s["evidenced"]), (2, 1))   # the prior fixture is not evidence

    def test_costs_by_hand(self):
        self.assertAlmostEqual(cost.raw(self.s), 0.08226)
        self.assertAlmostEqual(cost.warm(self.s), 0.06726)
        self.assertAlmostEqual(cost.cold(self.s), 0.069627)
        self.assertAlmostEqual(cost.proposal(self.s, "low"), 0.002001)
        self.assertAlmostEqual(cost.proposal(self.s, "high"), 0.013004)
        self.assertAlmostEqual(cost.d_cost(self.s, "high"), 0.082631)
        s = dict(self.s, contexts=[1000, 5000, 2000], O=0)
        self.assertAlmostEqual(cost.cold(s), (1000 * 2.5 + 1000 * 0.1 + 4000 * 2.5 + 2000 * 2.5) / 1e6)


# ---------------------------------------------------------------- analysis
def row(t, repo, effort, d, ev=10, x=None, app=None, rid=None, state="valid", role="core", rep=1, turns=20,
        d_high=None):
    app = app or {"R1": 22000, "R2": 38000}[repo]
    lb = state != "valid"
    return {"id": rid or "%s-%s-%s-%d-%s" % (t, repo, effort, rep, role), "type": t, "repo": repo,
            "scope": role, "scope_role": role, "effort": effort, "repeat": rep, "scope_lines": x or app,
            "app_lines": app, "state": state, "fit_usable": state in ("valid", "incomplete", "censored", "partial"),
            "lower_bound": lb, "d_low": d, "d_high": d if d_high is None else d_high, "evidenced": ev,
            "turns": turns, "init_problem": None, "files": [], "greps": [], "globs": []}


def full(d=0.2, task=0.3, hi_ev=10, hi_cost=None):
    rs = [row("T0", "R1", "medium", 0), row("T1", "R1", "medium", 0)]
    for t in analyze.CORE:
        for repo in ("R1", "R2"):
            rs.append(row(t, repo, "medium", d))
            rs.append(row(t, repo, "high", hi_cost or d, ev=hi_ev))
    rs += [row("TASK", "R1", "medium", task), row("TASK", "R2", "medium", task)]
    return rs


class Analysis(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.rc2 = os.path.join(self.tmp, "rc2.json")
        open(self.rc2, "w").close()
        self.pre = {"accepted": True, "t1_valid": True}

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def test_validity_rows(self):
        rs = full()
        self.assertEqual(analyze.validity(rs, [], {"accepted": False})[0], "PREFLIGHT NOT ACCEPTED")
        self.assertEqual(analyze.validity(rs, [{"id": "x", "attempt": "a", "state": "invalid",
                                                "init_problem": None}], self.pre)[0], "INVALID")
        rs2 = [r for r in rs if not (r["type"] == "ARCH" and r["repo"] == "R2" and r["effort"] == "medium")]
        rs2.append(row("ARCH", "R2", "medium", 0.2, role="second"))     # second scope cannot stand in
        self.assertEqual(analyze.validity(rs2, [], self.pre)[0], "INSUFFICIENT EVIDENCE")
        rs3 = [r for r in rs if not (r["type"] == "TASK" and r["repo"] == "R1")]
        self.assertEqual(analyze.validity(rs3, [], self.pre)[0], "INSUFFICIENT EVIDENCE")

    def test_effort_rule(self):
        self.assertEqual(analyze.effort_choice(full(hi_ev=11))["choice"], "medium")
        self.assertEqual(analyze.effort_choice(full(hi_ev=13, hi_cost=0.29))["choice"], "high")
        self.assertEqual(analyze.effort_choice(full(hi_ev=13, hi_cost=0.31))["choice"], "medium")

    def test_high_effort_end_to_end(self):
        rs = full(hi_ev=13, hi_cost=0.26)
        out = self._decide(rs)
        self.assertEqual(out["effort"]["pricing_effort"], "high")
        self.assertAlmostEqual(out["effort"]["high_multiplier"], 1.3)
        self.assertIn(out["recommendation"], ("K1", "K2", "K3"))

    def test_unresolved_effort_end_to_end(self):
        rs = full()
        for t in ("ARCH", "FLOW"):   # repeats: first runs favour high, second runs favour medium
            for r in rs:
                if r["type"] == t and r["repo"] == "R2" and r["effort"] == "high":
                    r.update(evidenced=30, id=r["id"] + "-a")
            rs.append(row(t, "R2", "high", 0.2, ev=0, rep=2, rid="%s-R2-high-z" % t))
        out = self._decide(rs)
        self.assertFalse(out["effort"]["stable"])
        self.assertEqual(out["effort"]["pricing_effort"], "high")
        self.assertIn(out["recommendation"], ("K1", "K2", "K3"))

    def test_high_without_multiplier_is_insufficient(self):
        rs = [r for r in full() if r["effort"] == "medium"] + [row("ARCH", "R1", "high", 0.3)]
        with self.assertRaises(analyze.Insufficient):
            analyze.Units(rs, "high", "mid", None)

    def _decide(self, rs):
        """decide() with preflight accepted (preflight itself is tested in test_preflight)."""
        orig = analyze.preflight
        analyze.preflight = lambda rows, p: {"accepted": True, "t1_valid": True}
        try:
            return analyze.decide(rs, [], None, self.rc2)
        finally:
            analyze.preflight = orig

    def test_fit_and_high_corner_envelope(self):
        rs = [row("ARCH", "R1", "medium", 0.2, x=22000, d_high=0.49),
              row("ARCH", "R2", "medium", 0.5, x=38000, d_high=0.51)]
        for t in ("INV", "FLOW", "GDPR", "TASK"):
            rs.append(row(t, "R1", "medium", 0.2))
        mid = analyze.Units(rs, "medium", "mid", None)
        hc = analyze.Units(rs, "medium", "hc", None)
        f = set()
        self.assertGreaterEqual(hc.at("ARCH", 60000, 60000, f), mid.at("ARCH", 60000, 60000, f))
        self.assertTrue(any("extrapolated" in x for x in f))

    def test_c_app_by_hand(self):
        u = analyze.Units(full(d=0.5), "medium", "mid", None)
        self.assertAlmostEqual(analyze.c_app(u, 3, 20000, set()), 9.75)

    def test_k1_largest_cell_and_ledger(self):
        d = analyze.select(full(), "medium", "mid", None, None)
        self.assertEqual((d["outcome"], d["cell"]), ("K1", {"components": 5, "lines": 60000}))
        self.assertAlmostEqual(d["ledger"]["B_api"], 59.64)

    def test_tie_break_prefers_components(self):
        old = C.BUDGET
        C.BUDGET = 73.0
        try:
            d = analyze.select(full(), "medium", "mid", None, None)
        finally:
            C.BUDGET = old
        self.assertEqual((d["outcome"], d["cell"]["components"]), ("K1", 4))

    def test_k3_on_floors(self):
        self.assertEqual(analyze.select(full(d=0.5), "medium", "mid", None, None)["outcome"], "K3")
        self.assertEqual(analyze.select(full(task=1.2), "medium", "mid", None, None)["outcome"], "K3")

    def test_unequal_subjects_and_capi(self):
        rs = full()
        for r in rs:
            if r["type"] == "TASK" and r["repo"] == "R2":
                r["d_low"] = r["d_high"] = 0.6
        u = analyze.Units(rs, "medium", "hc", None)
        lg = analyze.ledger(u, 4, 40000, 0.0, 0)
        val = {(r[0], r[2]): r[3] for r in lg["rows"]}
        self.assertGreater(val[("2", "S2")], val[("2", "S1")])           # private scenario dearer
        self.assertAlmostEqual(val[("C_api", "S2")], val[("2", "S2")])   # no 1.5x on scenarios
        self.assertAlmostEqual(val[("C_api", "application analysis")], 1.5 * val[("2", "D application analysis")])

    def test_invalidation_component_trace_to_ledger(self):
        rec = trace.parse(lines("component.jsonl"), "/app/src/server", "src/server")
        r = row("ARCH", "R2", "medium", 0.2, rid="ARCH-R2-M1")
        r.update(files=rec["files"], greps=rec["greps"], globs=rec["globs"])
        others = [row(t, "R2", "medium", 0.2, rid=i) for t, i in
                  (("ARCH", "ARCH2-R2-M"), ("INV", "INV-R2-M"), ("FLOW", "FLOW-R2-M1"), ("GDPR", "GDPR-R2-M"))]
        diff = ("diff --git a/src/server/orders.ts b/src/server/orders.ts\n--- a/src/server/orders.ts\n"
                "+++ b/src/server/orders.ts\n+x\n")
        f, notes = analyze.invalidation_fraction([r] + others, diff)
        self.assertAlmostEqual(f, 1 / 5)
        grep_diff = ("diff --git a/src/server/mail/other.ts b/src/server/mail/other.ts\n+sendMail(m)\n"
                     "diff --git a/src/client/mail.ts b/src/client/mail.ts\n+sendMail(m)\n")
        self.assertTrue(analyze.invalidated(r, analyze.parse_diff(grep_diff)))
        self.assertFalse(analyze.invalidated(r, analyze.parse_diff(grep_diff.split("diff --git a/src/client")[0]
                                                                   .replace("src/server/mail", "src/client"))))
        self.assertIsNone(analyze.invalidation_fraction(others, diff)[0])   # missing run: fallback
        u = analyze.Units(full(), "medium", "mid", None)
        self.assertNotEqual(analyze.ledger(u, 4, 40000, f, 0)["B_api"], analyze.ledger(u, 4, 40000, None, 0)["B_api"])

    def test_missing_locked_diff_is_error(self):
        wjson(os.path.join(self.tmp, "frozen", "lock.json"),
              {"inputs": {"R2/change.diff": "x"}, "subjects": {"R2": {"change": ["a", "b"]}}})
        with self.assertRaises(RuntimeError):
            analyze.load_diff(self.tmp)
        wjson(os.path.join(self.tmp, "frozen", "lock.json"), {"inputs": {}, "subjects": {"R2": {"change": None}}})
        self.assertIsNone(analyze.load_diff(self.tmp))

    def test_preflight(self):
        t0 = trace.summarize(trace.parse(lines("maxturns.jsonl"), "/subj"), [])
        t1rec = trace.parse(lines("t1.jsonl"), "/subj")
        rows = [dict(t0, type="T0"), {"type": "T1", "contexts": [9010, 10210], "bytes_read": 100,
                                       "t1_valid": len({r["path"] for r in t1rec["reads"]}) == 5}]
        pre = analyze.preflight(rows, self.rc2)
        self.assertEqual(pre["t0_initial_context_tokens"], 8005)
        self.assertTrue(pre["t0_cap_enforced"] and pre["t1_valid"])
        self.assertAlmostEqual(pre["tokens_per_byte"], 12.0)


# ---------------------------------------------------------------- freezing
def git(repo, *args):
    subprocess.run(["git", "-C", repo] + list(args), check=True, capture_output=True,
                   env=dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t",
                            GIT_COMMITTER_EMAIL="t@t"))


class Freeze(unittest.TestCase):
    def setUp(self):
        self.repo = tempfile.mkdtemp()
        git(self.repo, "init", "-q")
        self.put("api/package.json", json.dumps({"dependencies": {"express": "4"}}))
        self.put("web/package.json", json.dumps({"dependencies": {"next": "15"}}))
        self.put("api/src/routes.ts", "const r = express.Router();\nr.get('/a', h)\nimport Stripe from 'stripe'\n")
        self.put("api/prisma/schema.prisma", "model User {\n id Int\n}\nmodel Order {\n id Int\n}\n")
        self.put("web/app/shop/page.tsx", "export default function P() { return fetch('/x') }\n")
        self.commit("c1")
        self.put("api/src/routes.ts", "const r = express.Router();\nr.get('/b', h)\n")
        self.commit("c2")
        self.put("api/src/x.ts", "a\n")
        self.put("web/app/shop/page.tsx", "export default function P() { return null }\n")
        self.commit("c3")
        self.put("web/README.md", "# web\n")
        self.commit("c4")

    def tearDown(self):
        shutil.rmtree(self.repo)

    def put(self, p, text):
        full_ = os.path.join(self.repo, p)
        os.makedirs(os.path.dirname(full_), exist_ok=True)
        with open(full_, "w") as f:
            f.write(text)

    def commit(self, msg):
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", msg)

    def rev(self, ref):
        return subprocess.run(["git", "-C", self.repo, "rev-parse", ref], capture_output=True, text=True).stdout.strip()

    def test_select_change_cross_component(self):
        comps = [c["path"] for c in freeze.components(self.repo)]
        self.assertEqual(sorted(comps), ["api", "web"])
        self.assertEqual(freeze.select_change(self.repo, self.rev("HEAD"), comps),
                         (self.rev("HEAD~2"), self.rev("HEAD~1")))

    def test_scrub_and_tests_excluded(self):
        self.put("api/.env", "SECRET=1\n")
        self.put("api/.env.example", "SECRET=\n")
        self.put("api/certs/server.pem", "x")
        self.put("api/src/routes.test.ts", "fetch('x')\n")
        self.put("api/__tests__/a.ts", "fetch('x')\n")
        self.commit("c5")
        dest = os.path.join(tempfile.mkdtemp(), "exp")
        try:
            root, removed = freeze.export(self.repo, "HEAD", dest)
            self.assertEqual(sorted(removed), ["api/.env", "api/certs/server.pem"])
            self.assertTrue(os.path.exists(os.path.join(root, "api/.env.example")))
            files = freeze.code_files(os.path.join(root, "api"))
            self.assertFalse(any("test" in f for f in files))
        finally:
            shutil.rmtree(os.path.dirname(dest))

    def test_coverage_items(self):
        comps = freeze.components(self.repo)
        a1, _ = freeze.coverage(self.repo, "INV", "api", comps)
        self.assertEqual(a1, freeze.coverage(self.repo, "INV", "api", comps)[0])
        self.assertEqual([i["id"] for i in a1], ["INV-001", "INV-002"])
        self.put("web/lib/http.ts", "import axios from 'axios'\nexport const http = axios.create({})\n")
        self.put("web/app/layout.tsx", "export default function L() { return null }\n")
        texts = [i["text"] for i in freeze.coverage(self.repo, "ARCH", "web", comps)[0]]
        self.assertIn("Page or layout app/layout.tsx", texts)
        self.assertIn("Outbound HTTP client module lib/http.ts", texts)
        flows = freeze.coverage(self.repo, "FLOW", ".", comps)[0]
        self.assertTrue(all(f["text"].startswith("Candidate external calls") for f in flows))

    def test_sink_pattern(self):
        hits = ("fetch('/x')", "axios.post(u)", "apiClient.get('/a')", "axiosInstance.post(u)", "builder.query({",
                "fetchBaseQuery({ baseUrl })", "cloudinary.uploader.upload_stream(", "stripe.checkout.sessions.create(",
                "transporter.sendMail(m)", "s3.send(new PutObjectCommand(p))")
        misses = ("router.get('/a', h)", "apiRouter.post('/b', h)", "app.get('/c', h)", "prisma.user.create({",
                  "logger.info('x')")
        for h in hits:
            self.assertTrue(freeze.SINK.search(h), h)
        for m in misses:
            self.assertFalse(freeze.SINK.search(m), m)

    def test_templates_and_tasks(self):
        tpl = freeze.templates()
        items = [{"id": "X-001", "text": "t"}]
        extra = {"prior_path": "{prior_path}", "requirement": tpl["REQ9"], "finding": "f"}
        for typ in ("ARCH", "INV", "FLOW", "GDPR", "BUSPROC", "BIZCTX", "EXPLAIN"):
            self.assertIn("X-001", freeze.render(tpl, typ, items, "s", extra))
        self.assertNotIn("loyalty", tpl["TASK_R2"].lower())   # unrelated to evaluation scenario S7
        self.assertNotIn("points", tpl["TASK_R2"].lower())

    def test_build_prior(self):
        home = tempfile.mkdtemp()
        try:
            for rid, typ in (("ARCH-R2-M1", "ARCH"), ("INV-R2-M", "INV"), ("FLOW-R2-M1", "FLOW")):
                d = os.path.join(home, "runs", rid, "attempt-01")
                os.makedirs(d)
                shutil.copy(os.path.join(FIX, "component.jsonl"), os.path.join(d, "stream.jsonl"))
                wjson(os.path.join(d, "attempt.json"), {"state": "valid", "scope_root": "/app/src/server",
                                                        "scope": "src/server", "app_root": "/x/R2@abc"})
            wjson(os.path.join(home, "frozen", "lock.json"), {"inputs": {}, "subjects": {}})
            b = freeze.build_prior("R2", home)
            self.assertEqual(len(b["claims"]), 3)   # one valid claim per source; the prior-fixture citation dropped
            self.assertEqual(b["claims"][0]["locators"][0]["path"], "src/server/orders.ts")
            self.assertEqual(b["sources"][0]["snapshot"], "abc")
            self.assertIn("R2/prior.json", json.loads(run.slurp(os.path.join(home, "frozen", "lock.json")))["inputs"])
            os.makedirs(os.path.join(home, "runs", "GDPR-R2-M"))
            with self.assertRaises(SystemExit):     # immutable once a dependent run has launched
                freeze.build_prior("R2", home)
        finally:
            shutil.rmtree(home)

    def test_build_run_inputs(self):
        home = tempfile.mkdtemp()
        old = C.E5_HOME
        C.E5_HOME = home
        try:
            comps, tpl, lock = freeze.components(self.repo), freeze.templates(), {"inputs": {}}
            for r in freeze.matrix():
                if r["repo"] == "R2" and r["type"] in ("ARCH", "GDPR", "EXPLAIN") or r["id"] == "T1-R1":
                    freeze.build_run(r, self.repo, comps, tpl, lock)
            meta = json.loads(run.slurp(os.path.join(home, "frozen", "R2", "ARCH-R2-M1", "inputs.json")))
            self.assertEqual(meta["scope_root"], os.path.join(self.repo, "api"))
            meta2 = json.loads(run.slurp(os.path.join(home, "frozen", "R2", "ARCH2-R2-M", "inputs.json")))
            self.assertEqual(meta2["scope_root"], os.path.join(self.repo, "web"))
            ex = json.loads(run.slurp(os.path.join(home, "frozen", "R2", "EXPLAIN-R2-M", "inputs.json")))
            self.assertEqual(ex["items_total"], 1)
            self.assertIn("Candidate finding to verify",
                          run.slurp(os.path.join(home, "frozen", "R2", "EXPLAIN-R2-M", "user.md")))
            self.assertTrue(all(len(v) == 64 for v in lock["inputs"].values()))
        finally:
            C.E5_HOME = old
            shutil.rmtree(home)

    def test_matrix_shape(self):
        m = freeze.matrix()
        self.assertLessEqual(len(m), C.MAX_LAUNCHES)
        self.assertEqual(sum(1 for r in m if r["optional"] == "no"), 26)
        for b in set(r["batch"] for r in m):
            self.assertLessEqual(sum(1 for r in m if r["batch"] == b), 6)
        order = [r["id"] for r in m]
        for repo, deps in (("R1", ("ARCH-R1-M", "INV-R1-M", "FLOW-R1-M")),
                           ("R2", ("ARCH-R2-M1", "INV-R2-M", "FLOW-R2-M1"))):
            first = min(order.index(r["id"]) for r in m if r["repo"] == repo and r["type"] in freeze.PRIOR_USERS)
            self.assertTrue(all(order.index(d) < first for d in deps))
        self.assertTrue(set(C.INVALIDATION_RUNS) <= set(order))


if __name__ == "__main__":
    unittest.main()
