use crate::{
    Sink,
    ast::*,
    graph::{Graph, Origin, U, is_drizzle},
    index::{Index, binding_ids, is_fn, name_literal},
};
use appintel_model::{FactKey, Orm, OrmOperation};
use serde_json::Map;
use std::{collections::BTreeSet, ops::Range};

fn table_factory(pkg: &str, factory: &str) -> bool {
    pkg.starts_with("drizzle-orm/")
        && matches!(
            factory,
            "pgTable" | "mysqlTable" | "sqliteTable" | "singlestoreTable"
        )
}

/// A field's path: `$.email`, or `$["first-name"]` when the name is not an identifier.
fn field_path(column: &str) -> String {
    let mut chars = column.chars();
    if chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        format!("$.{column}")
    } else {
        format!("$[{}]", serde_json::Value::String(column.into()))
    }
}

/// The container a table call names: its table name, after `<schema>.` in a
/// `pgSchema(...).table(...)` call, since two schemas can hold tables of one
/// name. `None` when a name is not static.
fn table_name(g: &Graph, f: usize, call: &N) -> Option<String> {
    let literal = |call: &N| {
        let name = name_literal(unwrap(&call["arguments"][0]));
        (!name.is_empty()).then(|| name.to_owned())
    };
    let table = literal(call)?;
    let Origin::Product { file, site, .. } = g.value(f, &call["callee"]) else {
        return Some(table);
    };
    Some(format!(
        "{}.{table}",
        literal(g.files[file].call_at(site)?)?
    ))
}

/// Emit the statically named properties of a Drizzle table's column object.
pub(crate) fn table_fields(g: &Graph, f: usize, call: &N, out: &mut Sink) {
    let Origin::Product {
        pkg,
        factory,
        member,
        site,
        ..
    } = g.value(f, call)
    else {
        return;
    };
    if site != call as *const N as usize || !member.is_empty() || !table_factory(&pkg, &factory) {
        return;
    }
    let Some(container) = table_name(g, f, call) else {
        return;
    };
    let mut columns = unwrap(&call["arguments"][1]);
    if is_fn(columns) {
        let body = &columns["body"];
        columns = match items(&body["body"]) {
            [ret] if kind(ret) == "ReturnStatement" => unwrap(&ret["argument"]),
            _ => unwrap(body),
        };
    }
    if kind(columns) != "ObjectExpression" {
        return;
    }
    for property in items(&columns["properties"]) {
        if kind(property) != "Property" || property["kind"] != "init" || property["method"] == true
        {
            continue;
        }
        let key = &property["key"];
        let column = match kind(key) {
            "Identifier" if property["computed"] != true => name(key).to_owned(),
            "Literal" if key["value"].is_number() => key["value"].to_string(),
            "Literal" => name_literal(key).to_owned(),
            _ => continue,
        };
        if column.is_empty() {
            continue;
        }
        let path = field_path(&column);
        // A column belongs to the table, not to a column callback.
        let file = g.files[f].file;
        out.fact_at(
            &file.path,
            &file.text,
            start(key)..end(key),
            FactKey::DataField {
                orm: Orm::Drizzle,
                container: container.as_str().into(),
                path: path.clone().into(),
            },
            Map::new(),
        );
        if let Some((references, setting)) = cascade(g, f, &property["value"]) {
            out.fact_at(
                &file.path,
                &file.text,
                setting,
                FactKey::CascadeRelation {
                    orm: Orm::Drizzle,
                    container: container.as_str().into(),
                    field: path.into(),
                    references: references.into(),
                },
                Map::new(),
            );
        }
    }
}

