"""Launch one E5 attempt: python3 run.py RUN_ID [--rerun REASON]

run() is the single generating entry point. It calls the billing gate, verifies the frozen
input and prior hashes against the lock, enforces the launch limit, records the attempt
before launching, and checks the stream live. launch() refuses anything but a Cleared
object from the gate. An invalid attempt writes a STOP marker that every later call respects.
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
import trace

HERE = os.path.dirname(os.path.abspath(__file__))


class Stop(Exception):
    pass


def slurp(path):
    with open(path) as f:
        return f.read()


def sha_file(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def row_for(run_id):
    with open(os.path.join(HERE, "matrix.csv")) as f:
        for r in csv.DictReader(f):
            if r["id"] == run_id:
                return r
    raise Stop("unknown run id %s" % run_id)


def paths(row, home):
    return {"frozen": os.path.join(home, "frozen", row["repo"], row["id"]),
            "run": os.path.join(home, "runs", row["id"]),
            "prior": os.path.join(home, "frozen", row["repo"], "prior.json"),
            "lock": os.path.join(home, "frozen", "lock.json")}


def inside(child, parent):
    child, parent = os.path.realpath(child), os.path.realpath(parent)
    return child == parent or child.startswith(parent + os.sep)


def attempts(run_dir):
    if not os.path.isdir(run_dir):
        return []
    out = []
    for d in sorted(os.listdir(run_dir)):
        f = os.path.join(run_dir, d, "attempt.json")
        if d.startswith("attempt-") and os.path.exists(f):
            out.append((os.path.join(run_dir, d), json.loads(slurp(f))))
    return out


def launch_count(home):
    runs = os.path.join(home, "runs")
    return sum(len(attempts(os.path.join(runs, r))) for r in os.listdir(runs)) if os.path.isdir(runs) else 0


def write_stop(home, reason):
    os.makedirs(home, exist_ok=True)
    with open(os.path.join(home, "STOP"), "w") as f:
        f.write("%s %s\n" % (time.strftime("%Y-%m-%dT%H:%M:%S"), reason))


def verify_inputs(row, p, inputs):
    """Every frozen input and, where needed, the prior bundle must match the lock."""
    if not os.path.exists(p["lock"]):
        raise Stop("lock missing: %s" % p["lock"])
    lock = json.loads(slurp(p["lock"]))["inputs"]
    for name in ("user.md", "schema.json", "system.md", "inputs.json"):
        key = "%s/%s/%s" % (row["repo"], row["id"], name)
        if lock.get(key) != sha_file(os.path.join(p["frozen"], name)):
            raise Stop("frozen input %s does not match the lock" % key)
    if inputs.get("needs_prior"):
        key = "%s/prior.json" % row["repo"]
        if not os.path.exists(p["prior"]) or lock.get(key) != sha_file(p["prior"]):
            raise Stop("prior bundle for %s missing or not matching the lock" % row["repo"])


def build_argv(row, p, fixtures):
    if row["effort"] not in C.EFFORTS:
        raise Stop("bad effort %r" % row["effort"])
    max_turns = "1" if row["type"] == "T0" else str(C.MAX_TURNS)   # T0 is built to hit the cap
    return ["--model", C.MODEL, "--effort", row["effort"], "--max-turns", max_turns,
            "--tools", "Read,Grep,Glob", "--allowedTools", "Read,Grep,Glob", "--disallowedTools", "mcp__*",
            "--permission-mode", "dontAsk", "--permission-prompts", "none",
            "--restricted", "--safe-mode", "--strict-mcp-config", "--disable-slash-commands",
            "--add-dir", fixtures,
            "--system-prompt-file", os.path.join(p["frozen"], "system.md"),
            "--json-schema", slurp(os.path.join(p["frozen"], "schema.json")),
            "--output-format", "stream-json", "--verbose", "--no-session-persistence",
            "--max-budget-usd", C.MAX_BUDGET_USD]


def stop_process(proc, grace=None):
    """SIGTERM, bounded wait, then SIGKILL and reap."""
    if proc.poll() is not None:
        return
    proc.send_signal(signal.SIGTERM)
    try:
        proc.wait(timeout=C.TERM_GRACE_S if grace is None else grace)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()


def launch(cleared, prompt, argv_tail, attempt_dir, timeout_s, cli_version, popen=subprocess.Popen, grace=None):
    """Run claude -p and stream to disk. Refuses without a Cleared object from the gate.
    Any problem or exception in the stream loop goes through the same bounded termination."""
    if not billing_gate.is_cleared(cleared):
        raise Stop("launch() requires a Cleared object from billing_gate.gate()")
    problem, seen_init, proc, requests, ceiling = None, False, None, set(), False
    stream, err_path = os.path.join(attempt_dir, "stream.jsonl"), os.path.join(attempt_dir, "stderr.txt")
    with open(stream, "w") as out, open(err_path, "w") as err:
        proc = popen([cleared.exe, "-p", prompt] + argv_tail, cwd=cleared.cwd, env=cleared.env,
                     stdout=subprocess.PIPE, stderr=err, text=True)
        timer = threading.Timer(timeout_s, lambda: stop_process(proc, grace))
        timer.start()
        try:
            for line in proc.stdout:
                out.write(line)
                if not line.strip():
                    continue
                try:
                    ev = json.loads(line)
                    if not isinstance(ev, dict):
                        raise ValueError("event is not an object")
                except ValueError:
                    problem = "malformed stream line"
                    break
                t = ev.get("type")
                if t == "system" and ev.get("subtype") == "init":
                    problem = "second init event" if seen_init else billing_gate.check_init(ev, cli_version)
                    seen_init = True
                elif t in ("assistant", "result", "user") and not seen_init:
                    problem = "%s event before init" % t
                elif t == "rate_limit_event":
                    problem = billing_gate.check_rate_event(ev)
                elif t == "assistant" and not ev.get("parent_tool_use_id"):
                    requests.add((ev.get("message") or {}).get("id"))
                    if len(requests) > C.MAX_REQUESTS:
                        ceiling = True   # our request ceiling: censored, not a STOP
                        break
                if problem:
                    break
        except Exception as e:  # noqa: BLE001 - any runner failure stops the run and E5
            problem = problem or "runner error: %r" % (e,)
        finally:
            timer.cancel()
            if problem or ceiling:
                stop_process(proc, grace)
            else:
                proc.wait()
    if not seen_init and not problem:
        problem = "stream ended without init"
    return problem, proc.returncode


PRIOR_SOURCES, PRIOR_USERS = ("ARCH", "INV", "FLOW"), ("GDPR", "TASK", "BUSPROC", "EXPLAIN")


def is_prior_source(row):
    return (row["type"] in PRIOR_SOURCES and row["effort"] == "medium" and row["repeat"] == "1"
            and row.get("scope_role", "core") == "core")


def dependents_launched(row, home):
    with open(os.path.join(HERE, "matrix.csv")) as f:
        users = [r["id"] for r in csv.DictReader(f) if r["repo"] == row["repo"] and r["type"] in PRIOR_USERS]
    return [u for u in users if attempts(os.path.join(home, "runs", u))]


def check_prior_sources(p, home):
    """Every source attempt recorded in the prior bundle must still be the live, valid attempt."""
    bundle = json.loads(slurp(p["prior"]))
    for src in bundle.get("sources", []):
        live = [(d, a) for d, a in attempts(os.path.join(home, "runs", src["run"])) if not a.get("discarded")]
        if not live or os.path.basename(live[-1][0]) != src["attempt"] or live[-1][1].get("state") != "valid":
            raise Stop("prior source %s/%s is no longer the live valid attempt" % (src["run"], src["attempt"]))


def rate_limit_count(home):
    runs = os.path.join(home, "runs")
    if not os.path.isdir(runs):
        return 0
    return sum(1 for r in os.listdir(runs) for _, a in attempts(os.path.join(runs, r)) if a.get("state") == "rate_limit")


def run(run_id, rerun_reason=None, gate=billing_gate.gate, popen=subprocess.Popen, home=None, grace=None):
    home = home or C.E5_HOME
    row = row_for(run_id)
    p = paths(row, home)
    inputs = json.loads(slurp(os.path.join(p["frozen"], "inputs.json")))
    scope_root = inputs["scope_root"]
    if inside(p["run"], scope_root) or inside(p["run"], inputs["app_root"]):
        raise Stop("run directory must be outside the subject tree")
    if row["type"] not in ("T0", "T1") and not os.path.exists(os.path.join(home, "rc2-accepted.json")):
        raise Stop("measured runs wait for RC2 acceptance (%s)" % os.path.join(home, "rc2-accepted.json"))
    try:
        cleared = gate(scope_root)
    except billing_gate.Refused as e:
        raise Stop("REFUSED before launch: %s" % e)
    if os.path.realpath(cleared.cwd) != os.path.realpath(scope_root):
        raise Stop("gate cleared a different working directory")
    verify_inputs(row, p, inputs)
    cli_version = json.loads(slurp(p["lock"])).get("cli_version")
    if not cli_version:
        raise Stop("the lock records no CLI version")
    if inputs.get("needs_prior"):
        check_prior_sources(p, home)
    prev = attempts(p["run"])
    live = [(d, a) for d, a in prev if not a.get("discarded")]
    if live and not rerun_reason:
        raise Stop("run %s already has an attempt; pass --rerun REASON to discard it" % run_id)
    if live and is_prior_source(row) and dependents_launched(row, home):
        raise Stop("%s feeds the prior bundle and dependents have launched; it cannot be rerun" % run_id)
    if launch_count(home) >= C.MAX_LAUNCHES:
        raise Stop("launch limit of %d reached" % C.MAX_LAUNCHES)
    for d, a in live:
        a.update(discarded=True, discard_reason=rerun_reason)
        with open(os.path.join(d, "attempt.json"), "w") as f:
            json.dump(a, f, indent=1)
    attempt_dir = os.path.join(p["run"], "attempt-%02d" % (len(prev) + 1))
    fixtures = os.path.join(attempt_dir, "fixtures")
    os.makedirs(fixtures)
    prompt = slurp(os.path.join(p["frozen"], "user.md"))
    if inputs.get("needs_prior"):
        shutil.copy(p["prior"], os.path.join(fixtures, "prior.json"))
        prompt = prompt.replace("{prior_path}", os.path.join(fixtures, "prior.json"))
    argv_tail = build_argv(row, p, fixtures)
    record = dict(row, **inputs)
    record.update(repeat=int(row["repeat"]), state="launched", discarded=False, started=time.time(),
                  cli_version=cli_version, auth_status=cleared.status, exe=cleared.exe,
                  env_keys=sorted(cleared.env),
                  argv_sha256=hashlib.sha256(json.dumps(argv_tail).encode()).hexdigest(),
                  prompt_sha256=hashlib.sha256(prompt.encode()).hexdigest())
    apath = os.path.join(attempt_dir, "attempt.json")
    with open(apath, "w") as f:
        json.dump(record, f, indent=1)
    try:
        problem, code = launch(cleared, prompt, argv_tail, attempt_dir, C.WALL_TIMEOUT_S, cli_version, popen, grace)
        with open(os.path.join(attempt_dir, "stream.jsonl")) as f:
            s = trace.summarize(trace.parse(f.readlines(), scope_root, inputs["scope"], cli_version),
                                inputs["item_ids"], preflight=row["type"] in ("T0", "T1"))
        record.update(ended=time.time(), exit_code=code, init_problem=problem or s["init_problem"],
                      state="invalid" if problem else s["state"], requests=s["turns"],
                      five_hour_utilization=s["five_hour_utilization"])
    except Exception as e:  # noqa: BLE001 - an attempt that cannot be recorded is invalid
        record.update(ended=time.time(), init_problem="runner error: %r" % (e,), state="invalid")
    with open(apath, "w") as f:
        json.dump(record, f, indent=1)
    if record["state"] == "invalid":
        write_stop(home, "%s attempt %s: %s" % (run_id, attempt_dir, record["init_problem"] or "invalid execution"))
        raise Stop("STOPPED: attempt invalid (%s). E5 is stopped; see %s/STOP" % (record["init_problem"], home))
    if record["state"] == "rate_limit" and rate_limit_count(home) >= C.MAX_RATE_LIMITS:
        write_stop(home, "subscription limit reached %d times" % C.MAX_RATE_LIMITS)
        raise Stop("STOPPED: subscription limit reached %d times; report and stop" % C.MAX_RATE_LIMITS)
    return record


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    reason = sys.argv[sys.argv.index("--rerun") + 1] if "--rerun" in sys.argv else None
    try:
        print(json.dumps(run(sys.argv[1], reason), indent=1, default=str))
    except Stop as e:
        raise SystemExit(str(e))
