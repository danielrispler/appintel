"""Freeze every model input before T0 (protocol section 5). No model is called.

  python3 freeze.py subjects      clone, select R2's change, export snapshots, build run inputs, lock
  python3 freeze.py prior R1|R2   after that repo's ARCH, INV and FLOW medium first runs: build its prior bundle

Everything is written under E5_HOME (outside every worktree). Only the lock's hashes are
copied into the repository (frozen.lock.json); for R2, held out in E1/E2, nothing else is.
"""
import csv
import hashlib
import json
import math
import os
import re
import subprocess
import sys

import e5conf as C

HERE = os.path.dirname(os.path.abspath(__file__))
SDKS = ("axios", "stripe", "resend", "nodemailer", "bullmq", "ioredis", "@aws-sdk/", "openai",
        "@prisma/client", "drizzle-orm", "posthog", "@sendgrid/mail", "twilio", "passport",
        "winston", "pino", "uploadthing", "@clerk/")
ENTRY = re.compile(r"(express\.Router\(|\brouter\.(get|post|put|patch|delete)\(|\bapp\.(get|post|put|patch|delete|use)\(|"
                   r"^\s*[\"']use server[\"']|new Worker\()", re.M)
# Sink class "external HTTP and third-party SDKs": library-level patterns, no repository identifiers.
SINK = re.compile(
    r"(\bfetch\(|\baxios(\.(get|post|put|patch|delete|request))?\("                      # HTTP calls
    r"|\b(?!\w*[Rr]outer\b)\w*(?:[Aa]xios|[Aa]pi|[Hh]ttp|[Cc]lient|[Ii]nstance)\w*"        # HTTP client instances
    r"\.(?:get|post|put|patch|delete|request)\("
    r"|\bfetchBaseQuery\(|\bbuilder\.(?:query|mutation)\b"                                # declarative API clients
    r"|\bstripe\.\w+|\bresend\.\w+|sendMail\(|\bopenai\.\w+|new OpenAI\(|\.emails\.send\("
    r"|\bcloudinary\.\w+|\buploader\.\w+|\.send\(new \w+Command\(|\bsgMail\.send\(|\btwilio\.\w+"
    r"|\bposthog\.\w+)")
# Next.js components: pages, layouts and the modules that wrap outbound HTTP are entry points too.
NEXT_ENTRY_FILE = re.compile(r"(^|/)(app|pages)/(.*/)?(page|layout)\.(tsx|jsx|ts|js)$")
HTTP_WRAPPER = re.compile(r"(from\s+[\"']axios[\"']|require\([\"']axios[\"']\)|axios\.create\(|fetchBaseQuery\(|"
                          r"\bcreateApi\(|\binjectEndpoints\(|\bfetch\()")
PRISMA_MODEL = re.compile(r"^model\s+(\w+)\s*\{", re.M)
DRIZZLE_TABLE = re.compile(r"(?:pgTable|mysqlTable|sqliteTable)\(\s*[\"'](\w+)[\"']")
MOUNT = re.compile(r"\.use\(\s*[\"'](/[^\"']*)[\"']")


def sha(data):
    return hashlib.sha256(data if isinstance(data, bytes) else data.encode()).hexdigest()


def git(repo, *args):
    return subprocess.run(["git", "-C", repo] + list(args), check=True, capture_output=True,
                          text=True).stdout


# ---------------------------------------------------------------- files and sizes
def code_files(root):
    """Source files of the priced workload: code and Prisma schemas, without tests."""
    out = []
    for d, dirs, files in os.walk(root):
        dirs[:] = sorted(x for x in dirs if x not in C.SKIP_DIRS and x not in C.TEST_DIRS)
        for f in sorted(files):
            if (f.endswith(C.CODE_EXT) or f.endswith(".prisma")) and not re.search(C.TEST_FILE, f):
                out.append(os.path.relpath(os.path.join(d, f), root))
    return out


def scrub(root):
    """Remove credential-bearing files from a model-readable export. Returns their relative paths."""
    removed = []
    for d, dirs, files in os.walk(root):
        dirs[:] = sorted(x for x in dirs if x != ".git")
        for f in sorted(files):
            rel = os.path.relpath(os.path.join(d, f), root)
            if re.search(C.SECRET_FILES, rel) and not re.search(C.SECRET_KEEP, rel):
                os.remove(os.path.join(d, f))
                removed.append(rel)
    return removed


def count_lines(root, files=None):
    n = 0
    for f in files if files is not None else code_files(root):
        if f.endswith(C.CODE_EXT):
            with open(os.path.join(root, f), "rb") as fh:
                n += fh.read().count(b"\n")
    return n


