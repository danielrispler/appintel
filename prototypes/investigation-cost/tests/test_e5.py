"""Offline tests for the E5 runner, parser and arithmetic. No model, no network.

Run: python3 -m unittest discover -s prototypes/investigation-cost/tests
"""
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


def lines(name):
    with open(os.path.join(FIX, name)) as f:
        return f.readlines()


# ---------------------------------------------------------------- billing gate
class Gate(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.conf = os.path.join(self.tmp, "conf.json")
        self.write(self.conf, {"extra_usage_disabled": True, "approved_auth": {"email": "o@x", "orgId": "1"}})
        self.ok_status = json.dumps({"loggedIn": True, "authMethod": "claude.ai", "email": "o@x", "orgId": "1"})

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def write(self, p, data):
        with open(p, "w") as f:
            json.dump(data, f)

    def gate(self, env=None, settings=(), status=None, code=0, conf=None):
        return billing_gate.gate(env=env or {"PATH": "/bin"}, settings=list(settings),
                                 profile_dir=os.path.join(self.tmp, "noprofiles"),
                                 confirmation=conf or self.conf,
                                 auth_runner=lambda e: (status or self.ok_status, code))

    def test_passes_clean(self):
        self.assertEqual(self.gate()["authMethod"], "claude.ai")

    def test_refuses_env(self):
        for k in ("ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL", "CLAUDE_CODE_USE_BEDROCK",
                  "CLAUDE_CODE_USE_VERTEX", "AWS_BEARER_TOKEN_BEDROCK", "CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_PROFILE"):
            with self.assertRaises(billing_gate.Refused, msg=k):
                self.gate(env={k: "x"})

    def test_refuses_settings(self):
        s = os.path.join(self.tmp, "settings.json")
        for data in ({"apiKeyHelper": "/bin/key"}, {"env": {"ANTHROPIC_API_KEY": "k"}},
                     {"forceLoginMethod": "console"}):
            self.write(s, data)
            with self.assertRaises(billing_gate.Refused):
                self.gate(settings=[s])

    def test_refuses_profiles(self):
        d = os.path.join(self.tmp, "configs")
        os.makedirs(d)
        open(os.path.join(d, "default"), "w").close()
        with self.assertRaises(billing_gate.Refused):
            billing_gate.check_profiles(d)

    def test_refuses_confirmation(self):
        with self.assertRaises(billing_gate.Refused):
            self.gate(conf=os.path.join(self.tmp, "missing.json"))
        bad = os.path.join(self.tmp, "bad.json")
        self.write(bad, {"extra_usage_disabled": False, "approved_auth": {"email": "o@x"}})
        with self.assertRaises(billing_gate.Refused):
            self.gate(conf=bad)

    def test_refuses_auth_status(self):
        for status, code in ((json.dumps({"authMethod": "api_key", "email": "o@x", "orgId": "1"}), 0),
                             (self.ok_status, 1), ("not json", 0),
                             (json.dumps({"authMethod": "claude.ai", "email": "other@x", "orgId": "1"}), 0),
                             (json.dumps({"authMethod": "claude.ai", "email": "o@x"}), 0)):
            with self.assertRaises(billing_gate.Refused):
                self.gate(status=status, code=code)

    def test_init_check(self):
        ok = json.loads(lines("success.jsonl")[0])
        self.assertIsNone(billing_gate.check_init(ok))
        self.assertIn("apiKeySource", billing_gate.check_init(json.loads(lines("apikey.jsonl")[0])))
        self.assertIn("unexpected tools", billing_gate.check_init(dict(ok, tools=["Read", "Bash"])))


# ---------------------------------------------------------------- runner
class FakeProc:
    def __init__(self, out_lines):
        self.stdout = io.StringIO("".join(out_lines))
        self.signals, self.returncode = [], 0

    def send_signal(self, s):
        self.signals.append(s)

    def wait(self):
        return 0


class Runner(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp()
        self.subject = tempfile.mkdtemp()
        self.row = {"id": "ARCH-R1-M", "repo": "R1", "type": "ARCH", "effort": "medium", "repeat": "1"}
        fz = os.path.join(self.home, "frozen", "R1", "ARCH-R1-M")
        os.makedirs(fz)
        for n, t in (("user.md", "prompt {prior_path}"), ("system.md", "sys"), ("schema.json", "{}")):
            with open(os.path.join(fz, n), "w") as f:
                f.write(t)
        self.inputs = {"scope_root": self.subject, "app_root": self.subject, "needs_prior": False}
        with open(os.path.join(fz, "inputs.json"), "w") as f:
            json.dump(self.inputs, f)

    def tearDown(self):
        shutil.rmtree(self.home)
        shutil.rmtree(self.subject)

    def test_gate_refusal_never_launches(self):
        called = []

        def refuse():
            raise billing_gate.Refused("no")

        with self.assertRaises(SystemExit) as cm:
            run.run("ARCH-R1-M", gate=refuse, popen=lambda *a, **k: called.append(1), home=self.home)
        self.assertIn("REFUSED", str(cm.exception))
        self.assertEqual(called, [])
        self.assertFalse(os.path.exists(os.path.join(self.home, "runs")))

    def test_paths_outside_subject(self):
        p, inputs, user = run.prepare(self.row, home=self.home)
        self.assertFalse(run.inside(p["run"], self.subject))
        self.assertTrue(run.inside(p["fixtures"], p["run"]))
        argv = run.build_argv(self.row, p, inputs, user)
        for flag in ("--restricted", "--safe-mode", "--strict-mcp-config", "--no-session-persistence"):
            self.assertIn(flag, argv)
        self.assertEqual(argv[argv.index("--tools") + 1], "Read,Grep,Glob")
        self.assertEqual(argv[argv.index("--add-dir") + 1], p["fixtures"])
        self.assertEqual(argv[argv.index("--max-turns") + 1], str(C.MAX_TURNS))
        self.assertEqual(run.build_argv(dict(self.row, type="T0"), p, inputs, user)[
            argv.index("--max-turns") + 1], "1")
        with self.assertRaises(SystemExit):  # exists and no --rerun
            run.prepare(self.row, home=self.home)

    def test_refuses_run_dir_inside_subject(self):
        bad = dict(self.inputs, scope_root=self.home)
        with open(os.path.join(self.home, "frozen", "R1", "ARCH-R1-M", "inputs.json"), "w") as f:
            json.dump(bad, f)
        with self.assertRaises(SystemExit):
            run.prepare(self.row, home=self.home)

    def test_prior_required_and_substituted(self):
        with open(os.path.join(self.home, "frozen", "R1", "ARCH-R1-M", "inputs.json"), "w") as f:
            json.dump(dict(self.inputs, needs_prior=True), f)
        with self.assertRaises(SystemExit):
            run.prepare(self.row, home=self.home)
        shutil.rmtree(os.path.join(self.home, "runs"))
        with open(os.path.join(self.home, "frozen", "R1", "prior.json"), "w") as f:
            f.write("[]")
        p, _, user = run.prepare(self.row, home=self.home)
        self.assertEqual(user, "prompt " + os.path.join(p["fixtures"], "prior.json"))

    def test_init_problem_stops_stream(self):
        p, inputs, user = run.prepare(self.row, home=self.home)
        proc = FakeProc(lines("apikey.jsonl") + lines("success.jsonl")[1:])
        problem, _ = run.launch(["x"], self.subject, p, 60, popen=lambda *a, **k: proc)
        self.assertIn("apiKeySource", problem)
        self.assertTrue(proc.signals)
        self.assertEqual(run.slurp(p["stream"]).count("\n"), 1)

    def test_clean_stream_recorded(self):
        p, inputs, user = run.prepare(self.row, home=self.home)
        proc = FakeProc(lines("success.jsonl"))
        problem, _ = run.launch(["x"], self.subject, p, 60, popen=lambda *a, **k: proc)
        self.assertIsNone(problem)
        self.assertEqual(run.slurp(p["stream"]), "".join(lines("success.jsonl")))


# ---------------------------------------------------------------- parsing and cost
IDS = ["ARCH-001", "ARCH-002", "ARCH-003", "ARCH-004"]


class Parse(unittest.TestCase):
    def setUp(self):
        self.rec = trace.parse(lines("success.jsonl"), "/subj")
        self.s = trace.summarize(self.rec, IDS)

    def test_turns_and_usage(self):
        self.assertEqual(self.s["turns"], 3)            # parallel calls share m1; subagent ignored
        self.assertEqual(self.s["contexts"], [10010, 11010, 15010])
        self.assertEqual((self.s["I"], self.s["W"], self.s["R"], self.s["O"]), (30, 14000, 22000, 3000))
        self.assertAlmostEqual(self.s["reconcile_gap"], 0.0)
        self.assertIn("claude-haiku-5-5", self.s["other_models"])
        self.assertFalse(self.s["censored"])

    def test_returned_ranges(self):
        self.assertEqual(self.rec["returned"]["src/a.ts"], [1, 2, 3, 4, 5])
        self.assertEqual(self.rec["returned"]["src/b.ts"], [7, 9])

    def test_dispositions(self):
        d = self.s
        self.assertEqual((d["answered"], d["evidenced"], d["questions"], d["missing"]), (3, 2, 1, 0))
        self.assertEqual((d["duplicates"], d["unknown_ids"], d["claims"]), (1, 1, 3))
        self.assertEqual((d["locators"], d["valid_locators"]), (3, 2))
        self.assertFalse(trace.locator_valid({"path": "src/a.ts", "start_line": 3, "end_line": 2},
                                             self.rec["returned"]))

    def test_censored(self):
        s = trace.summarize(trace.parse(lines("maxturns.jsonl"), "/subj"), IDS)
        self.assertTrue(s["censored"])
        self.assertEqual(s["subtype"], "error_max_turns")
        self.assertEqual(s["missing"], 4)

    def test_costs_by_hand(self):
        self.assertAlmostEqual(cost.raw(self.s), 0.08226)
        self.assertAlmostEqual(cost.warm(self.s), 0.06726)
        self.assertAlmostEqual(cost.cold(self.s), 0.069627)
        self.assertAlmostEqual(cost.proposal(self.s, "low"), 0.002001)
        self.assertAlmostEqual(cost.proposal(self.s, "high"), 0.013004)
        self.assertAlmostEqual(cost.d_cost(self.s, "low"), 0.071628)
        self.assertAlmostEqual(cost.d_cost(self.s, "high"), 0.082631)

    def test_cold_compaction(self):
        s = dict(self.s, contexts=[1000, 5000, 2000], O=0)
        self.assertAlmostEqual(cost.cold(s), (1000 * 2.5 + 1000 * 0.1 + 4000 * 2.5 + 2000 * 2.5) / 1e6)


# ---------------------------------------------------------------- analysis
def row(t, repo, effort, d, ev=10, x=None, app=20000, rid=None, censored=False, role="core", rep=1, turns=20):
    return {"id": rid or "%s-%s-%s-%d-%s" % (t, repo, effort, rep, role), "type": t, "repo": repo,
            "scope": role, "scope_role": role, "effort": effort, "repeat": rep, "scope_lines": x or app,
            "app_lines": app, "censored": censored, "d_low": d, "d_high": d, "evidenced": ev, "turns": turns,
            "gate_ok": True, "init_problem": None, "read_set": [], "grep_patterns": [], "glob_patterns": []}


def full(d=0.2, task=0.3, hi_ev=10, hi_cost=None):
    rs = []
    for t in analyze.CORE:
        for repo in ("R1", "R2"):
            rs.append(row(t, repo, "medium", d))
            rs.append(row(t, repo, "high", hi_cost or d, ev=hi_ev))
    rs.append(row("TASK", "R2", "medium", task))
    return rs


class Analysis(unittest.TestCase):
    def test_insufficient(self):
        rs = [r for r in full() if not (r["type"] == "INV" and r["repo"] == "R2" and r["effort"] == "medium")]
        self.assertEqual(analyze.validity(rs)[0], "INSUFFICIENT EVIDENCE")
        rs = full()
        rs[0]["init_problem"] = "x"
        self.assertEqual(analyze.validity(rs)[0], "INVALID")

    def test_effort_rule(self):
        self.assertEqual(analyze.effort_choice(full(hi_ev=11))["choice"], "medium")          # +10%
        self.assertEqual(analyze.effort_choice(full(hi_ev=13, hi_cost=0.29))["choice"], "high")
        self.assertEqual(analyze.effort_choice(full(hi_ev=13, hi_cost=0.31))["choice"], "medium")  # >1.5x

    def test_fit_line_and_floor(self):
        rs = [row("ARCH", "R1", "medium", 0.2, x=1000), row("ARCH", "R2", "medium", 0.4, x=3000)]
        f = analyze.fit(rs, "ARCH", "medium", "mid")
        self.assertAlmostEqual(f["b"], 1e-4)
        self.assertAlmostEqual(analyze.predict(f, 2000), 0.3)
        self.assertAlmostEqual(analyze.predict(f, 500), 0.2)

    def test_repeats_mean_mid_max_hc(self):
        rs = [row("ARCH", "R2", "medium", 0.2, rep=1), row("ARCH", "R2", "medium", 0.4, rep=2, rid="b")]
        self.assertAlmostEqual(analyze.fit(rs, "ARCH", "medium", "mid")["a"], 0.3)
        self.assertAlmostEqual(analyze.fit(rs, "ARCH", "medium", "hc")["a"], 0.4)
        rs[1]["censored"] = True
        self.assertAlmostEqual(analyze.fit(rs, "ARCH", "medium", "hc")["a"], 0.6)

    def test_c_app_by_hand(self):
        u = analyze.Units(full(d=0.5), "medium", "mid")
        self.assertAlmostEqual(analyze.c_app(u, 3, 20000), 9.75)

    def test_k1_largest_cell_and_ledger(self):
        d = analyze.select(full(), "medium", "mid", None)
        self.assertEqual((d["outcome"], d["cell"]), ("K1", {"components": 5, "lines": 60000}))
        self.assertAlmostEqual(d["ledger"]["B_api"], 59.64)
        self.assertEqual(sum(1 for r in d["ledger"]["rows"] if r[2].startswith("S")), 7 + 1)  # 7 + C_api S2/S7

    def test_tie_break_prefers_components(self):
        old = C.BUDGET
        C.BUDGET = 73.0
        try:
            d = analyze.select(full(), "medium", "mid", None)
        finally:
            C.BUDGET = old
        self.assertEqual((d["outcome"], d["cell"]["components"]), ("K1", 4))

    def test_k3_on_floor(self):
        self.assertEqual(analyze.select(full(d=0.5), "medium", "mid", None)["outcome"], "K3")
        self.assertEqual(analyze.select(full(task=1.2), "medium", "mid", None)["outcome"], "K3")

    def test_invalidation(self):
        diff = "--- a/api/src/orders.ts\n+++ b/api/src/orders.ts\n+  stripe.refunds.create(x)\n"
        rs = [row("ARCH", "R2", "medium", 0.2), row("INV", "R2", "medium", 0.2), row("FLOW", "R2", "medium", 0.2)]
        rs[0]["read_set"] = ["api/src/orders.ts"]
        rs[1]["grep_patterns"] = ["model \\w+"]
        rs[2]["grep_patterns"] = ["stripe\\."]
        self.assertAlmostEqual(analyze.invalidation_fraction(rs, diff), 2 / 3)
        self.assertEqual(analyze.affected(2 / 3, 22, "mid"), 15)
        self.assertEqual(analyze.affected(0.0, 22, "hc"), C.A_MIN_HC)

    def test_decide_end_to_end(self):
        out = analyze.decide(full(), "")
        self.assertEqual(out["recommendation"], "K1")
        self.assertIn("ARCH", out["turn_ceilings"])
        self.assertEqual(out["turn_ceilings"]["ARCH"], 30)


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
        x, y = freeze.select_change(self.repo, self.rev("HEAD"), comps)
        self.assertEqual((x, y), (self.rev("HEAD~2"), self.rev("HEAD~1")))

    def test_coverage_ids_deterministic(self):
        comps = freeze.components(self.repo)
        a1, n1 = freeze.coverage(self.repo, "INV", "api", comps)
        a2, _ = freeze.coverage(self.repo, "INV", "api", comps)
        self.assertEqual(a1, a2)
        self.assertEqual([i["id"] for i in a1], ["INV-001", "INV-002"])
        self.assertIn("Order", a1[0]["text"])
        arch, _ = freeze.coverage(self.repo, "ARCH", "api", comps)
        self.assertTrue(any("routes.ts" in i["text"] for i in arch))

    def test_next_component_arch_items(self):
        self.put("web/lib/http.ts", "import axios from 'axios'\nexport const http = axios.create({})\n")
        self.put("web/app/layout.tsx", "export default function L() { return null }\n")
        arch, _ = freeze.coverage(self.repo, "ARCH", "web", freeze.components(self.repo))
        texts = [i["text"] for i in arch]
        self.assertIn("Page or layout app/shop/page.tsx", texts)
        self.assertIn("Page or layout app/layout.tsx", texts)
        self.assertIn("Outbound HTTP client module lib/http.ts", texts)
        api_arch, _ = freeze.coverage(self.repo, "ARCH", "api", freeze.components(self.repo))
        self.assertFalse(any(t["text"].startswith("Page") for t in api_arch))  # express component

    def test_sink_pattern(self):
        hits = ("fetch('/x')", "axios.post(u)", "apiClient.get('/a')", "axiosInstance.post(u)",
                "builder.query({", "fetchBaseQuery({ baseUrl })", "cloudinary.uploader.upload_stream(",
                "stripe.checkout.sessions.create(", "transporter.sendMail(m)", "s3.send(new PutObjectCommand(p))")
        misses = ("router.get('/a', h)", "apiRouter.post('/b', h)", "app.get('/c', h)", "prisma.user.create({",
                  "logger.info('x')")
        for h in hits:
            self.assertTrue(freeze.SINK.search(h), h)
        for m in misses:
            self.assertFalse(freeze.SINK.search(m), m)

    def test_sampling_cap(self):
        items, total = freeze.sample([(str(i).zfill(3), "t") for i in range(100)])
        self.assertEqual(total, 100)
        self.assertLessEqual(len(items), C.ITEM_CAP)

    def test_templates_render(self):
        tpl = freeze.templates()
        items = [{"id": "X-001", "text": "t"}]
        extra = {"prior_path": "{prior_path}", "requirement": tpl["REQ9"], "finding": "f"}
        for typ in ("ARCH", "INV", "FLOW", "GDPR", "BUSPROC", "BIZCTX", "EXPLAIN"):
            out = freeze.render(tpl, typ, items, "s", extra)
            self.assertIn("X-001", out)
        for repo in ("R1", "R2"):
            self.assertIn("{prior_path}", freeze.render(tpl, "TASK", items, "s", dict(extra, body="TASK_" + repo)))
        self.assertIn("f.ts", freeze.render(tpl, "T0", [], "s", {"file": "f.ts"}))
        sch = freeze.schema("ARCH", ["X-001"])
        self.assertEqual(sch["properties"]["items"]["items"]["properties"]["id"]["enum"], ["X-001"])

    def test_build_run_inputs(self):
        home = tempfile.mkdtemp()
        old = C.E5_HOME
        C.E5_HOME = home
        try:
            comps, tpl, lock = freeze.components(self.repo), freeze.templates(), {"inputs": {}}
            for r in freeze.matrix():
                if r["repo"] == "R2" and r["type"] in ("ARCH", "GDPR", "TASK", "T0", "T1", "EXPLAIN") \
                        or r["id"] == "T1-R1":
                    freeze.build_run(r, self.repo, comps, tpl, lock)
            meta = json.loads(run.slurp(os.path.join(home, "frozen", "R2", "ARCH-R2-M1", "inputs.json")))
            self.assertEqual(meta["scope_root"], os.path.join(self.repo, "api"))   # express component
            meta2 = json.loads(run.slurp(os.path.join(home, "frozen", "R2", "ARCH2-R2-M", "inputs.json")))
            self.assertEqual(meta2["scope_root"], os.path.join(self.repo, "web"))  # second scope
            g = json.loads(run.slurp(os.path.join(home, "frozen", "R2", "GDPR-R2-M", "inputs.json")))
            self.assertTrue(g["needs_prior"])
            self.assertEqual(g["item_ids"], ["GDPR-001", "GDPR-002"])
            self.assertIn("{prior_path}", run.slurp(os.path.join(home, "frozen", "R2", "GDPR-R2-M", "user.md")))
            self.assertTrue(json.loads(run.slurp(os.path.join(home, "frozen", "R1", "T1-R1", "inputs.json")))["bytes_read"])
            self.assertTrue(all(len(v) == 64 for v in lock["inputs"].values()))
        finally:
            C.E5_HOME = old
            shutil.rmtree(home)

    def test_matrix_shape(self):
        m = freeze.matrix()
        self.assertLessEqual(len(m), 30)
        self.assertEqual(sum(1 for r in m if r["optional"] == "no"), 26)
        for b in set(r["batch"] for r in m):
            self.assertLessEqual(sum(1 for r in m if r["batch"] == b), 6)
        order = [r["id"] for r in m]
        for repo, deps in (("R1", ("ARCH-R1-M", "INV-R1-M", "FLOW-R1-M")),
                           ("R2", ("ARCH-R2-M1", "INV-R2-M", "FLOW-R2-M1"))):
            first_dependent = min(order.index(r["id"]) for r in m if r["repo"] == repo
                                  and r["type"] in ("GDPR", "TASK", "BUSPROC", "EXPLAIN"))
            self.assertTrue(all(order.index(d) < first_dependent for d in deps))


if __name__ == "__main__":
    unittest.main()
