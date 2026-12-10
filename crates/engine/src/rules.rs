//! Opengrep taint rules for candidate flows (E1 arm O1, ported). The rules key
//! on library and framework APIs, never on identifiers of the analysed
//! repository. Sanitizers come from the shared transformation catalogue.

use serde_json::{Value, json};

/// The shared catalogue of value transformations, as E1 froze it.
const CATALOGUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../prototypes/static-analysis/methods/e1/transformations.json"
));

/// The ruleset as a JSON document, which Opengrep reads as YAML.
pub fn generate() -> Result<Value, String> {
    let sanitizers = sanitizers(CATALOGUE)?;
    let pat = |code: &str| json!({ "pattern": code });
    let focus =
        |code: &str, var: &str| json!({ "patterns": [pat(code), { "focus-metavariable": var }] });
    let validated = json!({ "patterns": [
        { "pattern-inside": "const $P = $Z.safeParse(...); ..." },
        pat("$P.data"),
    ]});
    let actions = vec![
        focus(
            "async function $FN(..., $P, ...) { 'use server'; ... }",
            "$P",
        ),
        json!({ "patterns": [
            { "pattern-inside": "'use server'; ..." },
            pat("export async function $FN(..., $P, ...) { ... }"),
            { "focus-metavariable": "$P" },
        ]}),
        json!({ "patterns": [
            { "pattern-inside": "'use server'; ..." },
            pat("export const $FN = async (..., $P, ...) => { ... }"),
            { "focus-metavariable": "$P" },
        ]}),
    ];
    let mut sources: Vec<Value> = [
        "await $R.json()",
        "$R.body",
        "$R.body.$K",
        "$R.params.$K",
        "$R.query.$K",
        "$R.nextUrl.searchParams.get(...)",
        "$R.headers.get(...)",
        "$SESSION.user.id",
        "$SESSION.user.email",
        "$CTX.session.user",
        "process.env.$K",
    ]
    .iter()
    .map(|code| pat(code))
    .collect();
    sources.push(validated.clone());
    sources.push(json!({ "patterns": [
        { "pattern-inside": "const $F = await $R.formData(); ..." },
        pat("$F.get(...)"),
    ]}));
    sources.extend([
        focus("<$TAG ... $PROP={$V} ... />", "$V"),
        focus("<input ... name=$NAME ... />", "$NAME"),
        focus(
            "({..., events: {..., async createUser($EVENT) { ... }, ...}, ...})",
            "$EVENT",
        ),
        focus("$P.mutation(async ($ARG) => { ... })", "$ARG"),
        focus("$P.query(async ($ARG) => { ... })", "$ARG"),
    ]);
    sources.extend(actions.clone());
    let rule = |kind: &str, inputs: &[Value], sinks: Vec<Value>| {
        let inputs: Vec<Value> = inputs
            .iter()
            .map(|source| {
                let mut source = source.clone();
                source["exact"] = json!(true);
                source
            })
            .collect();
        json!({
            "id": format!("o1-{kind}"),
            "mode": "taint",
            "languages": ["typescript", "javascript"],
            "severity": "INFO",
            "message": format!("Framework input reaches {kind}"),
            "options": { "taint_interfile": true },
            "pattern-sources": inputs,
            "pattern-sanitizers": sanitizers,
            "pattern-sinks": sinks,
        })
    };
    // Whole arguments can hide their nested property sinks in the engine's
    // deduplication, so properties and arguments are separate rules.
    let wire = vec![
        focus("JSON.stringify({..., $KEY: $V, ...})", "$V"),
        focus("JSON.stringify({..., $V, ...})", "$V"),
    ];
    let sdk: Vec<Value> = [
        "$LIB.customers.create",
        "$LIB.emails.send",
        "$LIB.sendMail",
        "console.log",
        "console.error",
    ]
    .iter()
    .map(|function| {
        focus(
            &format!("{function}(..., {{..., $KEY: $V, ...}}, ...)"),
            "$V",
        )
    })
    .collect();
    Ok(json!({ "rules": [
        rule("action-parameter", &sources, actions),
        rule("property", &sources, vec![
            focus("$F(..., {..., $KEY: $V, ...}, ...)", "$V"),
            focus("$F(..., {..., $V, ...}, ...)", "$V"),
        ]),
        rule("argument", &sources, vec![focus("$F(..., $ARG, ...)", "$ARG")]),
        rule("validated-wire", &[validated], wire),
        rule("sdk-field", &[pat("$USER.email")], sdk),
    ]}))
}

