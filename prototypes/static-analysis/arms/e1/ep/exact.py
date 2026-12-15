"""Exact-position rules (#190): one taint rule per candidate, with and without external-response handling."""
import importlib.util
from pathlib import Path

SA = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location("ko_run", SA / "arms/e1/ko/run.py")
ko = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ko)

PRISMA_READS = ("findUnique", "findUniqueOrThrow", "findFirst", "findFirstOrThrow", "findMany",
                "count", "aggregate", "groupBy")


def external_responses():
    """Calls that leave the process: what they return is not what was sent. `exact` leaves their arguments tainted."""
    calls = [{"pattern": f"{base}fetch(...)"} for base in ("", "globalThis.", "window.")]
    for package in ("axios", "ky", "got"):
        for binding in (f'import $F from "{package}"', f'const $F = require("{package}")'):
            for call in ("$F(...)", "$F.$METHOD(...)"):
                calls.append({"patterns": [{"pattern-inside": binding + "; ..."}, {"pattern": call}]})
    calls += [{"pattern": f"$DB.$TABLE.{read}(...)"} for read in PRISMA_READS]
    return [dict(call, exact=True) for call in calls]


def ruleset(candidates, folder, responses):
    rules = [ko.anchored_rule(c, folder) for c in candidates]
    if responses:
        for rule in rules:
            rule["pattern-sanitizers"] = rule["pattern-sanitizers"] + external_responses()
    return {"rules": rules}
