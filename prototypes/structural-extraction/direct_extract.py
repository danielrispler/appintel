"""Direct tree-sitter extraction of definitions, imports and calls (throwaway, research #42).

Stands in for what AppIntel would write in Rust with the `tree-sitter` crate: the same
grammars, the same query language. Python is used only because the bindings were already
installed. Nothing in the analysed repositories is executed; files are only parsed.

  defs:    {name, kind, line, end_line, col, qname}
  imports: {line, end_line, module, names, target_file}
  calls:   {line, col, caller, callee, text, target, confidence}
           target = "path::qname" of an in-repo definition, or None (external / unresolved)

Resolution is deliberately simple (one pass, name based, per language):
  - local name -> definition in the same file (Python, TS) or same package dir (Go)
  - imported name / namespace / Go package alias -> definition in the imported in-repo file(s)
  - this.x() / self.x() -> method of the enclosing class
  - Go obj.M() on a non-package receiver -> unique method named M among the file's
    in-repo imported packages and its own package (confidence INFERRED)

Usage: python -I direct_extract.py <repo_root> <lang> <file>...   (lang: ts | go | py)
"""
import json, os, re, sys

from tree_sitter import Language, Parser, Query, QueryCursor
import tree_sitter_go, tree_sitter_python, tree_sitter_typescript

LANGS = {
    "go": Language(tree_sitter_go.language()),
    "py": Language(tree_sitter_python.language()),
    "ts": Language(tree_sitter_typescript.language_typescript()),
    "tsx": Language(tree_sitter_typescript.language_tsx()),
}
EXTS = {"go": (".go",), "py": (".py",), "ts": (".ts", ".tsx")}

# ---- queries: one block per language; this is the per-language cost --------------
Q = {
    "go": {
        "defs": """
          (function_declaration name: (identifier) @name) @def
          (method_declaration name: (field_identifier) @name) @def
          (type_spec name: (type_identifier) @name) @def
        """,
        "imports": "(import_spec name: (_)? @alias path: (interpreted_string_literal) @path) @imp",
        "calls": "(call_expression function: (_) @fn) @call",
    },
    "py": {
        "defs": """
          (function_definition name: (identifier) @name) @def
          (class_definition name: (identifier) @name) @def
        """,
        "imports": """
          (import_statement) @imp
          (import_from_statement) @imp
          (future_import_statement) @imp
        """,
        "calls": "(call function: (_) @fn) @call",
    },
    "ts": {
        "defs": """
          (function_declaration name: (identifier) @name) @def
          (generator_function_declaration name: (identifier) @name) @def
          (class_declaration name: (type_identifier) @name) @def
          (abstract_class_declaration name: (type_identifier) @name) @def
          (method_definition name: (_) @name) @def
          (interface_declaration name: (type_identifier) @name) @def
          (type_alias_declaration name: (type_identifier) @name) @def
          (enum_declaration name: (identifier) @name) @def
          (variable_declarator name: (identifier) @name value: [(arrow_function) (function_expression)]) @def
        """,
        "imports": """
          (import_statement source: (string) @path) @imp
          (export_statement source: (string) @path) @imp
          (call_expression function: (identifier) @req arguments: (arguments (string) @path) (#eq? @req "require")) @imp
          (call_expression function: (import) arguments: (arguments (string) @path)) @imp
        """,
        "calls": "(call_expression function: (_) @fn) @call",
    },
}
DEF_NODE = {
    "go": {"function_declaration", "method_declaration", "type_spec"},
    "py": {"function_definition", "class_definition"},
    "ts": {"function_declaration", "generator_function_declaration", "class_declaration",
           "abstract_class_declaration", "method_definition", "interface_declaration",
           "type_alias_declaration", "enum_declaration", "variable_declarator"},
}
CLASS_NODE = {"class_declaration", "abstract_class_declaration", "class_definition"}


def lang_of(path, lang):
    return "tsx" if lang == "ts" and path.endswith(".tsx") else lang


def txt(n):
    return n.text.decode("utf-8", "replace")


