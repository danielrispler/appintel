//! Validate the requirement files against their schema and lint them; an
//! invalid pack fails the build. The validated pack is written as JSON for
//! the library to embed, with its version: the package semver plus the
//! content hash of the schema and the requirement files.

use std::{env, fs, path::Path};

#[path = "src/validate.rs"]
mod validate;

fn main() {
    let schema_path = "schema/requirement.schema.json";
    println!("cargo:rerun-if-changed={schema_path}");
    println!("cargo:rerun-if-changed=requirements");
    let schema = fs::read_to_string(schema_path).expect("the requirement schema is readable");
    let mut files: Vec<(String, String)> = fs::read_dir("requirements")
        .expect("the requirements folder is readable")
        .map(|entry| entry.expect("a readable folder entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "yaml"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = fs::read_to_string(&path).expect("a readable requirement file");
            (name, text)
        })
        .collect();
    files.sort();
    let requirements = match validate::check(&schema, &files) {
        Ok(requirements) => requirements,
        Err(errors) => {
            for error in &errors {
                println!("cargo:warning=invalid requirement pack: {error}");
            }
            panic!("invalid requirement pack:\n{}", errors.join("\n"));
        }
    };
    let mut hashed = schema;
    for (name, text) in &files {
        hashed.push_str(&format!("\n--- {name}\n{text}"));
    }
    let hash = appintel_model::content_sha256(hashed.as_bytes());
    println!(
        "cargo:rustc-env=APPINTEL_PACK_VERSION={}+{}",
        env::var("CARGO_PKG_VERSION").unwrap(),
        &hash[..12]
    );
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("pack.json");
    fs::write(out, serde_json::to_string(&requirements).unwrap()).unwrap();
}
