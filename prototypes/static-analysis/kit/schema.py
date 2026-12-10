"""Label schema (protocol section 4) and the per-class fact key (section 7).

Structural checks only; kit/validate.py checks labels against the corpus.
"""
import json

FACT_CLASSES = ("route_handler", "server_action", "orm_site", "env_key",
                "outbound_call", "call_edge", "import_resolution")
EDGE_CLASSES = ("call_edge", "import_resolution")  # labelled only in the edge subset of the sample

# Key fields per class. Values are strings compared exactly (case preserved).
KEY_FIELDS = {
    "route_handler": ("framework", "method", "path"),     # framework: next_app | express
    "server_action": ("name",),
    "orm_site": ("orm", "model", "op"),                   # orm: prisma | drizzle; op below
    "env_key": ("name",),
    "outbound_call": ("client", "package", "operation"),  # client: fetch | axios | sdk
    "call_edge": ("target",),                             # repo:<path>#<qualified name> | ext:<specifier>#<export path>
    "import_resolution": ("target",),                     # repo:<path>#<export name> | repo:<path> | ext:<specifier>
}
UNRESOLVED = "unresolved"
ORM_OPS = ("create", "read", "update", "delete", "upsert", "raw")
EDGE_SCOPES = ("cross_file", "same_file", "external")
# Scored populations. 'call_edge' is the gated cross-file population; the other two are reported only.
SCORED_CLASSES = ("route_handler", "server_action", "orm_site", "env_key", "outbound_call",
                  "call_edge", "call_edge_same_file", "call_edge_external", "import_resolution")


def edge_scope(f):
    """Population of a call edge, derived from its target and unit: cross_file | same_file | external | None."""
    t = (f.get("key") or {}).get("target")
    if not isinstance(t, str) or t == UNRESOLVED:
        return None
    if t.startswith("ext:"):
        return "external"
    if t.startswith("repo:"):
        return "same_file" if t[5:].split("#", 1)[0] == f["unit"]["path"] else "cross_file"
    return None


def scoring_class(f):
    """The scored population a fact belongs to (labels keep the seven label classes)."""
    if f["class"] != "call_edge":
        return f["class"]
    return {"same_file": "call_edge_same_file", "external": "call_edge_external"}.get(edge_scope(f), "call_edge")


def decision_attrs(f):
    """Attributes outside the key that change a result (H8, H11, the call-edge population).
    Two labellers who agree on unit and key but differ here have not agreed."""
    a = f.get("attrs") or {}
    out = {"needs_types": f.get("needs_types")}
    if f["class"] == "outbound_call":
        tr = a.get("target_route")
        out["target_route"] = "internal" if isinstance(tr, dict) else tr
        out["method"] = a.get("method")
    if f["class"] == "call_edge":
        out["edge_scope"] = a.get("edge_scope")
    return out

SOURCE_KINDS = ("expression", "parameter", "jsx_field")
SINK_KINDS = ("call_argument", "argument_property", "action_parameter")
POS_STRATA = ("P1", "P2", "P3", "P4", "P5", "P6")
NEG_STRATA = ("N1", "N2", "N3", "N4", "N5")
STATUSES = ("proposed", "accepted", "unresolved", "rejected")
SPAN_FIELDS = ("path", "sl", "sc", "el", "ec")


def _span_ok(s):
    return isinstance(s, dict) and all(k in s for k in SPAN_FIELDS) and \
        all(isinstance(s[k], int) for k in SPAN_FIELDS[1:]) and isinstance(s["path"], str) and \
        not s["path"].startswith("/") and ".." not in s["path"].split("/")


def fact_key(f):
    """Canonical key string, or None if any key field is unresolved or missing."""
    k = f.get("key") or {}
    vals = []
    for field in KEY_FIELDS[f["class"]]:
        v = k.get(field)
        if not isinstance(v, str) or v == UNRESOLVED or v == "":
            if not (isinstance(v, str) and v == "" and (f["class"], field) in _EMPTY_OK):
                return None
        vals.append(v)
    return json.dumps(vals)


# fetch has no package and no operation; an empty string is a real value there.
_EMPTY_OK = {("outbound_call", "package"), ("outbound_call", "operation")}


