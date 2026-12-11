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
        if token.as_str() == "datasource" && tokens.peek().copied().is_some_and(identifier) {
            let name = tokens.next().unwrap();
            while tokens.next_if(|token| token.as_str() == "\n").is_some() {}
            if tokens.next_if(|token| token.as_str() == "{").is_some() {
                let mut fields = Vec::new();
                for field in tokens.by_ref() {
                    if field.as_str() == "}" {
                        datasource(path, source, name, field.end(), &fields, out);
                        break;
                    }
                    if field.as_str() != "\n" {
                        fields.push(field.as_str());
                    }
                }
            }
            continue;
        }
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
        // The field being read, as its name and type, and the two tokens before this one.
        let mut relation: Option<(&str, &str)> = None;
        let mut recent: [Option<Match<'_>>; 2] = [None, None];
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
            // `onDelete: Cascade` inside a field's attributes.
            if let Some(model) = model
                && let Some((field, references)) = relation
                && attribute_depth > 0
                && token.as_str() == "Cascade"
                && let [Some(setting), Some(colon)] = recent
                && setting.as_str() == "onDelete"
                && colon.as_str() == ":"
            {
                out.fact_at(
                    path,
                    source,
                    setting.start()..token.end(),
                    FactKey::CascadeRelation {
                        orm: Orm::Prisma,
                        container: model.into(),
                        field: format!("$.{field}").into(),
                        references: references.into(),
                    },
                    Map::new(),
                );
            }
            // A field declaration starts with a name and type. Ignore model
            // attributes and continuation lines inside attribute arguments.
            if let Some(model) = model
                && first_on_line
                && attribute_depth == 0
                && identifier(token)
                && tokens.peek().copied().is_some_and(identifier)
            {
                relation = tokens.peek().map(|ty| (token.as_str(), ty.as_str()));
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
            recent = [recent[1], Some(token)];
        }
    }
}

fn datasource(
    path: &str,
    source: &str,
    name: Match<'_>,
    end: usize,
    fields: &[&str],
    out: &mut Sink,
) {
    let Some(provider) = fields.windows(3).find_map(|field| match field {
        ["provider", "=", value] => serde_json::from_str::<String>(value).ok(),
        _ => None,
    }) else {
        return;
    };
    let env = fields.windows(6).find_map(|field| match field {
        ["url", "=", "env", "(", value, ")"] => serde_json::from_str::<String>(value).ok(),
        _ => None,
    });
    out.fact_at(
        path,
        source,
        name.start()..end,
        FactKey::Datasource {
            orm: Orm::Prisma,
            name: name.as_str().into(),
            provider: provider.as_str().into(),
            env: env.unwrap_or_default().into(),
        },
        crate::datastore::attributes(&provider),
    );
}
