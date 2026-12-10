//! Retention mechanisms (`extractors-and-language-coverage.md` section 3):
//! scheduled jobs (`vercel.json` crons, `node-cron`, `cron`) and Redis expiry
//! arguments (`EX` on `set`, and `expire`) from ioredis and node-redis.
use crate::{
    Sink,
    ast::*,
    graph::{Graph, Origin},
    index::is_fn,
};
use appintel_model::{FactKey, KeyField, Scheduler};
use serde_json::{Map, Value};

/// The text of a string literal or an interpolation-free template.
fn text(n: &N) -> Option<String> {
    let n = unwrap(n);
    match kind(n) {
        "Literal" => n["value"].as_str().map(str::to_owned),
        "TemplateLiteral" if items(&n["expressions"]).is_empty() => {
            n["quasis"][0]["value"]["cooked"]
                .as_str()
                .map(str::to_owned)
        }
        _ => None,
    }
}

fn field_or_unresolved(value: Option<String>) -> KeyField {
    value
        .filter(|v| !v.is_empty())
        .map_or_else(KeyField::unresolved, Into::into)
}

/// The end offset of the JSON object or array that starts at `at`.
fn json_close(text: &str, at: usize) -> Option<usize> {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for (i, c) in text[at..].char_indices() {
        match (in_string, c) {
            (true, _) if escaped => escaped = false,
            (true, '\\') => escaped = true,
            (true, '"') => in_string = false,
            (true, _) => {}
            (false, '"') => in_string = true,
            (false, '{' | '[') => depth += 1,
            (false, '}' | ']') => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The `crons` entries of a `vercel.json`, each located at its object: the
/// schedule as written and the route path it requests.
pub(crate) fn vercel(path: &str, source: &str, out: &mut Sink) {
    let Ok(Value::Object(config)) = serde_json::from_str::<Value>(source) else {
        return;
    };
    let Some(Value::Array(crons)) = config.get("crons") else {
        return;
    };
    // `crons` is a top-level key, so its array is the first one after it.
    let Some(array) = source
        .find("\"crons\"")
        .and_then(|key| source[key..].find('[').map(|i| key + i))
    else {
        return;
    };
    let mut from = array + 1;
    for cron in crons {
        let Some(open) = source[from..].find('{').map(|i| from + i) else {
            return;
        };
        let Some(close) = json_close(source, open) else {
            return;
        };
        from = close;
        let string = |name| cron.get(name).and_then(Value::as_str).map(str::to_owned);
        out.fact_at(
            path,
            source,
            open..close,
            FactKey::Schedule {
                scheduler: Scheduler::VercelCron,
                expression: field_or_unresolved(string("schedule")),
                target: field_or_unresolved(string("path")),
            },
            Map::new(),
        );
    }
}

/// The handler a schedule runs: a function written in place is its own
/// target, a named one is its call-edge target.
fn handler(g: &Graph, f: usize, n: &N) -> KeyField {
    let n = unwrap(n);
    if n.is_null() {
        return KeyField::unresolved();
    }
    if is_fn(n) {
        return g.files[f]
            .function_at(n)
            .map_or_else(KeyField::unresolved, |site| {
                format!("repo:{}#{}", site.file.path, site.symbol).into()
            });
    }
    g.edge(f, n).map_or_else(KeyField::unresolved, Into::into)
}

fn seconds(n: &N) -> KeyField {
    let n = unwrap(n);
    match n["value"].as_u64() {
        Some(seconds) if kind(n) == "Literal" => seconds.to_string().into(),
        _ => KeyField::unresolved(),
    }
}

/// The `EX` argument of a `set`: ioredis passes `"EX", n` after the value,
/// node-redis an options object `{ EX: n }`. A `set` without one sets none.
fn set_expiry(args: &[N]) -> Option<KeyField> {
    for (i, arg) in args.iter().enumerate().skip(2) {
        let arg = unwrap(arg);
        if kind(arg) == "ObjectExpression" {
            let ex = field(arg, "EX");
            return (!ex.is_null()).then(|| seconds(ex));
        }
        if text(arg).is_some_and(|s| s.eq_ignore_ascii_case("EX")) {
            return Some(args.get(i + 1).map_or_else(KeyField::unresolved, seconds));
        }
    }
    None
}

pub fn call<'a>(g: &Graph<'a>, f: usize, c: &'a N, out: &mut Sink) {
    let ix = &g.files[f];
    match g.value(f, &c["callee"]) {
        Origin::Ext(pkg, name) => {
            let name = name.strip_prefix("default.").unwrap_or(&name);
            let (scheduler, options) = match (pkg.as_str(), name, kind(c)) {
                ("node-cron", "schedule", "CallExpression") => (Scheduler::NodeCron, false),
                ("cron", "CronJob", "NewExpression") => (Scheduler::Cron, false),
                ("cron", "CronJob.from", "CallExpression") => (Scheduler::Cron, true),
                _ => return,
            };
            let first = unwrap(&c["arguments"][0]);
            let (expression, tick) = if options && kind(first) == "ObjectExpression" {
                (field(first, "cronTime"), field(first, "onTick"))
            } else {
                (first, &c["arguments"][1])
            };
            out.fact(
                ix,
                c,
                FactKey::Schedule {
                    scheduler,
                    expression: field_or_unresolved(text(expression)),
                    target: handler(g, f, tick),
                },
                Map::new(),
            );
        }
        Origin::Product {
            pkg,
            factory,
            member,
            ..
        } if kind(c) == "CallExpression" => {
            let client = match pkg.as_str() {
                "ioredis" => matches!(factory.as_str(), "default" | "Redis" | "Cluster"),
                "redis" | "@redis/client" => factory == "createClient",
                _ => false,
            };
            let args = items(&c["arguments"]);
            let expiry = match member.as_str() {
                "expire" => args.get(1).map(seconds),
                "set" => set_expiry(args),
                _ => None,
            };
            if let (true, Some(seconds)) = (client, expiry) {
                out.fact(
                    ix,
                    c,
                    FactKey::ExpirySetting {
                        package: pkg.into(),
                        operation: member.into(),
                        seconds,
                    },
                    Map::new(),
                );
            }
        }
        _ => {}
    }
}