/// A column builder's `.references(() => table.id, { onDelete: "cascade" })`:
/// the referenced table's name (`unresolved` when it is not a table in sight)
/// and the byte range of the `onDelete` setting.
fn cascade(g: &Graph, f: usize, builder: &N) -> Option<(String, Range<usize>)> {
    let mut call = unwrap(builder);
    while kind(call) == "CallExpression" {
        let callee = unwrap(&call["callee"]);
        if kind(callee) == "MemberExpression" && prop(callee) == "references" {
            let setting = items(&unwrap(&call["arguments"][1])["properties"])
                .iter()
                .find(|p| name(&p["key"]) == "onDelete")?;
            if name_literal(&setting["value"]) != "cascade" {
                return None;
            }
            let target = unwrap(&call["arguments"][0]);
            let body = &target["body"];
            let column = match kind(body) {
                "BlockStatement" => match items(&body["body"]) {
                    [ret] if kind(ret) == "ReturnStatement" => unwrap(&ret["argument"]),
                    _ => &N::Null,
                },
                _ => unwrap(body),
            };
            let table = instance(g, f, unwrap(&column["object"])).unwrap_or(U.into());
            return Some((table, start(setting)..end(setting)));
        }
        call = unwrap(&callee["object"]);
    }
    None
}

fn instance(g: &Graph, f: usize, n: &N) -> Option<String> {
    let Origin::Product {
        pkg,
        factory,
        file,
        site,
        member,
    } = g.value(f, n)
    else {
        return None;
    };
    if !member.is_empty() {
        return None;
    }
    if table_factory(&pkg, &factory) {
        let c = g.files[file].call_at(site)?;
        return Some(table_name(g, file, c).unwrap_or(U.into()));
    }
    None
}
fn relational_table(g: &Graph, recv: &Origin, key: &str) -> Option<String> {
    let Origin::Product {
        pkg,
        factory,
        file,
        site,
        ..
    } = recv
    else {
        return None;
    };
    if !pkg.starts_with("drizzle-orm/") || factory != "drizzle" {
        return None;
    }
    let call = g.files[*file].call_at(*site)?;
    let schema = items(&call["arguments"])
        .iter()
        .map(|a| field(a, "schema"))
        .find(|s| !s.is_null())?;
    if kind(schema) == "ObjectExpression" {
        return instance(g, *file, field(schema, key));
    }
    match g.value(*file, schema) {
        Origin::Space(i) => {
            let (f, b) = g.export_def(i, key)?;
            instance(g, f, g.files[f].defs[&b].value)
        }
        Origin::Def(i, b) => instance(g, i, field(g.files[i].defs[&b].value, key)),
        _ => None,
    }
}
fn chain<'a>(ix: &Index<'a>, mut n: &'a N) -> Vec<(&'a str, &'a N)> {
    let mut xs = vec![];
    while let Some(m) = ix.parent(n) {
        if kind(m) != "MemberExpression" || !std::ptr::eq(n, &m["object"]) {
            break;
        }
        let Some(c) = ix.parent(m) else { break };
        if kind(c) != "CallExpression" || !std::ptr::eq(m, &c["callee"]) {
            break;
        }
        xs.push((prop(m), &c["arguments"][0]));
        n = c;
    }
    xs
}
/// The outermost call of the method chain that `n` starts, as in
/// `db.insert(t).values(v).returning()` for `db.insert(t)`. The chain ends
/// before `.then`, `.catch` and `.finally`: their callbacks do not receive
/// the call's data.
pub fn outer_call<'a>(ix: &Index<'a>, mut n: &'a N) -> &'a N {
    while let Some(m) = ix.parent(n)
        && kind(m) == "MemberExpression"
        && std::ptr::eq(n, &m["object"])
        && !matches!(prop(m), "then" | "catch" | "finally")
        && let Some(c) = ix.parent(m)
        && kind(c) == "CallExpression"
        && std::ptr::eq(m, &c["callee"])
    {
        n = c;
    }
    n
}
/// The ranges inside `call` that are not part of its extent: each outermost
/// function expression passed to it, such as a Drizzle
/// `where: (u, { eq }) => eq(u.id, x)` callback, minus the arguments of the
/// operator calls in it. An operator is called through the callback's own
/// parameters (`eq` above, or `ops.eq` for `(u, ops) =>`), or imported from
/// `drizzle-orm`, as its `sql` tag is; its arguments are sent to the database
/// as query parameters. A value that reaches only other code in the callback
/// does not reach the call.
pub fn excludes(g: &Graph, f: usize, call: &N) -> Vec<Range<usize>> {
    fn callbacks<'a>(n: &'a N, out: &mut Vec<&'a N>) {
        if is_fn(n) {
            out.push(n);
        } else {
            children(n, |c| callbacks(c, out));
        }
    }
    fn operands(g: &Graph, f: usize, params: &[usize], n: &N, out: &mut Vec<Range<usize>>) {
        let operator = |callee: &N| {
            let callee = unwrap(callee);
            let local = match kind(callee) {
                "Identifier" => callee,
                "MemberExpression" => unwrap(&callee["object"]),
                _ => return false,
            };
            let file = g.files[f].file;
            file.bindings
                .get(&start(local))
                .is_some_and(|b| params.contains(b))
                || matches!(g.value(f, callee), Origin::Ext(pkg, _) if pkg == "drizzle-orm")
        };
        match kind(n) {
            "CallExpression" if operator(&n["callee"]) => {
                if let [first, .., last] | [first @ last] = items(&n["arguments"]) {
                    out.push(start(first)..end(last));
                }
            }
            "TaggedTemplateExpression" if operator(&n["tag"]) => {
                out.push(start(&n["quasi"])..end(&n["quasi"]));
            }
            _ => children(n, |c| operands(g, f, params, c, out)),
        }
    }
    let mut functions = vec![];
    callbacks(call, &mut functions);
    let mut out = vec![];
    for function in functions {
        let mut ids = vec![];
        for param in items(&function["params"]) {
            binding_ids(param, &mut ids);
        }
        let params: Vec<usize> = ids.iter().map(|id| start(id)).collect();
        let mut kept = vec![];
        operands(g, f, &params, &function["body"], &mut kept);
        kept.sort_by_key(|r| r.start);
        let mut at = start(function);
        for range in kept {
            if at < range.start {
                out.push(at..range.start);
            }
            at = at.max(range.end);
        }
        if at < end(function) {
            out.push(at..end(function));
        }
    }
    out.sort_by_key(|r| r.start);
    out
}
fn prisma_op(s: &str) -> Option<OrmOperation> {
    Some(match s {
        "findUnique" | "findUniqueOrThrow" | "findFirst" | "findFirstOrThrow" | "findMany"
        | "count" | "aggregate" | "groupBy" => OrmOperation::Read,
        "create" | "createMany" | "createManyAndReturn" => OrmOperation::Create,
        "update" | "updateMany" | "updateManyAndReturn" => OrmOperation::Update,
        "delete" | "deleteMany" => OrmOperation::Delete,
        "upsert" => OrmOperation::Upsert,
        "$queryRaw" | "$executeRaw" | "$queryRawUnsafe" | "$executeRawUnsafe"
        | "$queryRawTyped" | "$runCommandRaw" => OrmOperation::Raw,
        _ => return None,
    })
}
/// Whether a Prisma write may delete related records through its payload, as
/// `update({ data: { users: { deleteMany: {} } } })` does: a `delete` or
/// `deleteMany` is in sight, or the payload is not written out in the call.
/// The `...Many` writes take no relations, and a call with two arguments is
/// not Prisma's.
// shortcut: the related model is not read, and a variable given as one field's
// value is not followed; #200 reads both from the schema.
fn may_delete_related(method: &str, args: &N) -> bool {
    fn hides_delete(n: &N) -> bool {
        let here = match kind(n) {
            "ObjectExpression" => items(&n["properties"]).iter().any(|p| {
                let key = &p["key"];
                kind(p) != "Property"
                    || (p["computed"] == true && name_literal(key).is_empty())
                    || [name(key), name_literal(key)]
                        .iter()
                        .any(|k| matches!(*k, "delete" | "deleteMany"))
            }),
            _ => false,
        };
        let mut found = here;
        children(n, |c| found = found || hides_delete(c));
        found
    }
    let payload = match method {
        "update" => "data",
        "upsert" => "update",
        _ => return false,
    };
    let [args] = items(args) else {
        return false;
    };
    let args = unwrap(args);
    if kind(args) != "ObjectExpression"
        || items(&args["properties"])
            .iter()
            .any(|p| kind(p) != "Property" || p["computed"] == true)
    {
        return true;
    }
    let payload = unwrap(field(args, payload));
    !payload.is_null() && (kind(payload) != "ObjectExpression" || hides_delete(payload))
}

