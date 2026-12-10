use crate::ast::*;
use globset::Glob;
use oxc_resolver::{ResolveOptions, Resolver, Restriction, TsconfigDiscovery};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub enum Module {
    File(String),
    External(String),
    Unknown,
}

pub struct Lookup<'a> {
    root: &'a Path,
    resolver: Resolver,
    packages: HashMap<String, PathBuf>,
    dependencies: HashSet<String>,
}

impl<'a> Lookup<'a> {
    pub fn new(root: &'a Path, manifests: &[PathBuf]) -> Self {
        let mut packages = HashMap::new();
        let mut dependencies = HashSet::new();
        let mut data = Vec::new();
        let mut workspaces = Vec::new();
        for p in manifests {
            let Ok(s) = std::fs::read_to_string(p) else {
                continue;
            };
            let Ok(j) = serde_json::from_str::<N>(&s) else {
                continue;
            };
            let dir = p.parent().unwrap();
            for field in [
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "optionalDependencies",
            ] {
                if let Some(deps) = j[field].as_object() {
                    dependencies.extend(deps.keys().cloned());
                }
            }
            let ws = &j["workspaces"];
            let patterns = items(if ws.is_array() { ws } else { &ws["packages"] });
            for glob in patterns.iter().filter_map(N::as_str) {
                if let Ok(g) = Glob::new(glob) {
                    workspaces.push((dir, g.compile_matcher()))
                }
            }
            if let Some(n) = j["name"].as_str() {
                data.push((dir, n.to_owned()))
            }
        }
        if let Ok(s) = std::fs::read_to_string(root.join("pnpm-workspace.yaml")) {
            for line in s
                .lines()
                .skip_while(|l| l.trim() != "packages:")
                .skip(1)
                .take_while(|l| l.trim().is_empty() || l.starts_with(' ') || l.starts_with('-'))
            {
                if let Some(pat) = line.trim().strip_prefix("- ")
                    && let Ok(g) = Glob::new(pat.trim().trim_matches(['\'', '"']))
                {
                    workspaces.push((root, g.compile_matcher()))
                }
            }
        }
        for (dir, name) in data {
            if dir == root
                || workspaces
                    .iter()
                    .any(|(base, g)| dir.strip_prefix(base).is_ok_and(|p| g.is_match(p)))
            {
                packages.insert(name, dir.to_owned());
            }
        }
        let resolver = Resolver::new(ResolveOptions {
            cwd: Some(root.into()),
            tsconfig: Some(TsconfigDiscovery::Auto),
            extensions: [
                ".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs", ".json",
            ]
            .map(String::from)
            .to_vec(),
            extension_alias: vec![
                (
                    ".js".into(),
                    vec![".ts".into(), ".tsx".into(), ".js".into()],
                ),
                (".mjs".into(), vec![".mts".into(), ".mjs".into()]),
                (".cjs".into(), vec![".cts".into(), ".cjs".into()]),
            ],
            condition_names: ["import", "node", "default"].map(String::from).to_vec(),
            main_fields: ["module", "main", "types"].map(String::from).to_vec(),
            symlinks: false,
            builtin_modules: true,
            modules: vec![],
            restrictions: vec![Restriction::Path(root.into())],
            ..Default::default()
        });
        Self {
            root,
            resolver,
            packages,
            dependencies,
        }
    }
    pub fn resolve(&self, file: &str, spec: &str) -> Module {
        if spec.is_empty() {
            return Module::Unknown;
        }
        let mut result = self.resolver.resolve_file(self.root.join(file), spec);
        let mut names = spec.split('/');
        let first = names.next().unwrap_or_default();
        let package = if first.starts_with('@') {
            format!("{first}/{}", names.next().unwrap_or(""))
        } else {
            first.to_owned()
        };
        if result.is_err()
            && let Some(dir) = self.packages.get(&package)
        {
            // Package self-reference lets Oxc apply its exports/conditions without symlinks.
            result = self.resolver.resolve(dir, spec);
            if result.is_err() {
                let has_exports = std::fs::read_to_string(dir.join("package.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<N>(&s).ok())
                    .is_some_and(|p| !p["exports"].is_null());
                if !has_exports {
                    let tail = spec.strip_prefix(&package).unwrap().trim_start_matches('/');
                    result = self.resolver.resolve(dir, &format!("./{tail}"));
                }
            }
        }
        if let Ok(ref r) = result
            && let Ok(path) = r.path().strip_prefix(self.root)
        {
            return Module::File(path.to_string_lossy().into_owned());
        }
        if matches!(result, Err(oxc_resolver::ResolveError::Builtin { .. }))
            || (self.dependencies.contains(&package) && !self.packages.contains_key(&package))
        {
            return Module::External(spec.into());
        }
        Module::Unknown
    }
}
