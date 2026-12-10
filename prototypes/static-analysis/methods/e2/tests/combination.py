"""Synthetic regression checks for positional fills, duplicate collapse and ambiguous dispatch."""
import json
import shutil
import sys
import tempfile
from pathlib import Path

METHODS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(METHODS))
from merge import fill, rows
from run_combination import check


def save(path, records):
    path.write_text("".join(json.dumps(row) + "\n" for row in records))


def check_merge(path):
    x = path / "X"
    x.mkdir()
    output = path / "output"
    output.mkdir()
    unit = dict(path="a.ts", sl=1, sc=1, el=1, ec=7)
    attrs = dict(target_route="unresolved", method="GET")
    key = dict(client="sdk", package="unresolved", operation="unresolved")
    fact = dict(repo="sample", unit=unit, key=key, attrs=attrs, **{"class": "outbound_call"})
    resolved = dict(fact, key=dict(key, package="example", operation="send"))
    extra = dict(fact, unit=dict(unit, sl=2, el=2))
    save(x / "pred.jsonl", [fact, resolved, extra])
    (x / "manifest.jsonl").touch()
    assert fill(path, output, ["example", "send", "example", None]) == {
        "filled": 3, "left": 1, "duplicates_collapsed": 1}
    assert list(rows(output / "pred.jsonl")) == [resolved, dict(extra, key=dict(key, package="example"))]


def check_dispatch(path, prefix):
    repo = path / "source"
    repo.mkdir()
    (repo / "lib.ts").write_text("export abstract class Base { abstract run(): void }\n"
                                "export class A extends Base { run() {} }\n")
    source = 'import { Base } from "#types";\nexport function use(x: Base) { "🌊"; x.run(); }\n'
    (repo / "main.ts").write_text(source)
    (repo / "tsconfig.json").write_text(json.dumps({"compilerOptions": {"paths": {"#types": ["./lib.ts"]}}}))
    line = source.splitlines()[1]
    start = line.index("x.run") + 1
    unit = dict(path="main.ts", sl=2, el=2, sc=start, ec=start + len("x.run"))
    x = path / "X"
    save(x / "pred.jsonl", [dict(unit=unit, key={"target": "unresolved"}, **{"class": "call_edge"})])
    save(x / "manifest.jsonl", [dict(path=p, status="parsed") for p in ("main.ts", "lib.ts")])
    args = (repo, x, Path(shutil.which("node")).resolve(), (prefix / "node_modules/typescript/lib").resolve())
    assert check(*args)[0] == ["repo:lib.ts#A.run"]
    with (repo / "lib.ts").open("a") as module:
        module.write("export class B extends Base { run() {} }\n")
    assert check(*args)[0] == [None]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary).resolve()
        check_merge(path)
        check_dispatch(path, Path(sys.argv[1]))
    print("merge, Unicode units, tsconfig paths and abstract dispatch passed")