def read(root, f):
    with open(os.path.join(root, f), encoding="utf-8", errors="replace") as fh:
        return fh.read()


def components(root):
    """Directories (depth <= 2) whose package.json depends on next or express; else the root."""
    found = []
    for d, dirs, files in os.walk(root):
        dirs[:] = sorted(x for x in dirs if x not in C.SKIP_DIRS)
        rel = os.path.relpath(d, root)
        if rel != "." and rel.count(os.sep) >= 2:
            dirs[:] = []
        if "package.json" in files:
            try:
                pj = json.loads(read(d, "package.json"))
            except ValueError:
                continue
            deps = dict(pj.get("dependencies") or {}, **(pj.get("devDependencies") or {}))
            kind = "express" if "express" in deps else "next" if "next" in deps else None
            if kind:
                found.append({"path": rel, "kind": kind})
    if not found:
        return [{"path": ".", "kind": "app"}]
    nested = [c for c in found if c["path"] != "."]
    return nested if len(nested) >= 2 else found


def component_of(path, comps):
    best = "."
    for c in comps:
        p = c["path"]
        if p != "." and (path == p or path.startswith(p + os.sep)) and len(p) > len(best):
            best = p
    return best


# ---------------------------------------------------------------- change selection (R2)
def select_change(repo, head, comp_paths, max_back=300):
    """Most recent first-parent, non-merge commit at or before head that touches files in
    at least two components and changes at most CHANGE_MAX_LINES lines. Returns (X, Y) or None."""
    comps = [{"path": p} for p in comp_paths]
    revs = git(repo, "rev-list", "--first-parent", "--max-count=%d" % max_back, head).split()
    for y in revs:
        parents = git(repo, "rev-list", "--parents", "-n", "1", y).split()[1:]
        if len(parents) != 1:
            continue
        touched, total = set(), 0
        for line in git(repo, "diff", "--numstat", parents[0], y).splitlines():
            a, d, path = line.split("\t", 2)
            total += (int(a) if a.isdigit() else 0) + (int(d) if d.isdigit() else 0)
            touched.add(component_of(path, comps))
        touched.discard(".")
        if len(touched) >= 2 and 0 < total <= C.CHANGE_MAX_LINES:
            return parents[0], y
    return None


def export(repo, commit, dest):
    """git archive export (no history), scrubbed of credential-bearing files on every call."""
    if not os.path.isdir(dest):
        os.makedirs(dest)
        archive = subprocess.run(["git", "-C", repo, "archive", commit], check=True, capture_output=True).stdout
        subprocess.run(["tar", "-x", "-C", dest], input=archive, check=True)
    return dest, scrub(dest)


# ---------------------------------------------------------------- coverage lists
def sample(items):
    items = sorted(items, key=lambda x: x[0])
    total = len(items)
    if total > C.ITEM_CAP:
        step = math.ceil(total / C.ITEM_CAP)
        items = items[::step]
    return items, total


def with_ids(prefix, items):
    return [{"id": "%s-%03d" % (prefix, i + 1), "text": t} for i, (_, t) in enumerate(items)]


def coverage(root, typ, scope, comps):
    sroot = os.path.join(root, scope)
    files = code_files(sroot)
    items = []
    if typ == "ARCH":
        items.append(("0", "Responsibility of this component"))
        is_next = any(c["path"] == scope and c.get("kind") == "next" for c in comps)
        for f in files:
            src = read(sroot, f)
            if ENTRY.search(src) or re.search(r"(^|/)(route\.(ts|js)|pages/api/)", f):
                items.append(("1" + f, "Entry points in %s" % f))
            elif is_next and NEXT_ENTRY_FILE.search(f):
                items.append(("1" + f, "Page or layout %s" % f))
            elif is_next and HTTP_WRAPPER.search(src):
                items.append(("1" + f, "Outbound HTTP client module %s" % f))
        text = "\n".join(read(sroot, f) for f in files)
        for s in SDKS:
            if re.search(r"from\s+[\"']%s|require\([\"']%s" % (re.escape(s), re.escape(s)), text):
                items.append(("2" + s, "Integration through %s" % s.rstrip("/")))
    elif typ in ("INV", "GDPR"):
        names = set()
        for f in files:
            src = read(sroot, f)
            names.update(PRISMA_MODEL.findall(src) if f.endswith(".prisma") else DRIZZLE_TABLE.findall(src))
        q = ("Model %s: fields and personal data" if typ == "INV" else
             "Model %s: is its personal data erased or anonymised when the user's account is deleted?")
        items = [(n, q % n) for n in names]
    elif typ == "FLOW":
        for f in files:
            n = len(SINK.findall(read(sroot, f)))
            if n:
                items.append((f, "Candidate external calls in %s (%d); confirm or reject each" % (f, n)))
    elif typ == "BUSPROC":
        groups = set()
        for f in files:
            m = re.match(r"(?:src/)?app/([^/(\[]+)/", f)
            if m:
                groups.add("/" + m.group(1))
            groups.update(MOUNT.findall(read(sroot, f)))
        items = [(g, "Route group %s" % g) for g in groups]
    elif typ == "BIZCTX":
        for d, dirs, fs in os.walk(sroot):
            dirs[:] = sorted(x for x in dirs if x not in C.SKIP_DIRS)
            for f in sorted(fs):
                rel = os.path.relpath(os.path.join(d, f), sroot)
                if f.lower().endswith(".md") and (rel.lower().startswith("readme") or rel.startswith("docs")):
                    items.append((rel, "Document %s" % rel))
    elif typ == "TASK":
        items = [(str(i), t) for i, t in enumerate((
            "Entities and components the task touches", "Flows the task adds or changes",
            "Requirements (of the five) that apply", "Constraints that follow", "What is unknown"))]
    items, total = sample(items)
    return with_ids(typ, items), total


