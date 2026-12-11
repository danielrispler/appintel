//! Dev tool: write the extractor's facts in the E2 scorer's input format.
//!
//! usage: e2_emit CORPUS_LOCK CORPUS_DIR NEW_OUTPUT_DIR REPO [REPO ...]
//!
//! CORPUS_LOCK is `prototypes/static-analysis/corpus.json`; it supplies the
//! exclusion patterns. Writes pooled `pred.jsonl` and `manifest.jsonl`.
use appintel_extractor_ts::TypeScript;
use appintel_model::Extractor;
use serde_json::Value;
use std::{fs, io::Write, path::Path};

fn strings<'a>(v: &'a Value) -> impl Iterator<Item = String> + 'a {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lock, corpus, out, repos @ ..] = args.as_slice() else {
        return Err("usage: e2_emit CORPUS_LOCK CORPUS_DIR NEW_OUTPUT_DIR REPO [REPO ...]".into());
    };
    let lock: Value = serde_json::from_str(&fs::read_to_string(lock)?)?;
    fs::create_dir(out)?;
    let mut pred = fs::File::create(Path::new(out).join("pred.jsonl"))?;
    let mut manifest = fs::File::create(Path::new(out).join("manifest.jsonl"))?;
    for repo in repos {
        let excludes: Vec<String> = strings(&lock["global_exclude"])
            .chain(
                lock["repos"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|r| r["name"] == repo.as_str())
                    .flat_map(|r| strings(&r["exclude"])),
            )
            .collect();
        let typescript = TypeScript {
            excludes,
            providers: appintel_pack::Catalogue::embedded().packages.clone(),
        };
        let extraction = typescript.extract(&Path::new(corpus).join(repo), repo)?;
        for mut fact in extraction.facts {
            fact.attrs.remove("url_template");
            fact.attrs.remove("same_origin");
            serde_json::to_writer(&mut pred, &fact)?;
            pred.write_all(b"\n")?;
        }
        for record in &extraction.manifest {
            serde_json::to_writer(&mut manifest, record)?;
            manifest.write_all(b"\n")?;
        }
    }
    Ok(())
}