def check_fact(f):
    errs = []
    if f.get("kind") != "fact":
        errs.append("kind must be fact")
    if f.get("class") not in FACT_CLASSES:
        return errs + ["unknown class %r" % f.get("class")]
    for req in ("id", "repo", "labeller", "unit", "unit_text_sha256", "key", "needs_types"):
        if req not in f:
            errs.append("missing %s" % req)
    if "unit" in f and not _span_ok(f["unit"]):
        errs.append("bad unit span")
    if not isinstance(f.get("needs_types"), bool):
        errs.append("needs_types must be boolean")
    k = f.get("key") or {}
    for field in KEY_FIELDS[f["class"]]:
        if field not in k:
            errs.append("missing key.%s" % field)
    if f["class"] == "orm_site" and k.get("op") not in ORM_OPS + (UNRESOLVED,):
        errs.append("bad orm op")
    if f["class"] == "route_handler" and k.get("framework") not in ("next_app", "express"):
        errs.append("bad framework")
    if f["class"] == "outbound_call" and k.get("client") not in ("fetch", "axios", "sdk"):
        errs.append("bad client")
    tr = (f.get("attrs") or {}).get("target_route")
    if tr is not None and tr not in ("external", UNRESOLVED) and not _span_ok(tr):
        errs.append("bad attrs.target_route")
    if f["class"] == "call_edge":
        want = edge_scope(f) if "unit" in f else None
        got = (f.get("attrs") or {}).get("edge_scope")
        if got not in EDGE_SCOPES + (UNRESOLVED,):
            errs.append("call_edge needs attrs.edge_scope")
        elif (want or UNRESOLVED) != got:
            errs.append("attrs.edge_scope %r disagrees with the target (%r)" % (got, want or UNRESOLVED))
    if f.get("status", "proposed") not in STATUSES:
        errs.append("bad status")
    return errs


PAIR_FIELDS = ("id", "client_call", "route", "route_key", "wire_field")


def pair_problems(halves):
    """A cross-component pair is one client half and one server half with identical pair records
    (same route identity and wire field), the client sending and the server reading that field."""
    by = {}
    for h in halves:
        by.setdefault(h.get("half"), []).append(h)
    if sorted(by) != ["client", "server"] or any(len(v) != 1 for v in by.values()):
        return ["a pair needs exactly one client half and one server half"]
    c, s = by["client"][0], by["server"][0]
    errs = []
    if any(c["pair"].get(k) != s["pair"].get(k) for k in PAIR_FIELDS):
        errs.append("the halves disagree on the pair record (route identity or wire field)")
    wf = c["pair"].get("wire_field")
    if c["sink"].get("field") != wf or s["source"].get("field") != wf:
        errs.append("the wire field does not cross: client sends %r, server reads %r, pair says %r"
                    % (c["sink"].get("field"), s["source"].get("field"), wf))
    return errs


def check_flow(fl):
    errs = []
    for req in ("id", "repo", "labeller", "polarity", "stratum", "source", "sink", "allowed_transformation",
                "forbidden_spans", "required_crossings", "reason", "cross_file", "intra_function"):
        if req not in fl:
            errs.append("missing %s" % req)
    if errs:
        return errs
    if fl["polarity"] not in ("positive", "negative"):
        errs.append("bad polarity")
    strata = POS_STRATA + ("X",) if fl["polarity"] == "positive" else NEG_STRATA
    if fl["stratum"] not in strata:
        errs.append("stratum %r not allowed for %s" % (fl["stratum"], fl["polarity"]))
    if fl["allowed_transformation"] != "unchanged":
        errs.append("allowed_transformation must be 'unchanged' in this experiment")
    for end, kinds in (("source", SOURCE_KINDS), ("sink", SINK_KINDS)):
        e = fl[end]
        if e.get("kind") not in kinds:
            errs.append("bad %s.kind" % end)
        if not _span_ok(e.get("span")):
            errs.append("bad %s.span" % end)
        if "text_sha256" not in e or not e.get("field"):
            errs.append("%s needs text_sha256 and field" % end)
    for name in ("forbidden_spans", "required_crossings", "reason_spans", "hops"):
        for s in fl.get(name, []):
            if not _span_ok(s):
                errs.append("bad span in %s" % name)
    if fl["polarity"] == "negative" and (not fl["reason"].strip() or not fl.get("reason_spans")):
        errs.append("a negative needs a reason and at least one reason span")
    if fl["stratum"] == "X" or fl.get("half"):
        if fl.get("half") not in ("client", "server") or not fl.get("pair"):
            errs.append("a cross-component half needs half and pair")
        else:
            p = fl["pair"]
            rk = p.get("route_key") or {}
            if not p.get("id") or not _span_ok(p.get("client_call")) or not _span_ok(p.get("route")):
                errs.append("pair needs id, client_call span and route span")
            if not rk.get("method") or not rk.get("path") or not p.get("wire_field"):
                errs.append("pair needs route_key {method, path} and wire_field")
            elif fl["half"] == "client" and fl["sink"].get("field") != p["wire_field"]:
                errs.append("client half: sink field must equal the pair's wire_field")
            elif fl["half"] == "server" and fl["source"].get("field") != p["wire_field"]:
                errs.append("server half: source field must equal the pair's wire_field")
    if fl.get("status", "proposed") not in STATUSES:
        errs.append("bad status")
    return errs
