"""Launch one E5 run: python3 run.py RUN_ID [--rerun]

Order: billing gate (refuses before any launch) -> per-run directory outside the subject
tree -> claude -p with the frozen inputs -> init check on the live stream (second line).
The model can read only the scope root and the run's fixtures directory.
"""
import csv
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import threading
import time

import billing_gate
import e5conf as C

HERE = os.path.dirname(os.path.abspath(__file__))


def slurp(path):
    with open(path) as f:
        return f.read()


def row_for(run_id):
    with open(os.path.join(HERE, "matrix.csv")) as f:
        for r in csv.DictReader(f):
            if r["id"] == run_id:
                return r
    raise SystemExit("unknown run id %s" % run_id)


def paths(row, home=None):
    home = home or C.E5_HOME
    frozen = os.path.join(home, "frozen", row["repo"], row["id"])
    run_dir = os.path.join(home, "runs", row["id"])
    return {"frozen": frozen, "run": run_dir, "fixtures": os.path.join(run_dir, "fixtures"),
            "stream": os.path.join(run_dir, "stream.jsonl"), "stderr": os.path.join(run_dir, "stderr.txt"),
            "meta": os.path.join(run_dir, "meta.json"),
            "prior": os.path.join(home, "frozen", row["repo"], "prior.json")}


def inside(child, parent):
    child, parent = os.path.realpath(child), os.path.realpath(parent)
    return child == parent or child.startswith(parent + os.sep)


def build_argv(row, p, inputs, user_text):
    effort = row["effort"]
    if effort not in C.EFFORTS:
        raise SystemExit("bad effort %r" % effort)
    max_turns = "1" if row["type"] == "T0" else str(C.MAX_TURNS)   # T0 is built to hit the cap
    return [C.CLAUDE_BIN, "-p", user_text,
            "--model", C.MODEL, "--effort", effort, "--max-turns", max_turns,
            "--tools", "Read,Grep,Glob", "--allowedTools", "Read,Grep,Glob", "--disallowedTools", "mcp__*",
            "--permission-mode", "dontAsk", "--permission-prompts", "none",
            "--restricted", "--safe-mode", "--strict-mcp-config", "--disable-slash-commands",
            "--add-dir", p["fixtures"],
            "--system-prompt-file", os.path.join(p["frozen"], "system.md"),
            "--json-schema", slurp(os.path.join(p["frozen"], "schema.json")),
            "--output-format", "stream-json", "--verbose", "--no-session-persistence",
            "--max-budget-usd", C.MAX_BUDGET_USD]


def prepare(row, home=None, rerun=False):
    p = paths(row, home)
    with open(os.path.join(p["frozen"], "inputs.json")) as f:
        inputs = json.load(f)
    if inside(p["run"], inputs["scope_root"]) or inside(p["run"], inputs["app_root"]):
        raise SystemExit("run directory must be outside the subject tree")
    if os.path.exists(p["run"]):
        if not rerun:
            raise SystemExit("run %s exists; pass --rerun to discard it and run again" % row["id"])
        stamp = time.strftime("%Y%m%dT%H%M%S")
        shutil.move(p["run"], p["run"] + ".discarded-" + stamp)
    os.makedirs(p["fixtures"])
    user = slurp(os.path.join(p["frozen"], "user.md"))
    if inputs.get("needs_prior"):
        if not os.path.exists(p["prior"]):
            raise SystemExit("prior bundle for %s not built (freeze.py prior %s)" % (row["repo"], row["repo"]))
        shutil.copy(p["prior"], os.path.join(p["fixtures"], "prior.json"))
        user = user.replace("{prior_path}", os.path.join(p["fixtures"], "prior.json"))
    return p, inputs, user


def launch(argv, cwd, p, timeout_s, popen=subprocess.Popen):
    """Stream stdout to disk; stop at once if the init event shows anything but the subscription."""
    problem = None
    with open(p["stream"], "w") as out, open(p["stderr"], "w") as err:
        proc = popen(argv, cwd=cwd, stdout=subprocess.PIPE, stderr=err, text=True, env=dict(os.environ))
        timer = threading.Timer(timeout_s, lambda: proc.send_signal(signal.SIGINT))
        timer.start()
        try:
            for line in proc.stdout:
                out.write(line)
                if problem is None and '"subtype":"init"' in line.replace(" ", ""):
                    problem = billing_gate.check_init(json.loads(line))
                    if problem:
                        proc.send_signal(signal.SIGTERM)
                        break
            proc.wait()
        finally:
            timer.cancel()
    return problem, proc.returncode


def run(run_id, rerun=False, gate=billing_gate.gate, popen=subprocess.Popen, home=None):
    row = row_for(run_id)
    try:
        auth = gate()
    except billing_gate.Refused as e:
        raise SystemExit("REFUSED before launch: %s" % e)
    p, inputs, user = prepare(row, home, rerun)
    argv = build_argv(row, p, inputs, user)
    started = time.time()
    problem, code = launch(argv, inputs["scope_root"], p, C.WALL_TIMEOUT_S, popen)
    meta = dict(row, **inputs)
    meta.update({"repeat": int(row["repeat"]), "gate_ok": True, "auth_method": auth.get("authMethod"),
                 "init_problem": problem, "exit_code": code, "started": started, "ended": time.time(),
                 "argv_sha256": hashlib.sha256(json.dumps(argv[3:]).encode()).hexdigest(),
                 "prompt_sha256": hashlib.sha256(user.encode()).hexdigest()})
    with open(p["meta"], "w") as f:
        json.dump(meta, f, indent=1)
    if problem:
        raise SystemExit("STOPPED: %s. Stop E5 and report." % problem)
    return meta


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    run(sys.argv[1], rerun="--rerun" in sys.argv)