def run(q, lang, node):
    return QueryCursor(Query(LANGS[lang], q)).matches(node)


class FileFacts:
    def __init__(self, root, rel, lang):
        self.rel, self.lang = rel, lang
        src = open(os.path.join(root, rel), "rb").read()
        tl = lang_of(rel, lang)
        self.tree = Parser(LANGS[tl]).parse(src)
        self.defs, self.imports, self.calls = [], [], []
        self._defs(tl)
        self._imports(tl)

    def qname(self, node):
        parts = []
        n = node
        while n is not None:
            if n.type in DEF_NODE[self.lang]:
                nm = n.child_by_field_name("name")
                if nm is not None:
                    parts.append(txt(nm))
            n = n.parent
        return ".".join(reversed(parts))

    def _defs(self, tl):
        for _, m in run(Q[self.lang]["defs"], tl, self.tree.root_node):
            d, nm = m["def"][0], m["name"][0]
            kind = d.type
            if self.lang == "go" and kind == "method_declaration":
                recv = d.child_by_field_name("receiver")
                rtype = re.sub(r"[^\w]", " ", txt(recv)).split()[-1] if recv else ""
                q = f"{rtype}.{txt(nm)}"
            else:
                q = self.qname(d)
            self.defs.append({"name": txt(nm), "kind": kind, "line": d.start_point[0] + 1,
                              "end_line": d.end_point[0] + 1, "col": d.start_point[1] + 1, "qname": q})

    def _imports(self, tl):
        for _, m in run(Q[self.lang]["imports"], tl, self.tree.root_node):
            imp = m["imp"][0]
            names = []
            if self.lang == "py":
                mod_node = imp.child_by_field_name("module_name")
                if imp.type == "import_statement":
                    for c in imp.children_by_field_name("name"):
                        mod = txt(c.child_by_field_name("name") or c)
                        alias = c.child_by_field_name("alias")
                        self.imports.append(self._imp(imp, mod, [("*", txt(alias) if alias else mod)], "module"))
                    continue
                mod = txt(mod_node) if mod_node else "__future__"
                for c in imp.children_by_field_name("name"):
                    base = c.child_by_field_name("name") or c
                    alias = c.child_by_field_name("alias")
                    names.append((txt(base), txt(alias) if alias else txt(base)))
                self.imports.append(self._imp(imp, mod, names, "from"))
            elif self.lang == "go":
                path = txt(m["path"][0]).strip('"')
                alias = txt(m["alias"][0]) if "alias" in m else path.rsplit("/", 1)[-1]
                self.imports.append(self._imp(imp, path, [alias], "module"))
            else:
                path = txt(m["path"][0]).strip("'\"`")
                stmt = imp
                # local names bound by the import clause
                for c in stmt.children:
                    if c.type == "import_clause":
                        for cc in c.children:
                            if cc.type == "identifier":
                                names.append(("default", txt(cc)))
                            elif cc.type == "namespace_import":
                                names.append(("*", txt(cc.named_children[-1])))
                            elif cc.type == "named_imports":
                                for s in cc.named_children:
                                    if s.type == "import_specifier":
                                        n0 = s.child_by_field_name("name")
                                        a0 = s.child_by_field_name("alias")
                                        names.append((txt(n0), txt(a0) if a0 else txt(n0)))
                if stmt.type == "call_expression":  # require / import(): bound name, if any
                    p = stmt.parent
                    if p is not None and p.type == "variable_declarator":
                        nm = p.child_by_field_name("name")
                        if nm is not None and nm.type == "identifier":
                            names.append(("*", txt(nm)))
                        elif nm is not None:
                            for s in nm.named_children:
                                names.append((txt(s), txt(s)))
                self.imports.append(self._imp(stmt, path, names, "ts"))

    def _imp(self, node, module, names, style):
        return {"line": node.start_point[0] + 1, "end_line": node.end_point[0] + 1,
                "module": module, "names": names, "style": style, "target_file": None}

    def extract_calls(self, index):
        tl = lang_of(self.rel, self.lang)
        for _, m in run(Q[self.lang]["calls"], tl, self.tree.root_node):
            call, fn = m["call"][0], m["fn"][0]
            if self.lang == "ts" and fn.type == "import":
                continue
            callee = None
            recv = None
            if fn.type in ("identifier",):
                callee = txt(fn)
            elif fn.type in ("selector_expression",):
                callee, recv = txt(fn.child_by_field_name("field")), fn.child_by_field_name("operand")
            elif fn.type in ("attribute",):
                callee, recv = txt(fn.child_by_field_name("attribute")), fn.child_by_field_name("object")
            elif fn.type in ("member_expression",):
                callee, recv = txt(fn.child_by_field_name("property")), fn.child_by_field_name("object")
            else:
                callee = None  # computed callee, e.g. f()(), (a || b)()
            if self.lang == "ts" and callee == "require":
                continue
            caller = self.enclosing(call)
            target, conf = index.resolve(self, call, callee, recv, caller)
            self.calls.append({"line": call.start_point[0] + 1, "col": call.start_point[1] + 1,
                               "caller": caller, "callee": callee, "text": txt(fn)[:60],
                               "target": target, "confidence": conf})

    def enclosing(self, node):
        n = node.parent
        while n is not None:
            if n.type in DEF_NODE[self.lang] and n.child_by_field_name("name") is not None and not (
                    n.type == "variable_declarator" and (n.child_by_field_name("value") is None or
                                                         n.child_by_field_name("value").type not in ("arrow_function", "function_expression"))):
                if self.lang == "go" and n.type == "method_declaration":
                    recv = n.child_by_field_name("receiver")
                    rtype = re.sub(r"[^\w]", " ", txt(recv)).split()[-1]
                    return f"{rtype}.{txt(n.child_by_field_name('name'))}"
                return self.qname(n)
            n = n.parent
        return "<module>"

    def enclosing_class(self, node):
        n = node.parent
        while n is not None:
            if n.type in CLASS_NODE:
                return txt(n.child_by_field_name("name"))
            n = n.parent
        return None


