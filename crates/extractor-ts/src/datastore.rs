//! Statically declared database providers and Drizzle Kit configurations.
use crate::{
    Sink,
    ast::*,
    graph::{Graph, Origin},
};
use appintel_model::{DatastoreType, FactKey, Orm};
use serde_json::{Map, Value};

pub(crate) fn attributes(provider: &str) -> Map<String, Value> {
    let kind = match provider {
        "postgresql" | "mysql" | "sqlite" | "sqlserver" | "cockroachdb" | "singlestore"
        | "turso" | "gel" => DatastoreType::Relational,
        "mongodb" => DatastoreType::Document,
        _ => return Map::new(),
    };
    crate::attr_map([("datastore_type", kind.as_str().into())])
}

pub(crate) fn drizzle(g: &Graph, f: usize, out: &mut Sink) {
    let ix = &g.files[f];
    let filename = ix.file.path.rsplit('/').next().unwrap_or_default();
    let Some(extension) = filename.strip_prefix("drizzle.config.") else {
        return;
    };
    if !matches!(extension, "ts" | "js" | "mts" | "cts" | "mjs" | "cjs") {
        return;
    }
    let Some(export) = items(&ix.file.tree["body"])
        .iter()
        .find(|node| kind(node) == "ExportDefaultDeclaration")
    else {
        return;
    };
    let declaration = unwrap(&export["declaration"]);
    let config = match kind(declaration) {
        "ObjectExpression" => declaration,
        "CallExpression" => {
            let callee = unwrap(&declaration["callee"]);
            if ix
                .file
                .bindings
                .get(&start(callee))
                .and_then(|binding| ix.imported.get(binding))
                != Some(&("drizzle-kit", "defineConfig"))
            {
                return;
            }
            unwrap(&declaration["arguments"][0])
        }
        _ => return,
    };
    let Some(provider) = field(config, "dialect")["value"].as_str() else {
        return;
    };
    let credentials = field(config, "dbCredentials");
    let url = unwrap(field(credentials, "url"));
    let env = match g.value(f, &url["object"]) {
        Origin::Global(name) if name == "process.env" || name == "import.meta.env" => prop(url),
        Origin::Ext(package, name)
            if matches!(package.as_str(), "process" | "node:process")
                && matches!(name.as_str(), "env" | "default.env") =>
        {
            prop(url)
        }
        _ => "",
    };
    out.fact_at(
        &ix.file.path,
        &ix.file.text,
        start(config)..end(config),
        FactKey::Datasource {
            orm: Orm::Drizzle,
            name: "default".into(),
            provider: provider.into(),
            env: env.into(),
        },
        attributes(provider),
    );
}
