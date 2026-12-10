use crate::Sink;
use appintel_model::{FactKey, Orm};
use regex::{Match, Regex};
use serde_json::Map;
use std::{collections::BTreeSet, sync::LazyLock};

// Strings and comments are whole tokens so their braces cannot close a block.
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"//[^\r\n]*|(?s:/\*.*?\*/)|"(?:\\.|[^"\\])*"|\w+|\n|[^\s]"#).unwrap()
});

fn identifier(token: Match<'_>) -> bool {
    token
        .as_str()
        .starts_with(|c: char| c == '_' || c.is_alphabetic())
}

pub(crate) fn schema(path: &str, source: &str, models: &mut BTreeSet<String>, out: &mut Sink) {
    let mut tokens = TOKENS
        .find_iter(source)
        .filter(|token| !token.as_str().starts_with("//") && !token.as_str().starts_with("/*"))
        .peekable();
    while let Some(token) = tokens.next() {
        let model = if token.as_str() == "model" && tokens.peek().copied().is_some_and(identifier) {
            let name = tokens.next().unwrap().as_str();
            while tokens.next_if(|token| token.as_str() == "\n").is_some() {}
            if tokens.next_if(|token| token.as_str() == "{").is_none() {
                continue;
            }
            models.insert(name.to_owned());
            Some(name)
        } else if token.as_str() == "{" {
            None
        } else {
            continue;
        };

        let mut first_on_line = true;
        let mut attribute_depth = 0usize;
        while let Some(token) = tokens.next() {
            match token.as_str() {
                "}" => break,
                "\n" => {
                    first_on_line = true;
                    continue;
                }
                "(" | "[" => attribute_depth += 1,
                ")" | "]" => attribute_depth = attribute_depth.saturating_sub(1),
                _ => {}
            }
            // A field declaration starts with a name and type. Ignore model
            // attributes and continuation lines inside attribute arguments.
            if let Some(model) = model
                && first_on_line
                && attribute_depth == 0
                && identifier(token)
                && tokens.peek().copied().is_some_and(identifier)
            {
                out.fact_at(
                    path,
                    source,
                    token.range(),
                    FactKey::DataField {
                        orm: Orm::Prisma,
                        container: model.into(),
                        path: format!("$.{}", token.as_str()).into(),
                    },
                    Map::new(),
                );
            }
            first_on_line = false;
        }
    }
}