# ---------------------------------------------------------------- prompts and schemas
def templates():
    text = read(HERE, "prompts.md")
    return {m.group(1): m.group(2).strip() for m in re.finditer(r"```text (\w+)\n(.*?)```", text, re.S)}


KINDS = {"ARCH": ["entry_point", "interface", "integration", "responsibility"],
         "INV": ["field", "personal_data_field", "access"], "FLOW": ["flow", "no_personal_data"],
         "GDPR": ["implements", "gap", "unknown"], "BUSPROC": ["process"], "BIZCTX": ["context_statement"],
         "EXPLAIN": ["explanation", "remedy"], "TASK": ["touches", "applies", "constraint", "unknown"]}


def schema(typ, ids):
    if typ == "T0":
        return {"type": "object", "properties": {"ok": {"type": "boolean"}}, "required": ["ok"]}
    if typ == "T1":
        return {"type": "object", "required": ["counts"], "properties": {"counts": {"type": "array", "items": {
            "type": "object", "required": ["path", "lines"],
            "properties": {"path": {"type": "string"}, "lines": {"type": "integer"}}}}}}
    loc = {"type": "object", "required": ["path", "start_line", "end_line"], "properties": {
        "path": {"type": "string"}, "start_line": {"type": "integer"}, "end_line": {"type": "integer"}}}
    claim = {"type": "object", "required": ["kind", "statement", "basis", "locators"], "properties": {
        "kind": {"type": "string", "enum": KINDS[typ]}, "statement": {"type": "string"},
        "basis": {"type": "string", "enum": ["observed", "inferred"]},
        "locators": {"type": "array", "minItems": 1, "items": loc}}}
    item = {"type": "object", "required": ["id", "disposition", "claims"], "properties": {
        "id": {"type": "string", "enum": ids}, "disposition": {"type": "string", "enum": ["answered", "question"]},
        "claims": {"type": "array", "items": claim}, "question": {"type": "string"}}}
    return {"type": "object", "required": ["items"], "properties": {"items": {"type": "array", "items": item}}}


def render(tpl, typ, items, scope_desc, extra):
    if typ in ("T0", "T1"):
        return tpl[typ].format(**extra)
    cov = "\n".join("%s: %s" % (i["id"], i["text"]) for i in items)
    head = tpl["HEADER"].format(objective=typ, scope=scope_desc, n=len(items), coverage=cov)
    return head + "\n\n" + tpl[extra.get("body", typ)].format(**extra)


# ---------------------------------------------------------------- main steps
def matrix():
    with open(os.path.join(HERE, "matrix.csv")) as f:
        return list(csv.DictReader(f))


def resolve_scope(row, comps, root):
    if row["type"] in C.COMPONENT_SCOPED:
        if row["type"] == "INV":
            counts = {c["path"]: len(coverage(root, "INV", c["path"], comps)[0]) for c in comps}
            return max(sorted(counts), key=lambda p: counts[p])
        if row["scope_role"] == "second":
            nxt = [c["path"] for c in comps if c["kind"] == "next"]
            return nxt[0] if nxt else comps[-1]["path"]
        back = [c["path"] for c in comps if c["kind"] == "express"]
        return back[0] if back else max((c["path"] for c in comps), key=lambda p: count_lines(os.path.join(root, p)))
    return "."


