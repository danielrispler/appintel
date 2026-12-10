use crate::{
    ast::*,
    facts,
    graph::Graph,
    index::{FunctionSite, Index},
    modules::Lookup,
    prisma,
};
use appintel_model::{
    Extraction, Fact, FactKey, FunctionKey, Locator, ParseManifestRecord, ParseStatus,
};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
    ops::Range,
    path::{Path, PathBuf},
};

/// Files with these suffixes are parsed as code; `.prisma` files are read for models.
pub const CODE_EXTENSIONS: [&str; 6] = [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"];

/// Collects facts; a fact whose unit has no valid locator is dropped.
pub(crate) struct Sink {
    repo: String,
    facts: Vec<Fact>,
    /// SDK client constructions (fact index, construction site), kept only
    /// if a recorded SDK call is made on a client built at that site.
    constructions: Vec<(usize, usize)>,
    /// Construction sites of clients a recorded SDK call was made on.
    called: BTreeSet<usize>,
}

impl Sink {
    pub(crate) fn fact<'a>(
        &mut self,
        ix: &Index<'a>,
        unit: &'a N,
        key: FactKey,
        attrs: Map<String, Value>,
    ) {
        self.fact_in(ix, unit, key, attrs, None);
    }

    pub(crate) fn fact_in<'a>(
        &mut self,
        ix: &Index<'a>,
        unit: &'a N,
        key: FactKey,
        mut attrs: Map<String, Value>,
        function: Option<FunctionSite<'_>>,
    ) {
        let file = ix.file;
        if let Some(unit_locator) =
            Locator::from_source(&file.path, &file.text, start(unit)..end(unit))
        {
            let function = function
                .or_else(|| ix.enclosing_function(unit))
                .map(|site| {
                    if matches!(
                        key,
                        FactKey::RouteHandler { .. } | FactKey::ServerAction { .. }
                    ) {
                        attrs.insert(
                            "function_range".into(),
                            serde_json::json!(start(site.node)..end(site.node)),
                        );
                    }
                    FunctionKey {
                        repo: self.repo.clone(),
                        path: site.file.path.clone(),
                        symbol: site.symbol.into(),
                    }
                });
            self.push(unit_locator, function, key, attrs);
        }
    }

    /// A fact at a byte range with no enclosing function, such as a schema
    /// field declaration.
    pub(crate) fn fact_at(
        &mut self,
        path: &str,
        source: &str,
        range: Range<usize>,
        key: FactKey,
        attrs: Map<String, Value>,
    ) {
        if let Some(unit) = Locator::from_source(path, source, range) {
            self.push(unit, None, key, attrs);
        }
    }

    fn push(
        &mut self,
        unit: Locator,
        function: Option<FunctionKey>,
        key: FactKey,
        attrs: Map<String, Value>,
    ) {
        self.facts.push(Fact {
            repo: self.repo.clone(),
            unit,
            function,
            key,
            attrs,
        });
    }
}

impl Sink {
    pub(crate) fn len(&self) -> usize {
        self.facts.len()
    }

    /// Record the facts emitted since `from` as the construction of an SDK
    /// client at `site`.
    pub(crate) fn construction(&mut self, from: usize, site: usize) {
        self.constructions
            .extend((from..self.facts.len()).map(|fact| (fact, site)));
    }

    /// Record that an SDK call was made on the client constructed at `site`.
    pub(crate) fn called(&mut self, site: usize) {
        self.called.insert(site);
    }

    /// Drop the constructions of clients no recorded SDK call was made on.
    fn drop_uncalled_constructions(&mut self) {
        let uncalled: BTreeSet<usize> = (self.constructions.iter())
            .filter(|(_, site)| !self.called.contains(site))
            .map(|(fact, _)| *fact)
            .collect();
        let mut index = 0;
        self.facts.retain(|_| {
            index += 1;
            !uncalled.contains(&(index - 1))
        });
    }

    /// Record `end`, the end byte of the whole call, on the facts emitted
    /// since `from`. Candidate flows anchor on the arguments it covers.
    pub(crate) fn set_call_end(&mut self, from: usize, end: usize) {
        for fact in &mut self.facts[from..] {
            fact.attrs.insert("call_end".into(), Value::from(end));
        }
    }

