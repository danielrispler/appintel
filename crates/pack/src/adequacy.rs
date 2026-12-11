//! The dated adequacy table (`gdpr-pack.md` section 4.1): the Commission's
//! Art. 45 decisions with their reference, date and the conditions on their
//! scope, so adequacy is evaluated against recipient facts. A field the
//! authoring could not read from a public page is `None`, never filled in.

use crate::Date;
use serde::Deserialize;
use std::sync::LazyLock;

/// The table as authored, with the date its source was read.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adequacy {
    pub retrieved: Date,
    pub decisions: Vec<Decision>,
}

/// One adequacy decision.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub territory: String,
    /// The reference as the source prints it (a CELEX number, an ELI path
    /// or an OJ reference); `None` when the source gives none.
    #[serde(default)]
    pub reference: Option<String>,
    /// The adoption date, when a source read states it.
    #[serde(default)]
    pub adopted: Option<Date>,
    /// A renewal date, when the source states one.
    #[serde(default)]
    pub renewed: Option<Date>,
    /// The date the decision states it expires, if it does.
    #[serde(default)]
    pub expires: Option<Date>,
    /// The scope as the source states it; `None` when the decision text was
    /// not read.
    #[serde(default)]
    pub scope: Option<String>,
    /// Whether the decision covers only certified organisations.
    pub requires_certification: bool,
    /// The fact about the recipient that the scope turns on, such as being
    /// certified or being subject to a named national law; `None` when the
    /// territory alone is covered. The decision covers a recipient only
    /// when this holds of it.
    #[serde(default)]
    pub recipient_condition: Option<String>,
    pub source_url: String,
}

static EMBEDDED: LazyLock<Adequacy> = LazyLock::new(|| {
    Adequacy::parse(include_bytes!("../adequacy.json")).expect("the embedded table is valid")
});

impl Adequacy {
    /// The table compiled into AppIntel.
    pub fn embedded() -> &'static Adequacy {
        &EMBEDDED
    }

    pub fn parse(bytes: &[u8]) -> Result<Adequacy, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    /// The decision for `territory`, by the name the table uses.
    pub fn decision(&self, territory: &str) -> Option<&Decision> {
        self.decisions.iter().find(|d| d.territory == territory)
    }
}
