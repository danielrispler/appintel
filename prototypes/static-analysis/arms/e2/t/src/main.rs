mod extract;
mod filesystem;
mod index;
mod syntax;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::Path,
};
use syntax::Source;
use tree_sitter::{Language, Parser, Query};

fn emit(w: &mut impl Write, stream: &str, row: &Value) -> io::Result<()> {
    write!(w, "{stream}\t")?;
    serde_json::to_writer(&mut *w, row)?;
    w.write_all(b"\n")
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    let [_, path, repo] = args.as_slice() else {
        return Err("run through run.py CHECKOUT OUTPUT".into());
    };
    let root = Path::new(path);
    let (paths, meta, inventory): (BTreeMap<String, bool>, Vec<String>, Vec<String>) =
        serde_json::from_reader(io::stdin().lock())?;
    let ts: Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
    let tsx: Language = tree_sitter_typescript::LANGUAGE_TSX.into();
    let qs = [
        Query::new(&ts, include_str!("sites.scm"))?,
        Query::new(&tsx, include_str!("sites.scm"))?,
    ];
    let mut parser = Parser::new();
    let mut sources = vec![];
    let mut grammars = vec![];
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (path, in_scope) in paths {
        let status = if !in_scope {
            "excluded"
        } else {
            let jsx = path.ends_with("sx")
                || path.ends_with(".js")
                || path.ends_with(".mjs")
                || path.ends_with(".cjs");
            parser.set_language(if jsx { &tsx } else { &ts })?;
            if let Some((code, tree)) = fs::read_to_string(root.join(&path))
                .ok()
                .and_then(|code| parser.parse(&code, None).map(|t| (code, t)))
                .filter(|(_, t)| !t.root_node().has_error())
            {
                sources.push(Source {
                    path: path.clone(),
                    code,
                    tree,
                });
                grammars.push(jsx as usize);
                "parsed"
            } else {
                "parse_error"
            }
        };
        emit(
            &mut out,
            "manifest",
            &json!({"repo":repo,"path":path,"status":status}),
        )?;
    }
    let modules = sources
        .iter()
        .zip(grammars)
        .map(|(s, g)| index::Module::new(s, &qs[g], repo))
        .collect();
    let p = index::Project::new(root, modules, &meta, &inventory);
    for m in &p.modules {
        for d in &m.decls {
            emit(&mut out, "declarations", d)?
        }
    }
    for row in extract::Extract::new(&p, repo).run() {
        emit(&mut out, "pred", &row)?
    }
    out.flush()?;
    Ok(())
}
