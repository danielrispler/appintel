use serde_json::{Value, json};
use tree_sitter::{Node, Tree};
pub type N<'a> = Node<'a>;
pub fn field<'a>(n: N<'a>, k: &str) -> Option<N<'a>> {
    n.child_by_field_name(k)
}
pub fn kids(n: N) -> impl Iterator<Item = N> {
    (0..n.named_child_count()).filter_map(move |i| n.named_child(i as u32))
}
pub fn parents(n: N) -> impl Iterator<Item = N> {
    std::iter::successors(n.parent(), |p| p.parent())
}
pub fn arg(n: N, i: u32) -> Option<N> {
    kids(field(n, "arguments")?)
        .filter(|x| x.kind() != "comment")
        .nth(i as usize)
}
pub fn callee(n: N) -> Option<N> {
    field(n, "function").or_else(|| field(n, "constructor"))
}
pub fn name(n: N) -> Option<N> {
    field(n, "name").or_else(|| field(n, "key"))
}
pub fn function(n: N) -> bool {
    matches!(
        n.kind(),
        "function_declaration"
            | "generator_function_declaration"
            | "arrow_function"
            | "function_expression"
            | "method_definition"
    )
}
pub struct Source {
    pub path: String,
    pub code: String,
    pub tree: Tree,
}
impl Source {
    pub fn t(&self, n: N) -> &str {
        &self.code[n.byte_range()]
    }
    pub fn lit(&self, n: N) -> Option<&str> {
        matches!(n.kind(), "string" | "template_string")
            .then(|| self.t(n))
            .and_then(|s| s.get(1..s.len().checked_sub(1)?))
    }
    pub fn span(&self, n: N) -> Value {
        let col =
            |offset: usize, bytes: usize| self.code[offset - bytes..offset].chars().count() + 1;
        let a = n.start_position();
        let b = n.end_position();
        json!({"path":self.path,"sl":a.row+1,"sc":col(n.start_byte(),a.column),"el":b.row+1,"ec":col(n.end_byte(),b.column)})
    }
    pub fn path_parts<'a>(&'a self, n: N) -> Vec<&'a str> {
        match n.kind() {
            "identifier" | "this" | "property_identifier" | "shorthand_property_identifier" => {
                vec![self.t(n)]
            }
            "member_expression" => {
                let mut v = self.path_parts(field(n, "object").unwrap());
                if !v.is_empty() {
                    v.push(self.t(field(n, "property").unwrap()));
                }
                v
            }
            "non_null_expression"
            | "parenthesized_expression"
            | "as_expression"
            | "await_expression" => n
                .named_child(0)
                .map(|x| self.path_parts(x))
                .unwrap_or_default(),
            _ => vec![],
        }
    }
    pub fn prop<'a>(&self, n: N<'a>, k: &str) -> Option<N<'a>> {
        kids(n).find_map(|p| {
            (p.kind() == "pair" && self.t(field(p, "key")?).trim_matches(['\'', '"']) == k)
                .then(|| field(p, "value"))
                .flatten()
        })
    }
    pub fn directive(&self, n: N, s: &str) -> bool {
        kids(n)
            .filter(|x| x.kind() != "comment")
            .map_while(|x| {
                if x.kind() == "expression_statement" {
                    self.lit(x.named_child(0)?)
                } else {
                    None
                }
            })
            .any(|v| v == s)
    }
    pub fn chain<'a>(&self, mut n: N<'a>) -> Vec<(String, N<'a>)> {
        let mut ops = vec![];
        while let Some(c) = callee(n) {
            if c.kind() == "member_expression" {
                ops.push((self.t(field(c, "property").unwrap()).to_owned(), n));
                n = field(c, "object").unwrap();
            } else {
                ops.push((self.t(c).to_owned(), n));
                break;
            }
        }
        ops
    }
    pub fn qualified(&self, n: N, leaf: &str) -> String {
        let mut parts = vec![leaf];
        for p in parents(n) {
            if (matches!(
                p.kind(),
                "variable_declarator" | "pair" | "public_field_definition"
            ) || matches!(
                p.kind(),
                "function_declaration"
                    | "generator_function_declaration"
                    | "method_definition"
                    | "class_declaration"
                    | "internal_module"
            )) && let Some(k) = name(p).filter(|x| {
                matches!(
                    x.kind(),
                    "identifier" | "type_identifier" | "property_identifier"
                )
            }) {
                parts.push(self.t(k));
            }
        }
        parts.reverse();
        parts.join(".")
    }
}
