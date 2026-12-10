//! The pack's build-time check, shared by `build.rs` and the tests: each
//! requirement file is parsed as YAML, validated against the requirement
//! JSON Schema and linted (`verification.md` section 3.3). It reads only
//! its arguments.

use appintel_model::{Expr, lint};
use saphyr::{LoadableYamlNode, Scalar, Yaml};
use serde_json::{Map, Number, Value};
use std::collections::BTreeSet;

const SCHEMA_URL: &str = "urn:appintel:pack:requirement";

/// The requirements of `files` (name, YAML text) as JSON, in the given
/// order, or every problem found, each prefixed with its file's name.
pub fn check(schema: &str, files: &[(String, String)]) -> Result<Vec<Value>, Vec<String>> {
    let schema: Value =
        serde_json::from_str(schema).map_err(|e| vec![format!("requirement schema: {e}")])?;
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    let invalid = |e: boon::CompileError| vec![format!("requirement schema: {e}")];
    compiler.add_resource(SCHEMA_URL, schema).map_err(invalid)?;
    let index = compiler
        .compile(SCHEMA_URL, &mut schemas)
        .map_err(invalid)?;
    let mut errors = Vec::new();
    let mut requirements = Vec::new();
    let mut ids = BTreeSet::new();
    for (name, text) in files {
        let value = match yaml_document(text) {
            Ok(value) => value,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        if let Err(e) = schemas.validate(&value, index) {
            errors.push(format!("{name}: {e:#}"));
            continue;
        }
        errors.extend(
            lint_facets(&value)
                .into_iter()
                .map(|e| format!("{name}: {e}")),
        );
        let id = value["id"].as_str().unwrap_or_default().to_owned();
        if !ids.insert(id.clone()) {
            errors.push(format!("{name}: requirement id `{id}` is used twice"));
        }
        requirements.push(value);
    }
    if errors.is_empty() {
        Ok(requirements)
    } else {
        Err(errors)
    }
}

/// Lint each facet tree, reading each check's declared neutral capability.
/// The value has passed the schema.
fn lint_facets(requirement: &Value) -> Vec<String> {
    let checks = &requirement["checks"];
    let mut errors = Vec::new();
    for (facet, tree) in requirement["facets"].as_object().into_iter().flatten() {
        match expression(tree, checks) {
            Ok(expr) => errors.extend(
                lint(&expr)
                    .into_iter()
                    .map(|e| format!("{facet} facet: {}", e.message)),
            ),
            Err(e) => errors.push(format!("{facet} facet: {e}")),
        }
    }
    errors
}

fn expression(tree: &Value, checks: &Value) -> Result<Expr, String> {
    let (operator, operand) = tree
        .as_object()
        .and_then(|o| o.iter().next())
        .ok_or("an expression is an object with one operator")?;
    let children = |operand: &Value| -> Result<Vec<Expr>, String> {
        operand
            .as_array()
            .into_iter()
            .flatten()
            .map(|child| expression(child, checks))
            .collect()
    };
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    Ok(match operator.as_str() {
        "check" => {
            let name = text(operand);
            let declared = checks
                .get(&name)
                .ok_or_else(|| format!("check `{name}` is not declared"))?;
            Expr::Check {
                neutral_capable: declared["neutral_capable"].as_bool() == Some(true),
                name,
            }
        }
        "all_of" => Expr::AllOf(children(operand)?),
        "any_of" => Expr::AnyOf(children(operand)?),
        "when" => Expr::When {
            condition: text(&operand["condition"]),
            body: Box::new(expression(&operand["body"], checks)?),
        },
        "unless" => Expr::Unless {
            exception: text(&operand["exception"]),
            body: Box::new(expression(&operand["body"], checks)?),
        },
        other => return Err(format!("unknown operator `{other}`")),
    })
}

/// One YAML document as JSON. Tags, aliases and non-string keys are refused.
fn yaml_document(text: &str) -> Result<Value, String> {
    let documents = Yaml::load_from_str(text).map_err(|e| e.to_string())?;
    match documents.as_slice() {
        [document] => json(document),
        _ => Err("expected exactly one YAML document".into()),
    }
}

fn json(node: &Yaml) -> Result<Value, String> {
    Ok(match node {
        Yaml::Value(Scalar::Null) => Value::Null,
        Yaml::Value(Scalar::Boolean(b)) => Value::Bool(*b),
        Yaml::Value(Scalar::Integer(i)) => Value::from(*i),
        Yaml::Value(Scalar::FloatingPoint(f)) => Number::from_f64(f.into_inner())
            .map(Value::Number)
            .ok_or("a non-finite number")?,
        Yaml::Value(Scalar::String(s)) => Value::String(s.to_string()),
        Yaml::Sequence(items) => Value::Array(items.iter().map(json).collect::<Result<_, _>>()?),
        Yaml::Mapping(entries) => {
            let mut object = Map::new();
            for (key, value) in entries {
                let Yaml::Value(Scalar::String(key)) = key else {
                    return Err("a mapping key is not a string".into());
                };
                object.insert(key.to_string(), json(value)?);
            }
            Value::Object(object)
        }
        _ => return Err("tags, aliases and invalid values are not allowed".into()),
    })
}
