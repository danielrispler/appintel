/// What the evaluation code hash covers, relative to the crate root: this
/// crate's code, which turns declarations into claims, derives erasure
/// reach and composes the evaluation, and the declaration schemas. Any
/// change to them changes every basis, so stored results never outlive the
/// code that derived the claims they evaluated. The pack's own code and
/// data are in the pack version.
pub(crate) const EVALUATION_SOURCES: &[&str] = &["src", "schema"];

/// The kinds of file under [`EVALUATION_SOURCES`] that are hashed; test
/// code and dotfiles never are (`appintel_model::sources_sha256`).
pub(crate) const EVALUATION_EXTENSIONS: &[&str] = &["rs", "json"];
