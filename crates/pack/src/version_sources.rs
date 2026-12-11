/// What the pack version hashes, relative to the crate root: the
/// requirement files and their schema, the checks' code, and the data the
/// checks embed (the adequacy table, the vendored taxonomy). A change to
/// any of them changes the version, and with it every basis, so stored
/// results never outlive the logic that computed them. The embedded
/// catalogue is not listed: the basis holds the loaded catalogue's hash.
pub const VERSION_SOURCES: &[&str] = &["schema", "requirements", "src", "adequacy.json", "vendor"];
