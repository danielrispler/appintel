use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

pub(crate) const PACKAGE_LIST: &str = include_str!("provider-packages.json");

#[derive(Deserialize)]
struct Catalogue {
    packages: BTreeMap<String, String>,
    prefixes: BTreeMap<String, String>,
}

static CATALOGUE: LazyLock<Catalogue> =
    LazyLock::new(|| serde_json::from_str(PACKAGE_LIST).expect("valid provider catalogue"));

pub(crate) fn provider(package: &str) -> Option<&'static str> {
    CATALOGUE
        .packages
        .get(package)
        .or_else(|| {
            CATALOGUE
                .prefixes
                .iter()
                .find(|(prefix, _)| package.starts_with(prefix.as_str()))
                .map(|(_, provider)| provider)
        })
        .map(String::as_str)
}
