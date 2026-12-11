//! Hash the code that derives the claims an evaluation reads, so a basis
//! names it (`src/evaluation_sources.rs`).

use std::path::Path;

#[path = "src/evaluation_sources.rs"]
mod evaluation_sources;

fn main() {
    for source in evaluation_sources::EVALUATION_SOURCES {
        println!("cargo:rerun-if-changed={source}");
    }
    let hash = appintel_model::tree_sha256(Path::new("."), evaluation_sources::EVALUATION_SOURCES)
        .expect("the evaluation sources are readable");
    println!("cargo:rustc-env=APPINTEL_EVALUATION_CODE={}", &hash[..12]);
}