/// The fields a Prisma where clause names, or `None` when some part of it
/// is not static. A call without a `where` names none.
fn prisma_where(args: &N) -> Option<BTreeSet<String>> {
    fn collect(clause: &N, out: &mut BTreeSet<String>) -> Option<()> {
        let clause = unwrap(clause);
        match kind(clause) {
            "ArrayExpression" => items(&clause["elements"])
                .iter()
                .try_for_each(|c| collect(c, out)),
            "ObjectExpression" => {
                for property in items(&clause["properties"]) {
                    if kind(property) != "Property" || property["computed"] == true {
                        return None;
                    }
                    let key = name(&property["key"]);
                    if matches!(key, "AND" | "OR" | "NOT") {
                        collect(&property["value"], out)?;
                    } else {
                        out.insert(field_path(key));
                    }
                }
                Some(())
            }
            _ => None,
        }
    }
    let args = unwrap(args);
    let mut out = BTreeSet::new();
    match kind(args) {
        "" => {}
        "ObjectExpression" => {
            let clause = field(args, "where");
            if !clause.is_null() {
                collect(clause, &mut out)?;
            }
        }
        _ => return None,
    }
    Some(out)
}

/// The fields a Drizzle `.where(...)` argument compares, through the
/// `drizzle-orm` operators, or `None` when some part of it is not one.
fn drizzle_where(g: &Graph, f: usize, clause: &N, out: &mut BTreeSet<String>) -> Option<()> {
    let clause = unwrap(clause);
    if kind(clause) != "CallExpression" {
        return None;
    }
    let Origin::Ext(pkg, operator) = g.value(f, &clause["callee"]) else {
        return None;
    };
    if pkg != "drizzle-orm" {
        return None;
    }
    let args = items(&clause["arguments"]);
    match operator.as_str() {
        "and" | "or" | "not" => args.iter().try_for_each(|a| drizzle_where(g, f, a, out)),
        "eq" | "ne" | "gt" | "gte" | "lt" | "lte" | "like" | "notLike" | "ilike" | "notIlike"
        | "inArray" | "notInArray" | "isNull" | "isNotNull" | "between" | "notBetween" => {
            let column = unwrap(args.first()?);
            if kind(column) != "MemberExpression" || column["computed"] == true {
                return None;
            }
            out.insert(field_path(prop(column)));
            Some(())
        }
        _ => None,
    }
}

