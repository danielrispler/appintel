"""Integration regression for library guards, imports, receiver isolation and UTF-16 columns."""
import json
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SOURCE = """import { hash as hashAlias } from 'bcryptjs';
import { v5 as nameUuid } from 'uuid';
import scrub from 'sanitize-html';
import { webcrypto as wc } from 'node:crypto';
declare function consume(x: unknown): void;
export function hashCase(src: string) { const result = hashAlias(src, 10); consume(result); }
export function htmlCase(src: string) { const hint = "🙂"; const result = scrub(src); consume(result); }
export function uuidCase(src: string) { const result = nameUuid(src, 'namespace'); consume(result); }
export function optionalUuid(src: string) { const result = nameUuid(src, 'namespace', []); consume(result); }
export function encryptCase(src: Uint8Array, key: CryptoKey) { const result = wc.subtle.encrypt('AES-GCM', key, src); consume(result); }
export function browserCase(src: Uint8Array, key: CryptoKey) { const result = crypto.subtle.encrypt('AES-GCM', key, src); consume(result); }
export function stringCase(src: string) { const result = src.substring(0, 3); consume(result); }
export function arrayCase(src: string[]) { const result = src.slice(0, 3); consume(result); }
export function identitySlice(src: string) { const result = src.slice(0, src.length); consume(result); }
export function anotherHash(src: string, service: { hash: Function }) { const result = service.hash(src); consume(result); }
export function loggerCase(src: string) { console.log(src); console.log("unused"); consume(console); }
"""
PRESERVED = {"optionalUuid","arrayCase","identitySlice","anotherHash"}


def main():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        # Use a locked component mapping with a freshly created synthetic repository.
        repo = root / "corpus/codu"
        repo.mkdir(parents=True)
        (repo / "control.ts").write_text(SOURCE)
        candidates = []
        for line,text in enumerate(SOURCE.splitlines(),1):
            if not text.startswith("export function"):
                continue
            name = text.split("(")[0].split()[-1]
            term = "console" if name == "loggerCase" else "result"

            def endpoint(pos, text, kind):
                return {"kind": kind, "span": {"path":"control.ts","sl":line,"sc":pos+1,
                                               "el":line,"ec":pos+1+len(text)}}

            candidates.append({"candidate_id":name,"repo":"codu",
                               "source":endpoint(text.index("src"),"src","parameter"),
                               "sink":endpoint(text.rindex(term),term,"call_argument")})
        blind = root / "candidates.jsonl"
        blind.write_text("".join(json.dumps(q)+"\n" for q in candidates))
        for arm in ["j0","j1"]:
            subprocess.run([HERE/arm,root/"corpus",blind,root/arm],check=True)
            rows = [json.loads(line) for line in (root/arm/"rows.jsonl").read_text().splitlines()]
            for q,r in zip(candidates,rows):
                expect = "confirmed" if arm == "j0" or q["candidate_id"] in PRESERVED else "not_confirmed"
                assert r["outcome"] == expect, (q["candidate_id"], r["outcome"])
                for path in r["paths"]:
                    assert path[-1]["col"] == q["sink"]["span"]["sc"]
            assert len(candidates) == len(rows)


if __name__ == "__main__":
    main()