/// One exact sanitizer per import form of each catalogued API. The input is
/// the value argument (or the string receiver of a bounded prefix).
fn sanitizers(catalogue: &str) -> Result<Vec<Value>, String> {
    let catalogue: Value = serde_json::from_str(catalogue).map_err(|e| e.to_string())?;
    let catalogue = catalogue.as_object().ok_or("catalogue is not an object")?;
    let mut out = Vec::new();
    for (api, spec) in catalogue {
        match api.as_str() {
            "bcryptjs.hash" | "uuid.v5" | "sanitize-html.default" => {
                let (package, member) = api.split_once('.').unwrap_or((api, ""));
                let args = if spec["arity"] == json!([2]) {
                    "$VALUE, $NAMESPACE"
                } else {
                    "$VALUE, ..."
                };
                let forms: Vec<(String, String)> = if member == "default" {
                    vec![
                        (format!("import $F from \"{package}\""), "$F".into()),
                        (format!("const $F = require(\"{package}\")"), "$F".into()),
                    ]
                } else {
                    vec![
                        (
                            format!("import $LIB from \"{package}\""),
                            format!("$LIB.{member}"),
                        ),
                        (
                            format!("import * as $LIB from \"{package}\""),
                            format!("$LIB.{member}"),
                        ),
                        (
                            format!("const $LIB = require(\"{package}\")"),
                            format!("$LIB.{member}"),
                        ),
                        (
                            format!("import {{ {member} as $F }} from \"{package}\""),
                            "$F".into(),
                        ),
                        (
                            format!("import {{ {member} }} from \"{package}\""),
                            member.into(),
                        ),
                    ]
                };
                for (binding, callee) in forms {
                    // A local that shadows the import is not the library call.
                    let local = callee.split('.').next().unwrap_or(&callee);
                    let mut patterns = vec![
                        json!({ "pattern-inside": format!("{binding}; ...") }),
                        json!({ "pattern": format!("{callee}({args})") }),
                    ];
                    patterns.extend(
                        [
                            format!("{{ ...; const {local} = $OTHER; ...; }}"),
                            format!("function $FN(..., {local}, ...) {{ ... }}"),
                            format!("(..., {local}, ...) => $BODY"),
                            format!(
                                "class $CLASS {{ ... $METHOD(..., {local}, ...) {{ ... }} ... }}"
                            ),
                            format!("try {{ ... }} catch ({local}) {{ ... }}"),
                        ]
                        .map(|code| json!({ "pattern-not-inside": code })),
                    );
                    patterns.push(json!({ "focus-metavariable": "$VALUE" }));
                    out.push(json!({ "patterns": patterns, "exact": true }));
                }
            }
            "SubtleCrypto.prototype.encrypt" => {
                for base in ["globalThis.crypto.subtle", "window.crypto.subtle"] {
                    out.push(json!({ "patterns": [
                        { "pattern": format!("{base}.encrypt($ALG, $KEY, $VALUE)") },
                        { "focus-metavariable": "$VALUE" },
                    ], "exact": true }));
                }
            }
            _ if spec["guard"] == "prefix_bound" => {
                let member = api.rsplit('.').next().unwrap_or(api);
                // A statically typed string and a finite integer literal bound.
                out.push(json!({ "patterns": [
                    { "pattern": format!("$S.{member}(0, $END)") },
                    { "metavariable-type": { "metavariable": "$S", "type": "string" } },
                    { "metavariable-regex": { "metavariable": "$END", "regex": "^-?[0-9]{1,15}$" } },
                    { "focus-metavariable": "$S" },
                ], "exact": true }));
            }
            _ => return Err(format!("unimplemented catalogue entry {api}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Vec<Value> {
        generate().unwrap()["rules"].as_array().unwrap().clone()
    }

    #[test]
    fn rule_ids_are_the_five_o1_kinds_in_the_declared_grammar() {
        let ids: Vec<String> = rules()
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            ids,
            [
                "o1-action-parameter",
                "o1-property",
                "o1-argument",
                "o1-validated-wire",
                "o1-sdk-field"
            ]
        );
        for id in ids {
            assert!((1..=64).contains(&id.len()));
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            );
        }
    }

    #[test]
    fn every_rule_is_interfile_taint_over_typescript_and_javascript() {
        for rule in rules() {
            assert_eq!(rule["mode"], "taint");
            assert_eq!(rule["options"]["taint_interfile"], true);
            assert_eq!(
                rule["languages"],
                serde_json::json!(["typescript", "javascript"])
            );
        }
    }

    #[test]
    fn the_catalogue_yields_sixteen_exact_sanitizers_per_rule() {
        // bcryptjs.hash 5 import forms, uuid.v5 5, sanitize-html default 2,
        // SubtleCrypto.encrypt 2 bases, slice 1, substring 1.
        for rule in rules() {
            let sanitizers = rule["pattern-sanitizers"].as_array().unwrap();
            assert_eq!(sanitizers.len(), 16);
            assert!(sanitizers.iter().all(|s| s["exact"] == true));
        }
    }

    #[test]
    fn rules_contain_no_repository_identifiers() {
        let text = generate().unwrap().to_string();
        for name in ["codu", "seanotes", "skateshop", "chadnext", "ecommerce"] {
            assert!(!text.contains(name), "{name}");
        }
    }

    #[test]
    fn an_unimplemented_catalogue_entry_is_an_error() {
        let catalogue = r#"{"left-pad.pad": {"class": "padding"}}"#;
        assert!(sanitizers(catalogue).is_err());
    }
}