/// The SQL driver packages whose queries are recorded.
fn is_driver(pkg: &str) -> bool {
    matches!(
        pkg,
        "pg" | "mysql2" | "mysql2/promise" | "postgres" | "@neondatabase/serverless"
    )
}

/// Whether `c` sends SQL through a driver's client. A receiver that is not
/// resolved counts when the file it comes from imports a driver: a client is
/// often cached, assigned later or passed to a callback. Constructing a client
/// and handing it to an adapter send nothing.
fn driver_query(g: &Graph, f: usize, c: &N, callee: &N) -> bool {
    let callee = unwrap(callee);
    let client = |n: &N| match g.value(f, n) {
        Origin::Product { pkg, member, .. } => {
            is_driver(&pkg) || (is_drizzle(&pkg) && member.starts_with("$client"))
        }
        Origin::Unknown | Origin::Global(_) => g.comes_from(f, n, is_driver),
        _ => false,
    };
    if kind(c) == "TaggedTemplateExpression" {
        return !matches!(g.value(f, callee), Origin::Global(_)) && client(callee);
    }
    match g.value(f, callee) {
        // Neon's client is also called with the SQL text.
        Origin::Product {
            factory, member, ..
        } if factory == "neon" && member.is_empty() => true,
        _ => {
            matches!(prop(callee), "query" | "execute" | "unsafe" | "file")
                && client(&callee["object"])
        }
    }
}

