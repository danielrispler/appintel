#!/usr/bin/env python3
"""Measure one cloned repository and write benchmark inputs.

Usage: python3 -I measure.py <name> [--no-graphify] [--window 2000] [--graphify-timeout SEC]

Reads  data/real-src/<name>/   (a git clone with the default-branch head checked out)
Writes data/real/<name>/{commits.jsonl,nodes.jsonl,edges.jsonl,stats.json}
       data/graphify-out/<name>/   (Graphify output, kept for inspection)

Only git commands, file reads and Graphify's static parser are run against the
repository. Nothing from the repository is executed. No LLM is called.
"""
import argparse, collections, json, math, os, re, shutil, subprocess, sys, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
TOOLS = os.path.join(ROOT, ".tools")
GRAPHIFY = os.path.join(TOOLS, "gvenv", "bin", "graphify")
SCC = os.path.join(TOOLS, "scc", "scc")


def sh(cmd, cwd=None, env=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True,
                       errors="replace")
    if check and r.returncode != 0:
        raise RuntimeError("%s failed: %s" % (cmd, r.stderr[-500:]))
    return r.stdout


def git(repo, *args):
    return sh(["git", "-c", "core.quotepath=off", "-C", repo] + list(args))


def dist(xs):
    """mean / median / p95 / max of a list of numbers (nearest-rank p95)."""
    if not xs:
        return {"n": 0, "mean": 0, "median": 0, "p95": 0, "max": 0}
    s = sorted(xs)
    n = len(s)
    med = s[n // 2] if n % 2 else (s[n // 2 - 1] + s[n // 2]) / 2
    return {"n": n, "mean": round(sum(s) / n, 3), "median": med,
            "p95": s[max(0, math.ceil(0.95 * n) - 1)], "max": s[-1]}


# --------------------------------------------------------------------------
# C. history
# --------------------------------------------------------------------------
def history(repo, window, tracked_n):
    fmt = "\x01%H %P\x02%s"
    out = git(repo, "log", "-n", str(window), "--topo-order", "--reverse",
              "--no-renames", "--root", "--diff-merges=first-parent",
              "--name-only", "--format=" + fmt)
    commits = []
    cur = None
    for line in out.split("\n"):
        if line.startswith("\x01"):
            head, subj = line[1:].split("\x02", 1)
            parts = head.split()
            cur = {"sha": parts[0], "parents": parts[1:], "files": [], "subject": subj}
            commits.append(cur)
        elif line and cur is not None:
            cur["files"].append(line)
    inwin = {c["sha"] for c in commits}
    seen = set()
    for c in commits:  # parents must precede children among in-window parents
        for p in c["parents"]:
            if p in inwin and p not in seen:
                raise RuntimeError("topological order violated at " + c["sha"])
        seen.add(c["sha"])
    for c in commits:
        c["all_parents"] = c["parents"]
        c["parents"] = [p for p in c["parents"] if p in inwin]

    n = len(commits)
    merges = [c for c in commits if len(c["all_parents"]) >= 2]
    octo = [c for c in commits if len(c["all_parents"]) >= 3]
    nonmerge = [c for c in commits if len(c["all_parents"]) < 2]
    fc = [len(c["files"]) for c in commits]

    side, gap = [], []
    for c in merges:
        m, p1 = c["sha"], c["all_parents"][0]
        # commits merged in = reachable from M but not from first parent, minus M itself
        side.append(int(git(repo, "rev-list", "--count", m, "^" + p1).strip()) - 1)
        others = c["all_parents"][1:]
        mb = sh(["git", "-C", repo, "merge-base", p1] + others[:1], check=False).strip()
        if mb:  # mainline commits between fork point and merge
            gap.append(int(git(repo, "rev-list", "--count", mb + ".." + p1).strip()))

    def share_gt(frac):
        return round(sum(1 for x in fc if x > frac * tracked_n) / n, 4) if n else 0

    pr_suffix = sum(1 for c in commits if re.search(r"\(#\d+\)\s*$", c["subject"]))
    distinct = set()
    for c in commits:
        distinct.update(c["files"])
    stats = {
        "window_requested": window, "commits": n,
        "reached_root": any(not c["all_parents"] for c in commits),
        "merge_commits": len(merges), "merge_share": round(len(merges) / n, 4) if n else 0,
        "octopus_merges": len(octo),
        "merged_in_commits_per_merge": dist(side),
        "mainline_commits_between_fork_and_merge": dist(gap),
        "first_parent_chain_only": len(merges) == 0,
        "subject_ends_with_pr_number_share": round(pr_suffix / n, 4) if n else 0,
        "files_changed_per_commit_all": dist(fc),
        "files_changed_per_commit_nonmerge": dist([len(c["files"]) for c in nonmerge]),
        "files_changed_per_merge_vs_first_parent": dist([len(c["files"]) for c in merges]),
        "files_changed_share_of_tracked": dist([round(x / tracked_n, 5) for x in fc]) if tracked_n else None,
        "share_commits_touching_gt_1pct_files": share_gt(0.01),
        "share_commits_touching_gt_10pct_files": share_gt(0.10),
        "commits_with_zero_files": sum(1 for x in fc if x == 0),
        "distinct_files_touched_in_window": len(distinct),
        "delta_rows_sum_files_changed": sum(fc),
        "manifest_rows_commits_x_tracked_files_at_head": n * tracked_n,
        "manifest_over_delta_ratio": round(n * tracked_n / max(1, sum(fc)), 1),
        "tracked_files_at_head_used_as_denominator": tracked_n,
        "first_commit_date": git(repo, "log", "-1", "--format=%cI", commits[0]["sha"]).strip() if n else None,
        "last_commit_date": git(repo, "log", "-1", "--format=%cI", commits[-1]["sha"]).strip() if n else None,
    }
    return commits, stats


# --------------------------------------------------------------------------
# A. size proxies
# --------------------------------------------------------------------------
TEST_RE = re.compile(r"(^|/)(tests?|__tests__|__mocks__|spec|e2e|cypress|fixtures|testdata|node_modules|vendor|third_party)(/|$)|\.(test|spec)\.[a-z]+$|_test\.(go|py)$|Test\.java$|Tests?\.cs$")
TEXT_EXT = {".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".go", ".java", ".kt", ".cs", ".rb", ".php",
            ".rs", ".ex", ".exs", ".scala", ".proto", ".sql", ".prisma", ".yaml", ".yml", ".json", ".toml",
            ".env", ".conf", ".properties", ".xml", ".gradle", ".tf", ".cfg", ".ini", ".sh", ".html", ".vue", ".swift"}
CODE_EXT = {".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".go", ".java", ".kt", ".cs", ".rb", ".php",
            ".rs", ".ex", ".exs", ".scala", ".proto", ".cpp", ".cc", ".h", ".hpp", ".vue"}

ROUTE_PATTERNS = {
    "express_like_method_call": re.compile(r"""\b(?:app|router|server|api|r|e|g|route|routes|Router)\.(?:get|post|put|delete|patch|all|use)\(\s*['"`]/"""),
    "decorator_http_verb": re.compile(r"@(?:Get|Post|Put|Delete|Patch|Head|Options)(?:Mapping)?\("),
    "spring_request_mapping": re.compile(r"@RequestMapping\("),
    "python_route_decorator": re.compile(r"@\w+\.(?:get|post|put|delete|patch|route|websocket)\(\s*['\"]"),
    "django_url": re.compile(r"\b(?:re_)?path\(\s*r?['\"]"),
    "go_handler": re.compile(r"\b(?:HandleFunc|Handle)\(\s*\""),
    "go_router_verb": re.compile(r"\.(?:GET|POST|PUT|DELETE|PATCH)\(\s*\""),
    "aspnet_attribute": re.compile(r"\[Http(?:Get|Post|Put|Delete|Patch)"),
    "aspnet_minimal": re.compile(r"\.Map(?:Get|Post|Put|Delete|Patch)\("),
    "ruby_route": re.compile(r"^\s*(?:get|post|put|delete|patch)\s+['\"]/", re.M),
    "grpc_rpc_in_proto": re.compile(r"^\s*rpc\s+\w+\s*\(", re.M),
    "trpc_procedure": re.compile(r"\.(?:query|mutation)\(\s*(?:async\s*)?\("),
}
URL_RE = re.compile(r"https?://([A-Za-z0-9][A-Za-z0-9.-]*\.[A-Za-z]{2,})")
NOISE_HOST = re.compile(r"(^|\.)(example\.(com|org|net)|localhost|w3\.org|json-schema\.org|schemas?\.[a-z.]+|xmlns|apache\.org|opensource\.org|mozilla\.org|creativecommons\.org|gnu\.org|ietf\.org|wikipedia\.org|stackoverflow\.com|youtube\.com|twitter\.com|x\.com|medium\.com|githubusercontent\.com|github\.com|github\.io|gitlab\.com|npmjs\.(com|org)|docs\.[a-z.]+|[a-z]+\.invalid|test|local)$", re.I)
MANIFESTS = ["package.json", "go.mod", "pom.xml", "build.gradle", "build.gradle.kts", "requirements.txt",
             "pyproject.toml", "Cargo.toml", "Gemfile", "composer.json", "mix.exs", "setup.py"]


def read(repo, path, limit=1_000_000):
    try:
        p = os.path.join(repo, path)
        if os.path.islink(p) or os.path.getsize(p) > limit:
            return ""
        with open(p, "r", encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def size_proxies(repo, tracked):
    res = {"tracked_files": len(tracked)}
    if os.path.exists(SCC):
        j = json.loads(sh([SCC, "--format", "json", "--no-cocomo", "--no-complexity", "--no-gen",
                           "--exclude-dir", ".git,graphify-out", repo]))
        langs = {x["Name"]: {"files": x["Count"], "lines": x["Lines"], "code": x["Code"],
                             "comments": x["Comment"], "blank": x["Blank"]} for x in j}
        res["scc_by_language"] = dict(sorted(langs.items(), key=lambda kv: -kv[1]["code"]))
        res["scc_total"] = {k: sum(v[k] for v in langs.values()) for k in ("files", "lines", "code")}
        res["scc_note"] = "scc over the checkout directory (respects .gitignore; generated files skipped with --no-gen). Tracked files only differ by ignored/untracked files, none expected."

    base = lambda p: os.path.basename(p)
    dockerfiles = [p for p in tracked if re.match(r"^(Dockerfile(\..+)?|.+\.Dockerfile)$", base(p))]
    compose_files = [p for p in tracked if re.match(r"^(docker-)?compose(\..+)?\.ya?ml$", base(p)) or re.match(r"^docker-compose.*\.ya?ml$", base(p))]
    compose_services = set()
    compose_per_file = {}
    for p in compose_files:
        txt = read(repo, p)
        m = re.search(r"^services:\s*\n((?:[ \t]+.*\n|\s*\n|#.*\n)+)", txt, re.M)
        names = set()
        if m:
            for line in m.group(1).split("\n"):
                mm = re.match(r"^( {2}|\t)([A-Za-z0-9_.-]+):\s*(#.*)?$", line)
                if mm:
                    names.add(mm.group(2))
        compose_per_file[p] = len(names)
        compose_services |= names
    k8s = collections.Counter()
    for p in tracked:
        if p.endswith((".yaml", ".yml")) and not TEST_RE.search(p):
            txt = read(repo, p, 300_000)
            for m in re.finditer(r"^kind:\s*(Deployment|StatefulSet|DaemonSet)\s*$", txt, re.M):
                k8s[m.group(1)] += 1
    manifests = collections.Counter()
    manifests_nonroot = collections.Counter()
    for p in tracked:
        b = base(p)
        if b in MANIFESTS or b.endswith(".csproj"):
            key = ".csproj" if b.endswith(".csproj") else b
            if not TEST_RE.search(p):
                manifests[key] += 1
                if "/" in p:
                    manifests_nonroot[key] += 1
    res["deployables"] = {
        "dockerfiles": len(dockerfiles),
        "dockerfile_paths_sample": dockerfiles[:40],
        "compose_files": compose_files,
        "compose_services_per_file": compose_per_file,
        "compose_services_distinct_names": len(compose_services),
        "k8s_workloads_by_kind": dict(k8s),
        "package_manifests_excluding_test_paths": dict(manifests),
        "package_manifests_not_at_repo_root": dict(manifests_nonroot),
        "heuristic": "Dockerfile* names; services: block keys in compose files; 'kind: Deployment|StatefulSet|DaemonSet' lines in non-test YAML; manifest file names. Rough: counts files, not verified deployables.",
    }

    # routes, models, hosts
    routes = collections.Counter()
    routes_files = collections.Counter()
    models = collections.Counter()
    fields = collections.Counter()
    hosts_all, hosts_filtered = set(), set()
    nextjs_routes = 0
    for p in tracked:
        ext = os.path.splitext(p)[1].lower()
        is_test = bool(TEST_RE.search(p))
        if ext in CODE_EXT and not is_test:
            if re.search(r"(^|/)app/.*/route\.(ts|js)$|(^|/)pages/api/", p):
                nextjs_routes += 1
        if ext not in TEXT_EXT and base(p) != "Dockerfile":
            continue
        txt = read(repo, p)
        if not txt:
            continue
        if ext in CODE_EXT and not is_test and not base(p).endswith((".pb.go", "_pb2.py", "_pb2_grpc.py")):
            for k, rx in ROUTE_PATTERNS.items():
                c = len(rx.findall(txt))
                if c:
                    routes[k] += c
                    routes_files[k] += 1
        if is_test:
            continue
        # models and fields
        if ext == ".prisma":
            for m in re.finditer(r"^model\s+(\w+)\s*\{(.*?)^\}", txt, re.M | re.S):
                models["prisma_model"] += 1
                fields["prisma_field"] += sum(
                    1 for l in m.group(2).split("\n")
                    if re.match(r"^\s+[A-Za-z_]\w*\s+[A-Za-z]", l) and not l.strip().startswith("@@"))
        elif ext == ".sql":
            for m in re.finditer(r"CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[^\s(]+\s*\((.*?)\n\s*\)\s*[;A-Za-z]", txt, re.I | re.S):
                models["sql_create_table"] += 1
                fields["sql_column_lines"] += sum(
                    1 for l in m.group(1).split("\n")
                    if re.match(r"^\s*[\"`\[]?[A-Za-z_]\w*[\"`\]]?\s+[A-Za-z]", l)
                    and not re.match(r"^\s*(PRIMARY|FOREIGN|UNIQUE|CONSTRAINT|CHECK|KEY|INDEX)\b", l, re.I))
        elif ext == ".py":
            n = len(re.findall(r"^class\s+\w+\(.*\bmodels\.Model\b.*\):|^class\s+\w+\(.*\bBase(?:Model)?\b.*\):\s*$", txt, re.M))
            if n and re.search(r"django|sqlalchemy", txt):
                models["python_orm_class(django/sqlalchemy)"] += n
                fields["python_orm_field"] += len(re.findall(r"=\s*(?:models\.\w+Field|models\.ForeignKey|models\.OneToOneField|models\.ManyToManyField|Column\(|mapped_column\(|FlexibleForeignKey|\w*Field\()", txt))
        elif ext in (".ts", ".js"):
            n = len(re.findall(r"@Entity\(|\.init\(\s*\{\s*(?:id|\w+):|sequelize\.define\(|new\s+Schema\(|mongoose\.model\(", txt))
            if n:
                models["js_orm_model(sequelize/typeorm/mongoose)"] += n
                fields["js_orm_field"] += len(re.findall(r"type:\s*DataTypes\.|@Column\(|@PrimaryGeneratedColumn\(", txt))
        elif ext == ".proto":
            models["protobuf_message_(not_db)"] += len(re.findall(r"^\s*message\s+\w+", txt, re.M))
        # hostnames
        if ext in TEXT_EXT and not p.endswith(("package-lock.json", "yarn.lock", "pnpm-lock.yaml", "go.sum")) and ext not in (".html",):
            for h in URL_RE.findall(txt):
                h = h.lower().rstrip(".")
                hosts_all.add(h)
                if not NOISE_HOST.search(h):
                    hosts_filtered.add(h)
    res["http_routes_rough"] = {
        "by_pattern_matches": dict(routes), "by_pattern_files": dict(routes_files),
        "nextjs_route_files": nextjs_routes,
        "total_matches_excluding_grpc_and_trpc": sum(v for k, v in routes.items() if k not in ("grpc_rpc_in_proto", "trpc_procedure")) + nextjs_routes,
        "grpc_rpc_definitions": routes.get("grpc_rpc_in_proto", 0),
        "heuristic": "Regex over non-test code files (test dirs, *.test/spec, generated pb files excluded). Counts pattern matches, so it over-counts router-use calls and under-counts frameworks not listed. Rough, order-of-magnitude only.",
    }
    res["db_models_rough"] = {
        "models_by_kind": dict(models), "fields_by_kind": dict(fields),
        "models_total_excluding_protobuf": sum(v for k, v in models.items() if "protobuf" not in k),
        "fields_total": sum(fields.values()),
        "heuristic": "Regex per ORM/DDL style in non-test files: Prisma models, SQL CREATE TABLE, Django/SQLAlchemy classes, Sequelize/TypeORM/Mongoose. Fields are line-pattern counts. Rough.",
    }
    res["external_hostnames_rough"] = {
        "distinct_all": len(hosts_all), "distinct_after_noise_filter": len(hosts_filtered),
        "sample_after_filter": sorted(hosts_filtered)[:25],
        "heuristic": "Regex https?://host in non-test text/code/config files (lockfiles and HTML excluded), lowercased. The filter drops localhost, example.*, w3.org, schema hosts, licence and doc sites, github, social. Includes hosts in comments and strings; does not see hosts assembled at run time or in env. Rough.",
    }
    return res


# --------------------------------------------------------------------------
# B. Graphify
# --------------------------------------------------------------------------
def run_graphify(repo, outdir, timeout):
    shutil.rmtree(outdir, ignore_errors=True)  # cold run: no AST cache from earlier runs
    os.makedirs(outdir, exist_ok=True)
    env = {k: v for k, v in os.environ.items()
           if k not in ("ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY")}
    env["GRAPHIFY_BACKEND"] = "none"
    env["GRAPHIFY_OUT"] = outdir
    cmd = ["/usr/bin/time", "-l", GRAPHIFY, "extract", ".", "--code-only"]
    t0 = time.time()
    try:
        r = subprocess.run(cmd, cwd=repo, env=env, capture_output=True, text=True,
                           errors="replace", timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "timeout_s": timeout}
    wall = time.time() - t0
    err = r.stderr
    rss = re.search(r"(\d+)\s+maximum resident set size", err)
    pk = re.search(r"(\d+)\s+peak memory footprint", err)
    warns = [l for l in err.split("\n") if "warning" in l.lower() or "incomplete" in l.lower()]
    return {"status": "ok" if r.returncode == 0 else "failed", "returncode": r.returncode,
            "wall_seconds": round(wall, 2),
            "max_rss_mb": round(int(rss.group(1)) / 1e6, 1) if rss else None,
            "peak_footprint_mb": round(int(pk.group(1)) / 1e6, 1) if pk else None,
            "command": "env -u ANTHROPIC_API_KEY -u OPENAI_API_KEY -u GEMINI_API_KEY -u GOOGLE_API_KEY GRAPHIFY_BACKEND=none GRAPHIFY_OUT=<outdir> /usr/bin/time -l graphify extract . --code-only  (cwd = repo)",
            "warning_lines_sample": warns[:8], "warning_lines_total": len(warns),
            "stderr_tail": [l for l in err.split("\n") if l.startswith("[graphify extract] wrote")][:3]}


def node_kind(n):
    ft = n.get("file_type")
    if ft == "rationale":
        return "rationale"
    if ft == "concept":
        return "external_ref" if n.get("external") else "dependency"
    md = n.get("metadata") or {}
    if isinstance(md, dict) and md.get("kind"):
        return str(md["kind"])
    lab = n.get("label", "")
    sf = n.get("source_file", "")
    if sf and lab == os.path.basename(sf):
        return "file"
    if lab.endswith("()"):
        return "method" if lab.startswith(".") else "function"
    if n.get("type"):
        return str(n["type"])
    return "symbol"


def convert_graph(gpath, tracked_set, outdir):
    g = json.load(open(gpath))
    nodes = g["nodes"]
    links = g["links"]
    byid = {n["id"]: n for n in nodes}

    def norm(p):
        p = p.replace("\\", "/") if p else ""
        return p[2:] if p.startswith("./") else p

    # edge direction: arc order, with explicit _src/_tgt markers when present
    arcs = []
    for l in links:
        s, t = l["source"], l["target"]
        if "_src" in l and "_tgt" in l:
            s, t = l["_src"], l["_tgt"]
        arcs.append((s, t, l))
    # file of each node, falling back to a file of an incident edge
    nfile = {n["id"]: norm(n.get("source_file", "")) for n in nodes}
    fb = {}
    for s, t, l in arcs:
        sf = norm(l.get("source_file", ""))
        if sf in tracked_set:
            fb.setdefault(s, sf)
            fb.setdefault(t, sf)
    raw_missing = raw_untracked = fallback_used = still_empty = 0
    for i, f in list(nfile.items()):
        if not f:
            raw_missing += 1
        elif f not in tracked_set:
            raw_untracked += 1
        if f not in tracked_set:
            if i in fb:
                nfile[i] = fb[i]
                fallback_used += 1
            else:
                nfile[i] = ""
                still_empty += 1
    kinds = collections.Counter()
    with open(os.path.join(outdir, "nodes.jsonl"), "w") as f:
        for n in nodes:
            k = node_kind(n)
            kinds[k] += 1
            f.write(json.dumps({"id": n["id"], "kind": k, "file": nfile[n["id"]]}) + "\n")
    rels = collections.Counter()
    dangling = 0
    per_file_edges = collections.Counter()
    seen = set()
    with open(os.path.join(outdir, "edges.jsonl"), "w") as f:
        for s, t, l in arcs:
            if s not in byid or t not in byid:
                dangling += 1
                continue
            rels[l["relation"]] += 1
            per_file_edges[nfile[s]] += 1
            f.write(json.dumps({"src": s, "dst": t, "rel": l["relation"], "file": nfile[s]}) + "\n")
    per_file_nodes = collections.Counter(v for v in nfile.values())
    files_with_nodes = [c for k, c in per_file_nodes.items() if k]
    files_with_edges = [c for k, c in per_file_edges.items() if k]
    conf = collections.Counter(l.get("confidence") for _, _, l in arcs)
    return {
        "graphify_version_recorded": g.get("graph", {}).get("graphify_version") if isinstance(g.get("graph"), dict) else None,
        "built_at_commit": g.get("built_at_commit"),
        "nodes": len(nodes), "edges": len(arcs) - dangling, "edges_dangling_dropped": dangling,
        "hyperedges_not_exported": len(g.get("hyperedges", [])),
        "nodes_by_kind": dict(kinds.most_common()),
        "nodes_by_file_type": dict(collections.Counter(n.get("file_type") for n in nodes)),
        "edges_by_relation": dict(rels.most_common()),
        "edges_by_confidence": dict(conf),
        "node_file_missing_in_graph": raw_missing, "node_file_not_a_tracked_path": raw_untracked,
        "node_file_repaired_from_incident_edge": fallback_used, "node_file_left_empty": still_empty,
        "files_with_nodes": len(files_with_nodes),
        "nodes_per_file(files_with_nodes)": dist(files_with_nodes),
        "edges_per_file(by_source_node_file)": dist(files_with_edges),
        "nodes_per_tracked_file_mean": round(len(nodes) / max(1, len(tracked_set)), 3),
        "edges_per_tracked_file_mean": round(len(arcs) / max(1, len(tracked_set)), 3),
        "graph_json_bytes": os.path.getsize(gpath),
        "kind_heuristic": "Graphify has no node kind. kind = rationale / external_ref / dependency from file_type; else metadata.kind; else 'file' if label equals the file's basename, 'function' or 'method' if label ends with '()', else type or 'symbol'.",
        "direction_note": "arc order of graph.json 'links' (source -> target); _src/_tgt used when present.",
    }


def validate(outdir):
    ids = set()
    n = 0
    for line in open(os.path.join(outdir, "nodes.jsonl")):
        o = json.loads(line)
        assert set(o) == {"id", "kind", "file"}
        ids.add(o["id"])
        n += 1
    assert len(ids) == n, "duplicate node ids"
    e = 0
    for line in open(os.path.join(outdir, "edges.jsonl")):
        o = json.loads(line)
        assert o["src"] in ids and o["dst"] in ids, "edge endpoint missing"
        e += 1
    seen = set()
    c = 0
    for line in open(os.path.join(outdir, "commits.jsonl")):
        o = json.loads(line)
        assert set(o) == {"sha", "parents", "files"}
        for p in o["parents"]:
            assert p in seen, "parent after child"
        seen.add(o["sha"])
        c += 1
    return {"nodes_lines": n, "edges_lines": e, "commits_lines": c, "result": "ok"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("--no-graphify", action="store_true")
    ap.add_argument("--window", type=int, default=2000)
    ap.add_argument("--graphify-timeout", type=int, default=1800)
    ap.add_argument("--skip-size", action="store_true")
    a = ap.parse_args()
    repo = os.path.join(ROOT, "data", "real-src", a.name)
    outdir = os.path.join(ROOT, "data", "real", a.name)
    gout = os.path.join(ROOT, "data", "graphify-out", a.name)
    os.makedirs(outdir, exist_ok=True)

    head = git(repo, "rev-parse", "HEAD").strip()
    branch = git(repo, "symbolic-ref", "--short", "HEAD").strip()
    tracked = [p for p in git(repo, "ls-files").split("\n") if p]
    tracked_set = set(tracked)
    stats = {"name": a.name, "head_sha": head, "branch": branch,
             "remote": git(repo, "config", "--get", "remote.origin.url").strip(),
             "total_commits_reachable": int(git(repo, "rev-list", "--count", "HEAD").strip()),
             "tools": {"git": sh(["git", "--version"]).strip(), "python": sys.version.split()[0],
                       "scc": sh([SCC, "--version"]).strip() if os.path.exists(SCC) else None,
                       "graphify": sh([os.path.join(TOOLS, "gvenv", "bin", "python"), "-c",
                                       "import importlib.metadata as m;print(m.version('graphifyy'))"]).strip()},
             "commands": {"history": "git log -n %d --topo-order --reverse --no-renames --root --diff-merges=first-parent --name-only" % a.window,
                          "merge_branch_length": "git rev-list --count <M> ^<M^1>  (minus 1); git merge-base <M^1> <M^2>; git rev-list --count <mb>..<M^1>"}}

    commits, hstats = history(repo, a.window, len(tracked))
    with open(os.path.join(outdir, "commits.jsonl"), "w") as f:
        for c in commits:
            f.write(json.dumps({"sha": c["sha"], "parents": c["parents"], "files": c["files"]}) + "\n")
    stats["C_history"] = hstats
    if not a.skip_size:
        stats["A_size"] = size_proxies(repo, tracked)
    if not a.no_graphify:
        gr = run_graphify(repo, gout, a.graphify_timeout)
        gp = os.path.join(gout, "graph.json")
        stats["B_graphify_run"] = gr
        if gr["status"] == "ok" and os.path.exists(gp):
            stats["B_graphify"] = convert_graph(gp, tracked_set, outdir)
            out_bytes = sum(os.path.getsize(os.path.join(dp, fn)) for dp, _, fns in os.walk(gout) for fn in fns)
            stats["B_graphify"]["graphify_out_dir_bytes"] = out_bytes
    if os.path.exists(os.path.join(outdir, "nodes.jsonl")) and not a.no_graphify:
        stats["validation"] = validate(outdir)
    with open(os.path.join(outdir, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    print(a.name, "done", head)


if __name__ == "__main__":
    main()