def cli_version():
    """The installed Claude Code version (`claude --version`; no model call). Init must match it."""
    out = subprocess.run([C.CLAUDE_BIN, "--version"], check=True, capture_output=True, text=True).stdout
    m = re.match(r"\s*(\d+\.\d+\.\d+)", out)
    if not m:
        raise SystemExit("cannot read the Claude Code version from %r" % out)
    return m.group(1)


def freeze_subjects():
    tpl, lock = templates(), {"inputs": {}, "subjects": {}, "cli_version": cli_version()}
    snapshots = {}
    for repo, spec in C.REPOS.items():
        gdir = os.path.join(C.E5_HOME, "git", repo)
        if not os.path.isdir(gdir):
            subprocess.run(["git", "clone", "--quiet", "--no-checkout", spec["url"], gdir], check=True)
        head = spec["commit"]
        tmp, _ = export(gdir, head, os.path.join(C.E5_HOME, "subjects", "%s@%s" % (repo, head)))
        comps = components(tmp)
        snap, change = head, None
        if repo == "R2":
            change = select_change(gdir, head, [c["path"] for c in comps])
            if change:
                snap = change[0]
                diff = git(gdir, "diff", change[0], change[1])
                d = os.path.join(C.E5_HOME, "frozen", repo)
                os.makedirs(d, exist_ok=True)
                with open(os.path.join(d, "change.diff"), "w") as f:
                    f.write(diff)
                lock["inputs"]["R2/change.diff"] = sha(diff)
        root, _ = export(gdir, snap, os.path.join(C.E5_HOME, "subjects", "%s@%s" % (repo, snap)))
        comps = components(root)
        snapshots[repo] = (root, comps)
        secret = [p for p in git(gdir, "ls-tree", "-r", "--name-only", snap).splitlines()
                  if re.search(C.SECRET_FILES, p) and not re.search(C.SECRET_KEEP, p)]
        left = [p for p in secret if os.path.exists(os.path.join(root, p))]
        if left:
            raise SystemExit("credential-bearing files still present in %s: %s" % (root, left))
        lock["subjects"][repo] = {"pinned": head, "snapshot": snap, "change": change, "components": comps,
                                  "app_lines": count_lines(root), "scrubbed": len(secret)}
    for row in matrix():
        root, comps = snapshots[row["repo"]]
        build_run(row, root, comps, tpl, lock)
    write_lock(lock)


def build_run(row, root, comps, tpl, lock):
    typ, repo = row["type"], row["repo"]
    scope = "." if typ in ("T0", "T1") else resolve_scope(row, comps, root)
    sroot = os.path.normpath(os.path.join(root, scope))
    items, total, extra = [], 0, {"prior_path": "{prior_path}"}
    if typ == "T0":
        extra["file"] = code_files(sroot)[0]
    elif typ == "T1":
        fs = code_files(sroot)[:5]
        extra["files"] = "\n".join(fs)
        extra["bytes"] = sum(os.path.getsize(os.path.join(sroot, f)) for f in fs)
        # Convention: n = len(splitlines()). Read shows an extra empty last line for a file that
        # ends with a newline, so T1 accepts n or n + 1 for those files (analyze.t1_valid).
        extra["t1_lines"] = {f: {"lines": len(read(sroot, f).splitlines()),
                                 "ends_with_newline": read(sroot, f).endswith("\n")} for f in fs}
    else:
        items, total = coverage(root, typ, scope, comps)
        if typ == "TASK":
            extra["body"] = "TASK_" + repo
        if typ == "GDPR":
            extra["requirement"] = tpl["REQ9"]
        if typ == "EXPLAIN":
            flows = coverage(root, "FLOW", ".", comps)[0]
            first = flows[0]["text"].split(" (")[0].replace("Candidate external calls in ", "") if flows else "unknown"
            extra["finding"] = ("Candidate finding to verify (Req 6, recipients): a call in %s may send personal "
                                "data to a third party. Check whether personal data is sent, to whom, and whether "
                                "that recipient is declared anywhere in the repository." % first)
            items, total = [{"id": "EXPLAIN-001", "text": "The finding above"}], 1
    d = os.path.join(C.E5_HOME, "frozen", repo, row["id"])
    os.makedirs(d, exist_ok=True)
    user = render(tpl, typ, items, "%s (%s)" % (scope, repo), extra)
    sch = json.dumps(schema(typ, [i["id"] for i in items]), sort_keys=True)
    meta = {"scope": scope, "scope_root": sroot, "app_root": root,
            "scope_lines": count_lines(sroot), "app_lines": count_lines(root),
            "item_ids": [i["id"] for i in items], "items_total": total,
            "needs_prior": typ in ("GDPR", "TASK", "BUSPROC", "EXPLAIN"),
            "bytes_read": extra.get("bytes"), "t1_lines": extra.get("t1_lines")}
    for name, content in (("user.md", user), ("schema.json", sch), ("system.md", tpl["SYSTEM"]),
                          ("inputs.json", json.dumps(meta, sort_keys=True))):
        with open(os.path.join(d, name), "w") as f:
            f.write(content)
        lock["inputs"]["%s/%s/%s" % (repo, row["id"], name)] = sha(content)