/// The table one plain SQL statement names: with no schema, and the
/// only known table of that name in any schema. Otherwise `None`, since the
/// statement may reach another table.
fn statement_table(quasi: &N, tables: &BTreeSet<String>) -> Option<String> {
    let text = items(&quasi["quasis"])
        .iter()
        .map(|q| q["value"]["cooked"].as_str())
        .collect::<Option<Vec<_>>>()?
        .join("?");
    let text = text.trim_end().trim_end_matches(';');
    if text.contains(';') {
        return None;
    }
    let re = regex::Regex::new(
        r#"(?is)^\s*(?:insert\s+into|update|delete\s+from|select\s+.+?\s+from)\s+(?:"(\w+)"|(\w+))(?:\s|\(|$)"#,
    )
    .unwrap();
    let found = re.captures(text)?;
    let name = found.get(1).or(found.get(2))?.as_str();
    let mut named = (tables.iter())
        .filter(|table| (table.rsplit('.').next()).is_some_and(|t| t.eq_ignore_ascii_case(name)));
    (named.next()? == name && named.next().is_none()).then(|| name.to_owned())
}

/// The names of the Drizzle tables in the repository.
pub fn tables(g: &Graph) -> BTreeSet<String> {
    (g.files.iter().enumerate())
        .flat_map(|(f, ix)| ix.calls.iter().filter_map(move |call| instance(g, f, call)))
        .collect()
}

