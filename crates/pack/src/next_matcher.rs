//! Next.js middleware matchers (`config.matcher`) resolved against an
//! endpoint's path (#156). A matcher is a path-to-regexp pattern; this reads
//! the forms applications write: literals, `:param`, `/:param*`, `/:param+`,
//! `/:param?`, `(.*)` and the negative lookahead `((?!api|_next).*)`. Any
//! other construct makes the matcher unresolved, never a match or a miss.

/// One element of a parsed matcher.
#[derive(Debug, PartialEq)]
enum Token {
    Literal(String),
    /// `:name`: one non-empty segment.
    Segment,
    /// `/:name*`, `/:name+` or `/:name?`: repeated `/segment` units.
    Repeat {
        min: usize,
        many: bool,
    },
    /// `(.*)`.
    Any,
    /// `((?!a|b).*)`: anything that starts with none of the alternatives.
    NotStarting(Vec<String>),
}

fn parse(pattern: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = pattern.chars().collect();
    if chars.first() != Some(&'/') {
        return None;
    }
    let mut tokens = Vec::new();
    let mut literal = String::new();
    let mut i = 0;
    let flush = |literal: &mut String, tokens: &mut Vec<Token>| {
        if !literal.is_empty() {
            tokens.push(Token::Literal(std::mem::take(literal)));
        }
    };
    while i < chars.len() {
        match chars[i] {
            ':' => {
                let start = i + 1;
                i = start;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                if i == start || chars.get(i) == Some(&'(') {
                    return None;
                }
                let repeat = match chars.get(i) {
                    Some('*') => Some((0, true)),
                    Some('+') => Some((1, true)),
                    Some('?') => Some((0, false)),
                    _ => None,
                };
                match repeat {
                    None => {
                        flush(&mut literal, &mut tokens);
                        tokens.push(Token::Segment);
                        continue;
                    }
                    Some((min, many)) => {
                        i += 1;
                        // The slash before the parameter repeats with it.
                        literal = literal.strip_suffix('/')?.to_owned();
                        flush(&mut literal, &mut tokens);
                        tokens.push(Token::Repeat { min, many });
                        continue;
                    }
                }
            }
            '(' => {
                let mut depth = 0;
                let mut end = i;
                for (at, c) in chars.iter().enumerate().skip(i) {
                    match c {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                end = at;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if end == i {
                    return None;
                }
                let inner: String = chars[i + 1..end].iter().collect();
                flush(&mut literal, &mut tokens);
                tokens.push(group(&inner)?);
                i = end + 1;
                if matches!(chars.get(i), Some('*' | '+' | '?')) {
                    return None;
                }
                continue;
            }
            '\\' => {
                i += 1;
                literal.push(*chars.get(i)?);
            }
            '*' | '+' | '?' | '{' | '}' | '[' | ']' | ')' | '|' | '^' | '$' => return None,
            c => literal.push(c),
        }
        i += 1;
    }
    flush(&mut literal, &mut tokens);
    Some(tokens)
}

fn group(inner: &str) -> Option<Token> {
    if inner == ".*" {
        return Some(Token::Any);
    }
    let rest = inner.strip_prefix("(?!")?;
    let (alternatives, after) = rest.split_once(')')?;
    if after != ".*" {
        return None;
    }
    let alternatives: Vec<String> = alternatives
        .split('|')
        .map(|alternative| alternative.replace("\\.", "."))
        .collect();
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/');
    (alternatives
        .iter()
        .all(|a| !a.is_empty() && a.chars().all(plain)))
    .then_some(Token::NotStarting(alternatives))
}

/// The length of the leading `/segment` unit of `path`, if any.
fn unit(path: &str) -> Option<usize> {
    let rest = path.strip_prefix('/')?;
    let segment = rest.find('/').unwrap_or(rest.len());
    (segment > 0).then_some(1 + segment)
}

fn matches_from(tokens: &[Token], path: &str) -> bool {
    let Some((token, rest)) = tokens.split_first() else {
        return path.is_empty() || path == "/";
    };
    match token {
        Token::Literal(literal) => path
            .strip_prefix(literal.as_str())
            .is_some_and(|path| matches_from(rest, path)),
        Token::Segment => {
            let segment = path.find('/').unwrap_or(path.len());
            segment > 0 && matches_from(rest, &path[segment..])
        }
        Token::Repeat { min, many } => {
            let mut at = 0;
            let mut count = 0;
            loop {
                if count >= *min && matches_from(rest, &path[at..]) {
                    return true;
                }
                match unit(&path[at..]) {
                    Some(length) if *many || count == 0 => {
                        at += length;
                        count += 1;
                    }
                    _ => return false,
                }
            }
        }
        Token::Any => (0..=path.len())
            .filter(|at| path.is_char_boundary(*at))
            .any(|at| matches_from(rest, &path[at..])),
        Token::NotStarting(alternatives) => {
            !alternatives.iter().any(|a| path.starts_with(a.as_str()))
                && matches_from_any(rest, path)
        }
    }
}

fn matches_from_any(rest: &[Token], path: &str) -> bool {
    (0..=path.len())
        .filter(|at| path.is_char_boundary(*at))
        .any(|at| matches_from(rest, &path[at..]))
}

/// A concrete path standing for an endpoint's: each parameter segment
/// (`:id`, `:slug*`) becomes `x`.
fn sample(endpoint_path: &str) -> String {
    endpoint_path
        .split('/')
        .map(|segment| {
            if segment.starts_with(':') {
                "x"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether the matcher covers the endpoint's path: `None` when the matcher
/// is not statically known or uses a construct this does not read.
pub(crate) fn covers(matcher: &str, endpoint_path: &str) -> Option<bool> {
    let tokens = parse(matcher)?;
    Some(matches_from(&tokens, &sample(endpoint_path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_parameter_patterns_cover_their_paths() {
        assert_eq!(covers("/dashboard", "/dashboard"), Some(true));
        assert_eq!(covers("/dashboard", "/dashboard/x"), Some(false));
        assert_eq!(covers("/dashboard/:path*", "/dashboard"), Some(true));
        assert_eq!(covers("/dashboard/:path*", "/dashboard/a/b"), Some(true));
        assert_eq!(covers("/dashboard/:path*", "/api/x"), Some(false));
        assert_eq!(covers("/dashboard/:path+", "/dashboard"), Some(false));
        assert_eq!(covers("/users/:id", "/users/:id"), Some(true));
        assert_eq!(covers("/users/:id/edit", "/users/:id"), Some(false));
        assert_eq!(covers("/blog/:slug?", "/blog"), Some(true));
        assert_eq!(covers("/blog/:slug?", "/blog/a/b"), Some(false));
    }

    #[test]
    fn a_negative_lookahead_excludes_what_it_names() {
        let matcher = "/((?!api|_next/static|favicon.ico).*)";
        assert_eq!(covers(matcher, "/dashboard"), Some(true));
        assert_eq!(covers(matcher, "/"), Some(true));
        assert_eq!(covers(matcher, "/api/users"), Some(false));
        assert_eq!(covers(matcher, "/favicon.ico"), Some(false));
        assert_eq!(covers("/(.*)", "/api/users"), Some(true));
    }

    #[test]
    fn what_this_does_not_read_is_unresolved() {
        assert_eq!(covers("unresolved", "/a"), None);
        assert_eq!(covers("/user/:id(\\d+)", "/user/1"), None);
        assert_eq!(covers("/a/(b|c)", "/a/b"), None);
        assert_eq!(covers("/a{/b}?", "/a"), None);
    }
}