class Index:
    """Whole-repo index of definitions and imports; resolves call targets."""

    def __init__(self, root, lang):
        self.root, self.lang = root, lang
        self.files = {}
        for d, dirs, fs in os.walk(root):
            dirs[:] = [x for x in dirs if x not in ("node_modules", ".git", "dist", "build")]
            for f in fs:
                if f.endswith(EXTS[lang]) and not f.endswith(".d.ts"):
                    rel = os.path.relpath(os.path.join(d, f), root)
                    try:
                        self.files[rel] = FileFacts(root, rel, lang)
                    except Exception as ex:  # parse failure: record and continue
                        print(f"parse fail {rel}: {ex}", file=sys.stderr)
        self.gomods = {}
        if lang == "go":
            for d, dirs, fs in os.walk(root):
                if "go.mod" in fs:
                    first = open(os.path.join(d, "go.mod")).readline().split()
                    if len(first) == 2:
                        self.gomods[first[1]] = os.path.relpath(d, root)
        for ff in self.files.values():
            for imp in ff.imports:
                imp["target_file"] = self.resolve_module(ff.rel, imp)

    # ---- module resolution --------------------------------------------------------
    def resolve_module(self, rel, imp):
        mod = imp["module"]
        if self.lang == "ts":
            if not mod.startswith("."):
                return None
            base = os.path.normpath(os.path.join(os.path.dirname(rel), mod))
            for cand in (base, base + ".ts", base + ".tsx", base + "/index.ts", base + "/index.tsx"):
                if cand in self.files:
                    return cand
            return None
        if self.lang == "py":
            here = os.path.dirname(rel)
            if mod.startswith("."):
                dots = len(mod) - len(mod.lstrip("."))
                base = here
                for _ in range(dots - 1):
                    base = os.path.dirname(base)
                parts = [p for p in mod.lstrip(".").split(".") if p]
                cands = [os.path.join(base, *parts)]
            else:
                parts = mod.split(".")
                # absolute: try relative to every ancestor directory of the importing file
                cands, d = [], here
                while True:
                    cands.append(os.path.join(d, *parts))
                    if not d:
                        break
                    d = os.path.dirname(d)
            for c in cands:
                c = os.path.normpath(c)
                for f in (c + ".py", os.path.join(c, "__init__.py")):
                    if f in self.files:
                        return f
            return None
        if self.lang == "go":
            for modpath, d in self.gomods.items():
                if mod == modpath or mod.startswith(modpath + "/"):
                    return os.path.normpath(os.path.join(d, mod[len(modpath):].lstrip("/")))  # a package dir
            return None

    def defs_in(self, target):
        """target: a file (py/ts) or a package dir (go)."""
        if target is None:
            return []
        if self.lang == "go":
            return [(f, d) for f, ff in self.files.items() if os.path.dirname(f) == target and not f.endswith("_test.go") for d in ff.defs]
        ff = self.files.get(target)
        return [(target, d) for d in ff.defs] if ff else []

    def find(self, target, name, top_only=True):
        hits = [(f, d) for f, d in self.defs_in(target)
                if d["name"] == name and (not top_only or "." not in d["qname"] or self.lang == "go")]
        if self.lang == "go":
            hits = [(f, d) for f, d in hits if d["kind"] != "method_declaration"]
        return hits

    @staticmethod
    def key(fd):
        f, d = fd
        return f"{f}::{d['qname']}"

    # ---- call resolution ----------------------------------------------------------
    def resolve(self, ff, call, callee, recv, caller):
        if callee is None:
            return None, None
        L = self.lang
        if recv is None:
            local = self.find(os.path.dirname(ff.rel) if L == "go" else ff.rel, callee)
            if L == "go":
                local = [h for h in local if h[1]["kind"] != "type_spec"]  # T(x) is a conversion
            if local:
                return self.key(local[0]), "EXTRACTED"
            for imp in ff.imports:
                for orig, alias in (imp["names"] if L != "go" else []):
                    if alias == callee and imp["target_file"]:
                        hit = self.find(imp["target_file"], orig if orig not in ("default", "*") else callee)
                        if hit:
                            return self.key(hit[0]), "EXTRACTED"
            return None, None
        rtxt = txt(recv)
        if rtxt in ("this", "self"):
            cls = ff.enclosing_class(call)
            for d in ff.defs:
                if d["name"] == callee and cls and d["qname"].endswith(f"{cls}.{callee}"):
                    return self.key((ff.rel, d)), "EXTRACTED"
            return None, None
        # namespace / package / module receiver
        for imp in ff.imports:
            if not imp["target_file"]:
                continue
            aliases = imp["names"] if L == "go" else [a for o, a in imp["names"] if o in ("*", "default")] + (
                [a for o, a in imp["names"]] if L == "py" and imp["style"] == "module" else [])
            if rtxt in aliases:
                hit = self.find(imp["target_file"], callee)
                if hit:
                    return self.key(hit[0]), "EXTRACTED"
                if L == "py" and imp["style"] == "module":
                    return None, None
        go_aliases = {a for i in ff.imports for a in i["names"]} if L == "go" else set()
        if L == "go" and recv.type == "identifier" and rtxt not in go_aliases:
            pkgs = [os.path.dirname(ff.rel)] + [i["target_file"] for i in ff.imports if i["target_file"]]
            hits = [(f, d) for p in pkgs for f, d in self.defs_in(p)
                    if d["kind"] == "method_declaration" and d["name"] == callee]
            if len({self.key(h) for h in hits}) == 1:
                return self.key(hits[0]), "INFERRED"
        return None, None


def main():
    root, lang, files = sys.argv[1], sys.argv[2], sys.argv[3:]
    idx = Index(root, lang)
    out = {}
    for f in files:
        ff = idx.files[f]
        ff.extract_calls(idx)
        out[f] = {"defs": ff.defs, "imports": ff.imports, "calls": ff.calls}
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
