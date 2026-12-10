"""Apply the frozen TX source map or positional checker replies to a single repository."""
import json
import shutil
import sys
from pathlib import Path


def rows(path):
    with path.open() as stream:
        for line in stream:
            yield json.loads(line)


def write(stream, row):
    stream.write(json.dumps(row, separators=(",", ":"), ensure_ascii=False) + "\n")


def tx(inputs, output, sources):
    with (output / "pred.jsonl").open("w") as pred:
        for source in ("X", "T"):
            for fact in rows(inputs / source / "pred.jsonl"):
                if sources[fact["class"]] == source:
                    write(pred, fact)
    # Either parser can contribute in this file. Retain both statuses for coverage diagnostics.
    statuses = {}
    for source in ("X", "T"):
        for m in rows(inputs / source / "manifest.jsonl"):
            statuses.setdefault((m["repo"], m["path"]), {})[source] = m["status"]
    with (output / "manifest.jsonl").open("w") as manifest:
        for (repo, path), pair in sorted(statuses.items()):
            status = next(s for s in ("parsed", "parse_error", "excluded") if s in pair.values())
            write(manifest, dict(repo=repo, path=path, status=status, component_status=pair))


def fill(inputs, output, values):
    seen = set()
    answers = iter(values)
    left = filled = collapsed = 0
    with (output / "pred.jsonl").open("w") as pred, (output / "fills.jsonl").open("w") as fills:
        for fact in rows(inputs / "X/pred.jsonl"):
            changed = {}
            for field, old in fact["key"].items():
                if old != "unresolved":
                    continue
                answer = next(answers)
                if answer is None:
                    left += 1
                    continue
                if not isinstance(answer, str) or answer == "unresolved":
                    raise ValueError("invalid checker response")
                fact["key"][field] = changed[field] = answer
                filled += 1
            unit = fact["unit"]
            identity = (fact["repo"], fact["class"], *(unit[k] for k in ("path", "sl", "sc", "el", "ec")),
                        tuple(sorted(fact["key"].items())))
            if changed:
                write(fills, dict(repo=fact["repo"], unit=unit, **{"class": fact["class"]}, changed=changed,
                                  key=fact["key"]))
            if identity in seen:
                collapsed += 1
                continue
            seen.add(identity)
            write(pred, fact)
    if next(answers, ...) is not ...:
        raise ValueError("extra checker responses")
    shutil.copyfile(inputs / "X/manifest.jsonl", output / "manifest.jsonl")
    return dict(filled=filled, left=left, duplicates_collapsed=collapsed)


if __name__ == "__main__":
    inputs, output = map(Path, sys.argv[2:])
    payload = json.load(sys.stdin)
    if sys.argv[1] == "TX":
        tx(inputs, output, payload)
        stats = {}
    else:
        stats = fill(inputs, output, payload)
    shutil.copyfile(inputs / "X/declarations.jsonl", output / "declarations.jsonl")
    print(json.dumps(stats))