PRIOR_SOURCES = ("ARCH", "INV", "FLOW")
PRIOR_USERS = ("GDPR", "TASK", "BUSPROC", "EXPLAIN")


def live_attempt(run_dir):
    """The latest attempt that was not discarded, as (dir, record), or None."""
    if not os.path.isdir(run_dir):
        return None
    found = None
    for d in sorted(os.listdir(run_dir)):
        f = os.path.join(run_dir, d, "attempt.json")
        if d.startswith("attempt-") and os.path.exists(f):
            rec = json.loads(read(os.path.join(run_dir, d), "attempt.json"))
            if not rec.get("discarded"):
                found = (os.path.join(run_dir, d), rec)
    return found


def build_prior(repo, home=None):
    """Prior bundle from this repo's first medium ARCH, INV and FLOW attempts (state valid).
    Only claims with evidence the source run's own tools returned are kept; locators are
    rebased to the application root. Immutable once any dependent run has launched."""
    import trace
    home = home or C.E5_HOME
    rows = matrix()
    users = [r["id"] for r in rows if r["repo"] == repo and r["type"] in PRIOR_USERS]
    if any(os.path.isdir(os.path.join(home, "runs", u)) for u in users):
        raise SystemExit("prior bundle for %s is in use by a launched run; it cannot change" % repo)
    sources = [r for r in rows if r["repo"] == repo and r["type"] in PRIOR_SOURCES and r["effort"] == "medium"
               and r["repeat"] == "1" and r["scope_role"] == "core"]
    bundle = {"repo": repo, "claims": [], "sources": []}
    for r in sources:
        la = live_attempt(os.path.join(home, "runs", r["id"]))
        if not la or la[1].get("state") != "valid":
            raise SystemExit("run %s has no valid attempt; prior cannot be built" % r["id"])
        d, meta = la
        with open(os.path.join(d, "stream.jsonl")) as fh:
            rec = trace.parse(fh.readlines(), meta["scope_root"], meta["scope"], meta.get("cli_version"))
        so = rec["result"].get("structured_output") or {}
        bundle["sources"].append({"run": r["id"], "attempt": os.path.basename(d), "scope": meta["scope"],
                                  "snapshot": meta["app_root"].rsplit("@", 1)[-1]})
        for it in so.get("items", []):
            for c in it.get("claims") or []:
                locs = [l for l in c.get("locators") or [] if trace.locator_valid(l, rec["returned"])]
                if not locs:
                    continue
                bundle["claims"].append({
                    "source_run": r["id"], "item": it.get("id"), "kind": c.get("kind"),
                    "statement": c.get("statement"),
                    "locators": [dict(l, path=trace.app_rel(os.path.normpath(l["path"]), meta["scope"]))
                                 for l in locs]})
    text = json.dumps(bundle, indent=1, sort_keys=True)
    os.makedirs(os.path.join(home, "frozen", repo), exist_ok=True)
    with open(os.path.join(home, "frozen", repo, "prior.json"), "w") as f:
        f.write(text)
    lock = json.loads(read(os.path.join(home, "frozen"), "lock.json"))
    lock["inputs"]["%s/prior.json" % repo] = sha(text)
    write_lock(lock, home, public=(home == C.E5_HOME))
    return bundle


def write_lock(lock, home=None, public=True):
    home = home or C.E5_HOME
    os.makedirs(os.path.join(home, "frozen"), exist_ok=True)
    with open(os.path.join(home, "frozen", "lock.json"), "w") as f:
        json.dump(lock, f, indent=1, sort_keys=True)
    if not public:
        return
    keep = ("pinned", "snapshot", "change", "app_lines", "scrubbed")
    pub = {"inputs": lock["inputs"], "cli_version": lock.get("cli_version"),
           "subjects": {r: {k: v for k, v in s.items() if k in keep} for r, s in lock["subjects"].items()}}
    with open(os.path.join(HERE, "frozen.lock.json"), "w") as f:
        json.dump(pub, f, indent=1, sort_keys=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["subjects"]:
        freeze_subjects()
    elif sys.argv[1:2] == ["prior"] and len(sys.argv) == 3:
        build_prior(sys.argv[2])
    else:
        raise SystemExit(__doc__)
