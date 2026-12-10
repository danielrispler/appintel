"""Run an E1 J arm in a new Seatbelt scratch directory and sample its process group."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from imports import METHOD, SA, build_graphs, corpus
from common import read_jsonl, read_source, span_text, write_jsonl
sys.path.insert(0, str(METHOD))
from kstitch import SegmentGraph, answer


def run(args, out):
    start = float(os.environ["SA_TIMER_START"])
    rows = read_jsonl(args.candidates)
    repos = sorted({q["repo"] for q in rows})
    if len({q["candidate_id"] for q in rows}) != len(rows):
        raise ValueError("duplicate candidate ids")
    for repo in repos:
        corpus.repo_cfg(repo)
    scratch = out / "scratch"
    scratch.mkdir()
    coverage, graphs = build_graphs(args.corpus, repos, scratch)
    for repo in repos:
        write_jsonl(out / repo / "manifest.jsonl", ({"path": p, "status": s} for (r,p),s
                    in sorted(coverage.items()) if r == repo))
    def graph_id(repo, component):
        return f"{repo}/{component}"

    base = "J1" if args.arm == "K-stitch" else args.arm
    spec = {"arm": base, "catalog": str(METHOD / "transformations.json"),
            "knobs": json.loads((SA / "config/e1.json").read_text())["engine_knobs"][base],
            "graphs": {graph_id(r,c): {"graph": str(path), "root": str(args.corpus / r)}
                       for (r,c),(path,_) in graphs.items()}, "queries": []}
    plans, grouped = {}, {}
    if args.arm == "K-stitch":
        for repo in repos:
            def is_rest(s):
                if (repo,s["path"]) not in coverage:
                    raise ValueError("parameter outside component")
                return span_text(read_source(args.corpus / repo, s["path"]), s).lstrip().startswith("...")
            graph = SegmentGraph(read_jsonl(args.x / repo / "declarations.jsonl"),
                                 read_jsonl(args.x / repo / "pred.jsonl"), is_rest)
            for q in rows:
                if q["repo"] == repo:
                    plans[q["candidate_id"]] = graph.plan(q)
        write_jsonl(out / "plans.jsonl", ({"candidate_id": k, **v} for k,v in plans.items()))
    for q in rows:
        cid = q["candidate_id"]
        repo = q["repo"]
        cfg = corpus.repo_cfg(repo)
        queries = list(plans[cid]["queries"].values()) if cid in plans else [q]
        grouped[cid] = queries
        for seg in queries:
            item = dict(seg)
            for end, side in (("source","left"),("sink","right")):
                p = item[end]["span"]["path"]
                if coverage.get((repo,p)) != "parsed":
                    item["skipped"] = True
                item[side] = graph_id(repo,corpus.component_of(p,cfg))
            spec["queries"].append(item)
    task = scratch / "query.json"
    task.write_text(json.dumps(spec))
    cli = os.environ["JOERN_CLI"]
    java = Path(os.environ["JAVA_HOME"]) / "bin/java"
    cp = f'{HERE}/target:{cli}/lib/*'
    cmd = [java, "-Dlog4j.configurationFile=" + cli + "/conf/log4j2.xml", "-cp", cp, "Query", task]
    answers, segments, times = [], [], []
    with (out / "query.log").open("w") as log, subprocess.Popen(
            cmd, cwd=scratch, stdout=subprocess.PIPE, stderr=log, text=True) as proc:
        for q in rows:
            cid = q["candidate_id"]
            batch = {}
            for seg in grouped[cid]:
                line = proc.stdout.readline()
                if not line:
                    raise RuntimeError("query worker stopped, see query.log")
                part = json.loads(line)
                if part["candidate_id"] != seg["candidate_id"]:
                    raise ValueError("query id mismatch")
                batch[part["candidate_id"]] = part
            if cid in plans:
                r = answer(q,plans[cid],batch)
                segments.extend(batch.values())
            else:
                r = batch[cid]
            answers.append(r)
            times.append(time.monotonic() - start)
        if proc.wait():
            raise RuntimeError("query worker failed, see query.log")
    if plans:
        write_jsonl(out / "segments.jsonl", segments)
    write_jsonl(out / "rows.jsonl", answers)
    for repo in repos:
        write_jsonl(out / repo / "rows.jsonl", (a for q,a in zip(rows,answers) if q["repo"] == repo))
    component_times = [json.loads(line) for line in (out / "query.log").read_text().splitlines()
                       if line.startswith('{"component":')]
    return {"candidate_ids": [q["candidate_id"] for q in rows], "answer_elapsed_s": times,
            "cold_first_answer_s": times[0], "batch10_s": times[10] - times[0] if len(times)>10 else None,
            "batches10_s": [times[i] - times[i-10] for i in range(10,len(times),10)],
            "frontend_s": {graph_id(*k): elapsed for k,(_,elapsed) in graphs.items()},
            "components": component_times}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("arm", choices=["J0","J1","K-stitch"])
    p.add_argument("corpus", type=Path)
    p.add_argument("candidates", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--x", type=Path)
    p.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    a = p.parse_args()
    a.output = a.output.resolve()
    a.corpus = a.corpus.resolve(strict=True)
    a.candidates = a.candidates.resolve(strict=True)
    if (a.arm == "K-stitch") != bool(a.x):
        p.error("supply --x only for K-stitch")
    if a.x:
        a.x = a.x.resolve(strict=True)
    if a.output == a.corpus or a.corpus in a.output.parents:
        p.error("output must be outside the corpus")
    if a.worker:
        (a.output / "timings.json").write_text(json.dumps(run(a,a.output),indent=2))
        return
    if not (HERE / "target/Query.class").exists():
        p.error("run build.sh first")
    a.output.mkdir(parents=True,exist_ok=False)
    tools = Path(os.environ.get("SA_TOOLS","/Users/danielrispler/work/appintel-e12-tools")).resolve(strict=True)
    jdk = tools / "jdk/jdk-21.0.13.1+2/Contents/Home"
    cli = tools / "joern/joern-cli"
    inc = tools / "astgen-include-3.57.0"
    env = {"PATH": f"{tools}/shim:/usr/bin:/bin:/usr/sbin:/sbin", "LANG": "en_US.UTF-8",
           "JAVA_HOME": str(jdk), "JOERN_CLI": str(cli), "SA_INCLUDE_TOOLS": str(inc),
           "TMPDIR": str(a.output) + "/", "JAVA_TOOL_OPTIONS": f'-Djava.io.tmpdir="{a.output}" -XX:-UsePerfData -Xmx5g -XX:ActiveProcessorCount=6'}
    # Use absolute paths so source inspection and all engine subprocesses inherit Seatbelt.
    cmd = ["/usr/bin/sandbox-exec","-D", f"SCRATCH={a.output}", "-f", HERE.parent / "prerun.sb",
           sys.executable,"-IB",Path(__file__).resolve(),a.arm,a.corpus,a.candidates,a.output,"--worker"]
    if a.x:
        cmd.extend(["--x",a.x])
    t0 = time.monotonic()
    env["SA_TIMER_START"] = str(t0)
    proc = subprocess.Popen(cmd,env=env,start_new_session=True,cwd=a.output)
    samples = []
    concurrent = set()
    try:
        deadline = t0
        while proc.poll() is None:
            ps = subprocess.check_output(["/bin/ps","-ax","-o","pgid=,rss=,ucomm="],text=True)
            processes = [line.split(None, 2) for line in ps.splitlines()]
            rss = sum(int(r) for g,r,_ in processes if int(g)==proc.pid)
            concurrent.update(name for g,_,name in processes if int(g) != proc.pid and
                              name in {"opengrep","osemgrep","opengrep-core","appintel-e2-x","e2-tree-sitter","semgrep-core","tsgo","e1-c0","astgen-listed","java"})
            samples.append({"s": round(time.monotonic()-t0,4), "rss_kib": rss})
            deadline += 0.1
            time.sleep(max(0,deadline-time.monotonic()))
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid,signal.SIGTERM)
            proc.wait()
        write_jsonl(a.output / "rss.jsonl",samples)
    if proc.returncode:
        raise SystemExit(proc.returncode)
    cost = json.loads((a.output / "timings.json").read_text())
    cost["other_engine_names_seen"] = sorted(concurrent)
    cost["peak_rss_mb"] = max(s["rss_kib"] for s in samples)/1024
    artifacts = [cli,jdk,inc/"astgen-listed",inc/"classes",HERE/"target",tools/"shim"]
    cost["install_mb"] = sum(int(s.split()[0]) for s in subprocess.check_output(
        ["/usr/bin/du","-sk",*artifacts],text=True).splitlines())/1024
    (a.output / "cost.json").write_text(json.dumps(cost,indent=2)+"\n")


if __name__ == "__main__":
    main()
