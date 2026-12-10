"""Time the public entry point, including setup. Sample its process group every 100 ms."""
import json
import os
import signal
import platform
import subprocess
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent


def main(corpus, candidates, output):
    clock = time.monotonic
    start = clock()
    proc = subprocess.Popen([HERE / "run.sh", corpus, candidates, output], stdout=subprocess.PIPE,
                            text=True, start_new_session=True)
    received = []

    def receive():
        for line in proc.stdout:
            received.append((line.strip(), clock() - start))

    reader = threading.Thread(target=receive)
    reader.start()
    samples, other_jobs = [], set()
    tick = start
    escaped_group = False
    try:
        while proc.poll() is None:
            # BSD ps -c emits executable names, without arguments or paths.
            listing = subprocess.check_output(["/bin/ps", "-Aco", "pid=,ppid=,pgid=,rss=,comm="], text=True)
            processes = [line.split(None, 4) for line in listing.splitlines()]
            owned = {str(proc.pid)} | {pid for pid, _, group, _, _ in processes if group == str(proc.pid)}
            while True:
                descendants = {pid for pid, parent, _, _, _ in processes if parent in owned}
                if descendants <= owned:
                    break
                owned.update(descendants)
            rss = 0
            for pid, _, group, kb, command in processes:
                if pid in owned:
                    rss += int(kb)
                    escaped_group |= group != str(proc.pid)
                elif command in {"opengrep", "java", "appintel-e2-x", "e2-tree-sitter", "e1-c0"}:
                    other_jobs.add(command)
            samples.append([round(clock() - start, 4), rss])
            tick += 0.1
            time.sleep(max(0, tick - clock()))
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGTERM)
            proc.wait()
    reader.join()
    if proc.returncode:
        raise SystemExit(proc.returncode)
    expected = [json.loads(s)["candidate_id"] for s in Path(candidates).read_text().splitlines() if s]
    if [cid for cid, _ in received] != expected or len(expected) < 11 or not samples:
        raise SystemExit("expected a cold answer and at least ten subsequent answers")
    binary = Path(os.environ.get("OPENGREP", "/Users/danielrispler/work/appintel-e12-tools/opengrep/opengrep"))
    result = {"platform": platform.platform(), "cold_candidate": expected[0], "batch": expected[1:11],
              "cold_first_answer_s": received[0][1], "batch10_s": received[10][1] - received[0][1],
              "peak_rss_mb": max(kb for _, kb in samples) / 1024, "install_mb": binary.stat().st_size / 2**20,
              "descendants_outside_group": escaped_group, "other_engine_names": sorted(other_jobs), "rss_units": "KiB", "rss_samples": samples}
    (Path(output) / "cost.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({k: v for k, v in result.items() if k != "rss_samples"}, indent=2))


if __name__ == "__main__":
    main(*sys.argv[1:])
