//! The pack version covers everything evaluation reads from this crate: the
//! requirement files and schema, the checks' code and their embedded data,
//! so stored results never outlive a change to any of them.

use appintel_pack::{VERSION, VERSION_EXTENSIONS, VERSION_SOURCES};
use std::path::Path;

#[test]
fn the_pack_version_hashes_the_checks_code_and_their_embedded_data() {
    for needed in ["requirements", "schema", "src", "adequacy.json", "vendor"] {
        assert!(VERSION_SOURCES.contains(&needed), "{needed} is not hashed");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let hash = appintel_model::sources_sha256(root, VERSION_SOURCES, VERSION_EXTENSIONS).unwrap();
    assert_eq!(
        VERSION,
        format!("{}+{}", env!("CARGO_PKG_VERSION"), &hash[..12])
    );
}
