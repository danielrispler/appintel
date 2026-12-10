//! TLS certificate verification turned off in code: `rejectUnauthorized: false`
//! and the `NODE_TLS_REJECT_UNAUTHORIZED` environment variable set to `0`.
use crate::{Sink, ast::*, facts::is_env, graph::Graph};
use appintel_model::FactKey;
use serde_json::Map;

const VARIABLE: &str = "NODE_TLS_REJECT_UNAUTHORIZED";

fn zero(n: &N) -> bool {
    let n = unwrap(n);
    kind(n) == "Literal" && (n["value"] == "0" || n["value"].as_f64() == Some(0.0))
}

pub fn disabled(g: &Graph, f: usize, out: &mut Sink) {
    let ix = &g.files[f];
    let mut stack = vec![&ix.file.tree];
    while let Some(n) = stack.pop() {
        let setting = match kind(n) {
            "Property" if name(&n["key"]) == "rejectUnauthorized" => {
                let v = unwrap(&n["value"]);
                (kind(v) == "Literal" && v["value"] == false).then_some("rejectUnauthorized")
            }
            "AssignmentExpression" if n["operator"] == "=" => {
                let left = unwrap(&n["left"]);
                (kind(left) == "MemberExpression"
                    && prop(left) == VARIABLE
                    && is_env(g, f, &left["object"])
                    && zero(&n["right"]))
                .then_some(VARIABLE)
            }
            _ => None,
        };
        if let Some(setting) = setting {
            out.fact(
                ix,
                n,
                FactKey::TlsVerificationDisabled {
                    setting: setting.into(),
                },
                Map::new(),
            );
        }
        children(n, |c| stack.push(c));
    }
}