    /// Record `callbacks`, the ranges of the function expressions inside the
    /// whole call, on the ORM sites emitted since `from`. They are not part of
    /// the call's extent.
    pub(crate) fn set_orm_callbacks(
        &mut self,
        from: usize,
        callbacks: Vec<std::ops::Range<usize>>,
    ) {
        if callbacks.is_empty() {
            return;
        }
        for fact in &mut self.facts[from..] {
            if matches!(fact.key, FactKey::OrmSite { .. }) {
                fact.attrs
                    .insert("call_callbacks".into(), serde_json::json!(callbacks));
            }
        }
    }
}

pub(crate) fn attr_map<const K: usize>(items: [(&str, Value); K]) -> Map<String, Value> {
    items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_owned())
}

/// Extract every fact class from the repository at `root`. `excludes` are
/// regular expressions matched against repository-relative paths; code files
/// they match, and any file under a `pages` directory, are recorded as
/// excluded. Hidden files and directories are skipped.
pub fn extract(root: &Path, repo: &str, excludes: &[String]) -> io::Result<Extraction> {
    // The resolver compares absolute paths, so the root must not contain symlinks.
    let root = &root.canonicalize()?;
    let excludes = excludes
        .iter()
        .map(|e| fancy_regex::Regex::new(e).map_err(|e| invalid(&e.to_string())))
        .collect::<Result<Vec<_>, _>>()?;
    let mut manifest = vec![];
    let mut manifests: Vec<PathBuf> = vec![];
    let mut sources = BTreeMap::new();
    let mut models = BTreeSet::new();
    let mut sink = Sink {
        repo: repo.into(),
        facts: vec![],
        constructions: vec![],
        called: BTreeSet::new(),
    };
    crate::walk_files(root, |path, mut file| {
        let parts = path
            .components()
            .map(|c| {
                c.as_os_str()
                    .to_str()
                    .ok_or_else(|| invalid("non-UTF-8 path"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if parts.contains(&"node_modules") {
            return Err(invalid(
                "node_modules present in input; run on a clean source checkout",
            ));
        }
        if crate::is_hidden(path) {
            return Ok(());
        }
        let rel = parts.join("/");
        let name = parts[parts.len() - 1];
        if name == "package.json" {
            manifests.push(root.join(path));
        }
        let is_schema = path.extension().is_some_and(|s| s == "prisma");
        let is_code = CODE_EXTENSIONS.iter().any(|e| rel.ends_with(e))
            || matches!(name, "drizzle.config.mts" | "drizzle.config.cts");
        if !is_schema && !is_code {
            return Ok(());
        }
        let mut text = String::new();
        let read = file.read_to_string(&mut text);
        if is_schema {
            read.as_ref()
                .map_err(|e| io::Error::new(e.kind(), e.to_string()))?;
            prisma::schema(&rel, &text, &mut models, &mut sink);
        }
        if is_code {
            let status = if parts.contains(&"pages")
                || excludes.iter().any(|re| re.is_match(&rel).unwrap_or(true))
            {
                Some(ParseStatus::Excluded)
            } else if read.is_err() {
                Some(ParseStatus::ParseError)
            } else {
                sources.insert(rel.clone(), text);
                None
            };
            if let Some(status) = status {
                manifest.push(ParseManifestRecord {
                    repo: repo.into(),
                    path: rel,
                    status,
                });
            }
        }
        Ok(())
    })?;
    let lookup = Lookup::new(root, &manifests);
    let mut files = vec![];
    for (rel, text) in sources {
        let status = match File::parse(rel.clone(), text) {
            Ok(f) => {
                files.push(f);
                ParseStatus::Parsed
            }
            Err(_) => ParseStatus::ParseError,
        };
        manifest.push(ParseManifestRecord {
            repo: repo.into(),
            path: rel,
            status,
        });
    }
    let graph = Graph::new(files.iter().map(|f| Index::new(f, &lookup)).collect());
    facts::emit(&graph, &models, &mut sink);
    sink.drop_uncalled_constructions();
    Ok(Extraction {
        facts: sink.facts,
        manifest,
    })
}
