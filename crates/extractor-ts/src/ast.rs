use oxc_allocator::Allocator;
use oxc_parser::Source;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use serde::Deserialize;
use serde_json::{Value as Node, json};
use std::collections::{HashMap, HashSet};

pub type N = Node;
pub fn kind(n: &N) -> &str {
    n["type"].as_str().unwrap_or("")
}
pub fn name(n: &N) -> &str {
    n["name"].as_str().or(n["value"].as_str()).unwrap_or("")
}
pub fn start(n: &N) -> usize {
    n["start"].as_u64().unwrap_or_default() as usize
}
pub fn end(n: &N) -> usize {
    n["end"].as_u64().unwrap_or_default() as usize
}
pub fn items(n: &N) -> &[N] {
    n.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn unwrap(mut n: &N) -> &N {
    loop {
        match kind(n) {
            "ChainExpression"
            | "TSNonNullExpression"
            | "TSAsExpression"
            | "TSSatisfiesExpression"
            | "TSInstantiationExpression"
            | "TSTypeAssertion"
            | "ParenthesizedExpression" => n = &n["expression"],
            "AwaitExpression" => n = &n["argument"],
            _ => return n,
        }
    }
}
pub fn prop(n: &N) -> &str {
    if n["computed"] == true && kind(&n["property"]) != "Literal" {
        ""
    } else {
        name(&n["property"])
    }
}
/// A class member's name: `#c` and `c` are different members.
pub fn member_name(id: &N, name: &str) -> String {
    if kind(id) == "PrivateIdentifier" {
        format!("#{name}")
    } else {
        name.to_owned()
    }
}
pub fn field<'a>(n: &'a N, key: &str) -> &'a N {
    items(&n["properties"])
        .iter()
        .find(|p| name(&p["key"]) == key)
        .map(|p| &p["value"])
        .unwrap_or(&N::Null)
}
pub fn directive(n: &N, value: &str) -> bool {
    items(&n["body"])
        .iter()
        .take_while(|s| s["directive"].is_string())
        .any(|s| s["directive"] == value)
}
pub fn children<'a>(n: &'a N, mut visit: impl FnMut(&'a N)) {
    if let Some(obj) = n.as_object() {
        for v in obj.values() {
            if v.get("type").is_some() {
                visit(v)
            } else {
                for x in items(v) {
                    if x.get("type").is_some() {
                        visit(x)
                    }
                }
            }
        }
    }
}

pub struct File {
    pub path: String,
    pub text: String,
    pub tree: N,
    pub bindings: HashMap<usize, usize>,
    pub sole_write: HashMap<usize, usize>,
    pub reassigned: HashSet<usize>,
    lines: Vec<usize>,
}

impl File {
    pub fn parse(path: String, text: String) -> Result<Self, String> {
        let alloc = Allocator::default();
        let parsed = Source::from_str(
            &text,
            SourceType::from_path(&path).map_err(|e| e.to_string())?,
            &alloc,
        )
        .parse();
        if !parsed.diagnostics.is_empty() || parsed.fatal_error {
            return Err(format!("{} parse diagnostics", parsed.diagnostics.len()));
        }
        let program = alloc.alloc(parsed.program);
        let sem = SemanticBuilder::new()
            .with_build_nodes(true)
            .build(program)
            .semantic;
        let scope = sem.scoping();
        let mut bindings = HashMap::new();
        let mut sole_write = HashMap::new();
        let mut reassigned = HashSet::new();
        for sym in scope.symbol_ids() {
            if scope.symbol_is_mutated(sym) {
                reassigned.insert(scope.symbol_span(sym).start as usize);
            }
            let mut writes = scope
                .get_resolved_references(sym)
                .filter(|r| r.flags().is_write());
            if let Some(write) = writes.next()
                && writes.next().is_none()
            {
                sole_write.insert(
                    scope.symbol_span(sym).start as usize,
                    sem.reference_span(write).start as usize,
                );
            }
            for reference in scope.get_resolved_references(sym) {
                bindings.insert(
                    sem.reference_span(reference).start as usize,
                    scope.symbol_span(sym).start as usize,
                );
            }
        }
        let encoded = program.to_estree_json(true, false);
        let mut de = serde_json::Deserializer::from_str(&encoded);
        de.disable_recursion_limit();
        let tree = N::deserialize(&mut de).map_err(|e| e.to_string())?;
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Ok(Self {
            path,
            text,
            tree,
            bindings,
            sole_write,
            reassigned,
            lines,
        })
    }
    pub fn span(&self, n: &N) -> N {
        let pos = |b: usize| {
            let l = self.lines.partition_point(|i| *i <= b);
            (l, 1 + self.text[self.lines[l - 1]..b].chars().count())
        };
        let (sl, sc) = pos(start(n));
        let (el, ec) = pos(end(n));
        json!({"path":self.path,"sl":sl,"sc":sc,"el":el,"ec":ec})
    }
}
