mod ast;
mod facts;
mod graph;
mod index;
mod modules;
mod orm;
mod outbound;
mod routes;

use ast::*;
use graph::Graph;
use index::Index;
use modules::Lookup;
use serde_json::json;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

struct Output {
    repo: String,
    facts: BufWriter<fs::File>,
    manifest: BufWriter<fs::File>,
    decls: BufWriter<fs::File>,
}
fn write_row(w: &mut impl Write, row: &N) -> std::io::Result<()> {
    serde_json::to_writer(&mut *w, row)?;
    w.write_all(b"\n")
}
impl Output {
    fn new(repo: &str, dir: &Path) -> std::io::Result<Self> {
        let open = |n: &str| {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(n))
                .map(BufWriter::new)
        };
        Ok(Self {
            repo: repo.to_string(),
            facts: open("pred.jsonl")?,
            manifest: open("manifest.jsonl")?,
            decls: open("declarations.jsonl")?,
        })
    }
    fn status(&mut self, path: &str, status: &str) -> std::io::Result<()> {
        write_row(
            &mut self.manifest,
            &json!({"repo":self.repo,"path":path,"status":status}),
        )
    }
    fn fact(&mut self, file: &File, cls: &str, unit: &N, key: N, attrs: N) -> std::io::Result<()> {
        write_row(
            &mut self.facts,
            &json!({"repo":self.repo,"class":cls,"unit":file.span(unit),"key":key,"attrs":attrs}),
        )
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: appintel-e2-x REPO OUTPUT_DIRECTORY".into());
    }
    let root = PathBuf::from(&args[0]);
    if !root.is_absolute() {
        return Err("launcher must supply an absolute repository root".into());
    }
    let repo = root
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalid repository name")?;
    let mut output = Output::new(repo, Path::new(&args[1]))?;
    let lock: N = serde_json::from_str(include_str!("../../../../corpus.json"))?;
    let excludes = items(&lock["global_exclude"])
        .iter()
        .chain(
            items(&lock["repos"])
                .iter()
                .find(|r| r["name"] == repo)
                .into_iter()
                .flat_map(|r| items(&r["exclude"])),
        )
        .filter_map(N::as_str)
        .map(fancy_regex::Regex::new)
        .collect::<Result<Vec<_>, _>>()?;
    let mut manifests = vec![];
    let mut sources = BTreeSet::new();
    let mut models = BTreeSet::new();
    let schema_model = regex::Regex::new(r"(?m)^\s*model\s+(\w+)\s*\{")?;
    for e in WalkDir::new(&root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
    {
        let e = e?;
        if e.file_name() == "node_modules" {
            return Err("node_modules present in input; run on a clean source checkout".into());
        }
        if !e.file_type().is_file() {
            continue;
        }
        let p = e.path();
        if e.file_name() == "package.json" {
            manifests.push(p.to_owned())
        }
        if p.extension().is_some_and(|s| s == "prisma") {
            models.extend(
                schema_model
                    .captures_iter(&fs::read_to_string(p)?)
                    .map(|m| m[1].to_owned()),
            );
        }
        let rel = p.strip_prefix(&root)?.to_str().ok_or("non-UTF-8 path")?;
        if items(&lock["code_extensions"])
            .iter()
            .any(|e| rel.ends_with(e.as_str().unwrap()))
        {
            if rel.split('/').any(|p| p == "pages")
                || excludes.iter().any(|re| re.is_match(rel).unwrap_or(true))
            {
                output.status(rel, "excluded")?
            } else {
                sources.insert(rel.to_owned());
            }
        }
    }
    let lookup = Lookup::new(&root, &manifests);
    let mut files = vec![];
    for rel in sources {
        match File::parse(&root, rel.clone()) {
            Ok(f) => {
                output.status(&rel, "parsed")?;
                files.push(f)
            }
            Err(e) => {
                eprintln!("{rel}: {e}");
                output.status(&rel, "parse_error")?
            }
        }
    }
    let graph = Graph::new(files.iter().map(|f| Index::new(f, &lookup)).collect());
    facts::emit(&graph, &models, &mut output)?;
    output.facts.flush()?;
    output.decls.flush()?;
    output.manifest.flush()?;
    Ok(())
}