/// `tables` are the Drizzle tables' names; `None` when the repository does not
/// import Drizzle.
pub fn site(
    g: &Graph,
    f: usize,
    c: &N,
    models: &BTreeSet<String>,
    tables: Option<&BTreeSet<String>>,
    out: &mut Sink,
) {
    let drizzle = tables.is_some();
    let ix = &g.files[f];
    let callee = if kind(c) == "TaggedTemplateExpression" {
        &c["tag"]
    } else {
        &c["callee"]
    };
    let method = prop(callee);
    let receiver = &callee["object"];
    let mut result = None;
    let recv = g.value(f, receiver);
    let uses_drizzle = |arg: &N| {
        g.imports_drizzle(f)
            || g.comes_from(f, receiver, is_drizzle)
            || g.comes_from(f, arg, is_drizzle)
    };
    let is_db = matches!(&recv,Origin::Product{pkg,factory,..} if pkg.starts_with("drizzle-orm/") && factory=="drizzle");
    // Through a known client the model and method come from the value called,
    // so an alias of a delegate or of its method keeps them.
    let target = g.value(f, callee);
    let member = target.prisma_member();
    let (delegate, prisma_method) = match member {
        Some(member) => member.rsplit_once('.').unwrap_or(("", member)),
        None => (prop(unwrap(receiver)), method),
    };
    if let Some(op) = prisma_op(prisma_method) {
        let model = models.iter().find(|m| {
            m.chars()
                .next()
                .map(|c| c.to_lowercase().collect::<String>() + &m[c.len_utf8()..])
                .as_deref()
                == Some(delegate)
        });
        if member.is_some() {
            result = Some((Orm::Prisma, model.cloned().unwrap_or(U.into()), op));
        } else if op == OrmOperation::Raw {
            // Only Prisma has these names.
            result = Some((Orm::Unresolved, U.into(), op));
        } else if !matches!(
            recv,
            Origin::Def(..) | Origin::Space(_) | Origin::Collection
        ) && (model.is_some()
            || (matches!(op, OrmOperation::Update | OrmOperation::Delete)
                && !models.is_empty()
                && (method.contains("Many")
                    || !field(unwrap(&c["arguments"][0]), "where").is_null())))
        {
            result = Some((Orm::Unresolved, model.cloned().unwrap_or(U.into()), op));
        }
    }
    if result.is_none()
        && !matches!(recv, Origin::Collection)
        && matches!(
            method,
            "select" | "selectDistinct" | "selectDistinctOn" | "insert" | "update" | "delete"
        )
    {
        let suffix = chain(ix, c);
        let (arg, op) = match method {
            "insert" => (
                &c["arguments"][0],
                if suffix
                    .iter()
                    .any(|(m, _)| matches!(*m, "onConflictDoUpdate" | "onDuplicateKeyUpdate"))
                {
                    OrmOperation::Upsert
                } else {
                    OrmOperation::Create
                },
            ),
            "update" => (&c["arguments"][0], OrmOperation::Update),
            "delete" => (&c["arguments"][0], OrmOperation::Delete),
            _ => (
                suffix
                    .iter()
                    .find(|(n, _)| *n == "from")
                    .map(|(_, a)| *a)
                    .unwrap_or(&N::Null),
                OrmOperation::Read,
            ),
        };
        if let Some(table) = instance(g, f, arg) {
            result = Some((Orm::Drizzle, table, op))
        } else if is_db
            || (drizzle
                && suffix
                    .iter()
                    .any(|(n, _)| matches!(*n, "from" | "values" | "set")))
        {
            result = Some((Orm::Drizzle, U.into(), op))
        } else if matches!(op, OrmOperation::Delete | OrmOperation::Update)
            && match &recv {
                Origin::Unknown | Origin::Global(_) => true,
                // A wrapper such as `withReplicas(db)`.
                Origin::Product { pkg, .. } if is_drizzle(pkg) => true,
                // Many packages have a `delete` (axios), so the table must come
                // from a package too, or the call read as a Drizzle chain.
                Origin::Ext(..) | Origin::Product { .. } => {
                    matches!(g.value(f, arg), Origin::Ext(..) | Origin::Product { .. })
                        || suffix.iter().any(|(m, _)| *m == "where")
                }
                _ => false,
            }
            && !matches!(
                kind(unwrap(arg)),
                "" | "Literal" | "TemplateLiteral" | "BinaryExpression" | "ObjectExpression"
            )
            && uses_drizzle(arg)
        {
            result = Some((Orm::Unresolved, U.into(), op))
        }
    }
    if matches!(method, "findFirst" | "findMany") && prop(&receiver["object"]) == "query" && drizzle
    {
        let table = relational_table(g, &recv, prop(receiver)).unwrap_or(U.into());
        result = Some((Orm::Drizzle, table, OrmOperation::Read));
    }
    // `run`, `all`, `get` and `values` are the SQLite client's.
    if matches!(method, "execute" | "run" | "all" | "get" | "values") {
        let arg = unwrap(&c["arguments"][0]);
        let sql = match g.value(f, &arg["tag"]) {
            Origin::Unknown => g.value(f, arg),
            tag => tag,
        };
        let is_sql = matches!(&sql, Origin::Ext(pkg, name) | Origin::Product { pkg, factory: name, .. }
            if pkg == "drizzle-orm" && (name == "sql" || name.starts_with("sql.")));
        let on_db = is_db && matches!(&recv, Origin::Product { member, .. } if member.is_empty());
        if is_sql || on_db {
            let table = tables
                .and_then(|tables| statement_table(&arg["quasi"], tables))
                .unwrap_or(U.into());
            result = Some((Orm::Drizzle, table, OrmOperation::Raw));
        } else if method == "execute"
            && matches!(recv, Origin::Unknown | Origin::Global(_))
            && !matches!(kind(arg), "" | "ObjectExpression")
            && uses_drizzle(arg)
        {
            result = Some((Orm::Unresolved, U.into(), OrmOperation::Raw));
        }
    }
    if result.is_none() && driver_query(g, f, c, callee) {
        result = Some((Orm::Unresolved, U.into(), OrmOperation::Raw));
    }
    if let Some((orm, model, op)) = result {
        if matches!(orm, Orm::Prisma | Orm::Unresolved)
            && model != U
            && may_delete_related(prisma_method, &c["arguments"])
        {
            out.fact(
                ix,
                callee,
                FactKey::OrmSite {
                    orm,
                    model: U.into(),
                    op: OrmOperation::Delete,
                },
                Map::new(),
            );
        }
        let mut attrs = Map::new();
        if matches!(op, OrmOperation::Update | OrmOperation::Delete) {
            let fields = if matches!(orm, Orm::Drizzle) {
                let mut fields = BTreeSet::new();
                match chain(ix, c).iter().find(|(n, _)| *n == "where") {
                    Some((_, clause)) => drizzle_where(g, f, clause, &mut fields).map(|()| fields),
                    None => Some(fields),
                }
            } else {
                prisma_where(&c["arguments"][0])
            };
            if let Some(fields) = fields {
                attrs.insert("where_fields".into(), serde_json::json!(fields));
            }
        }
        out.fact(
            ix,
            callee,
            FactKey::OrmSite {
                orm,
                model: model.into(),
                op,
            },
            attrs,
        )
    }
}
