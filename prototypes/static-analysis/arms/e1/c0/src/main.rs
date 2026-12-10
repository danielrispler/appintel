use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, BufRead},
    path::{Component, Path, PathBuf},
};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_parser::Parser;
use oxc_semantic::{Semantic, SemanticBuilder, SymbolId};
use oxc_span::{GetSpan, SourceType, Span};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Locator {
    path: PathBuf,
    sl: usize,
    sc: usize,
    el: usize,
    ec: usize,
}

impl Locator {
    fn bytes(&self, text: &str) -> Option<Span> {
        fn offset(text: &str, line: usize, column: usize) -> Option<u32> {
            let start = match line {
                0 => return None,
                1 => 0,
                _ => text.match_indices('\n').nth(line - 2)?.0 + 1,
            };
            let row = text[start..].split('\n').next()?;
            let col = column.checked_sub(1)?;
            let byte = row
                .char_indices()
                .map(|(i, _)| i)
                .chain([row.len()])
                .nth(col)?;
            u32::try_from(start + byte).ok()
        }
        let start = offset(text, self.sl, self.sc)?;
        let end = offset(text, self.el, self.ec)?;
        (start < end).then(|| Span::new(start, end))
    }

    fn point(&self) -> Value {
        json!({"path": self.path, "line": self.sl, "col": self.sc})
    }
}

#[derive(Deserialize)]
struct Endpoint {
    kind: String,
    span: Locator,
}

#[derive(Deserialize)]
struct Candidate {
    candidate_id: String,
    repo: PathBuf,
    source: Endpoint,
    sink: Endpoint,
}

// Decide at the actual read, before the enclosing declarator/assignment commits its write.
// Ordering by end processes inner writes before outer writes for chained assignments.
struct Write {
    end: u32,
    rhs: Span,
    targets: Vec<SymbolId>,
    seed: bool,
}

fn confirms(sem: &Semantic, src: Span, sink: Span, parameter: bool) -> bool {
    let nodes = sem.nodes();
    let enclosing = |span| {
        nodes
            .iter_enumerated()
            .filter(|(_, n)| {
                n.kind().is_function_like() && n.kind().span().contains_inclusive(span)
            })
            .min_by_key(|(_, n)| n.kind().span().size())
            .map(|(id, _)| id)
    };
    let Some(owner) = enclosing(src) else {
        return false;
    };
    if enclosing(sink) != Some(owner) {
        return false;
    }
    if sink.contains_inclusive(src) {
        return true;
    }

    let mut reads = Vec::new();
    let mut assignments = Vec::new();
    let mut assigned_symbols: HashMap<_, Vec<SymbolId>> = HashMap::new();
    let mut writes = Vec::new();
    let mut tracked = HashSet::new();
    for (id, node) in nodes.iter_enumerated() {
        if nodes
            .ancestor_ids(id)
            .find(|&p| nodes.kind(p).is_function_like())
            != Some(owner)
        {
            continue;
        }
        match node.kind() {
            AstKind::IdentifierReference(r) => {
                let reference = sem.scoping().get_reference(r.reference_id());
                if let Some(symbol) = reference.symbol_id() {
                    if reference.is_read() {
                        reads.push((r.span, symbol));
                    }
                    if reference.is_write() {
                        let writer = nodes.ancestors(id).find(|n| {
                            matches!(
                                n.kind(),
                                AstKind::AssignmentExpression(_) | AstKind::UpdateExpression(_)
                            )
                        });
                        if let Some(writer) = writer
                            && let AstKind::AssignmentExpression(a) = writer.kind()
                            && a.left.span().contains_inclusive(r.span)
                        {
                            assigned_symbols
                                .entry(writer.id())
                                .or_default()
                                .push(symbol);
                        }
                    }
                }
            }
            AstKind::AssignmentExpression(a) => assignments.push((id, a)),
            AstKind::VariableDeclarator(d) => {
                if let Some(init) = &d.init {
                    let rhs = init.span();
                    writes.push(Write {
                        end: d.span.end,
                        rhs,
                        seed: !parameter && rhs.contains_inclusive(src),
                        targets: d
                            .id
                            .get_binding_identifiers()
                            .iter()
                            .map(|b| b.symbol_id())
                            .collect(),
                    });
                }
            }
            AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_) if parameter => {
                let (span, pattern) = match node.kind() {
                    AstKind::FormalParameter(p) => (p.span, &p.pattern),
                    AstKind::FormalParameterRest(p) => (p.span, &p.rest.argument),
                    _ => unreachable!(),
                };
                if span.contains_inclusive(src) || src.contains_inclusive(span) {
                    for b in pattern.get_binding_identifiers() {
                        if src.contains_inclusive(b.span) || b.span.contains_inclusive(src) {
                            tracked.insert(b.symbol_id());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for (id, assignment) in assignments {
        writes.push(Write {
            end: assignment.span.end,
            rhs: assignment.right.span(),
            seed: false,
            targets: assigned_symbols.remove(&id).unwrap_or_default(),
        });
    }
    // Capture whether each RHS read was tracked at its location. This also handles writes
    // inside a sink object or a later RHS without changing the meaning of an earlier read.
    reads.sort_by_key(|(s, _)| s.start);
    writes.sort_by_key(|w| (w.end, std::cmp::Reverse(w.rhs.start)));
    let mut writes = writes.into_iter().peekable();
    let mut live_reads = Vec::new();
    for (span, symbol) in reads {
        while writes.peek().is_some_and(|w| w.end <= span.start) {
            let w = writes.next().unwrap();
            let live = w.seed || live_reads.iter().any(|&s| w.rhs.contains_inclusive(s));
            for target in w.targets {
                if live {
                    tracked.insert(target);
                } else {
                    tracked.remove(&target);
                }
            }
        }
        if span.start >= src.start && tracked.contains(&symbol) {
            if sink.contains_inclusive(span) {
                return true;
            }
            live_reads.push(span);
        }
    }
    false
}

fn answer(root: &Path, c: &Candidate) -> Result<bool, &'static str> {
    let src = &c.source.span;
    let sink = &c.sink.span;
    for path in [&c.repo, &src.path, &sink.path] {
        if path.components().count() == 0
            || !path.components().all(|p| matches!(p, Component::Normal(_)))
        {
            return Err("error");
        }
    }
    if c.repo.components().count() != 1 {
        return Err("error");
    }
    if src.path != sink.path {
        return Ok(false);
    }
    let file = root
        .join(&c.repo)
        .join(&src.path)
        .canonicalize()
        .map_err(|_| "missing_anchor")?;
    if !file.starts_with(root.join(&c.repo)) {
        return Err("error");
    }
    let text = fs::read_to_string(file).map_err(|_| "error")?;
    let source_span = src.bytes(&text).ok_or("missing_anchor")?;
    let sink_span = sink.bytes(&text).ok_or("missing_anchor")?;
    let allocator = Allocator::default();
    let ty = SourceType::from_path(&src.path).map_err(|_| "error")?;
    let parsed = Parser::new(&allocator, &text, ty).parse();
    let status = if parsed.diagnostics.is_empty() {
        "parsed"
    } else {
        "parse_error"
    };
    eprintln!(
        "{}",
        json!({"repo": c.repo, "path": src.path, "status": status})
    );
    if !parsed.diagnostics.is_empty() {
        return Err("error");
    }
    let built = SemanticBuilder::new_compiler()
        .with_build_nodes(true)
        .build(&parsed.program);
    if !built.diagnostics.is_empty() {
        return Err("error");
    }
    Ok(confirms(
        &built.semantic,
        source_span,
        sink_span,
        c.source.kind == "parameter",
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        env::args_os()
            .nth(1)
            .ok_or("usage: e1-c0 CORPUS < candidates.jsonl")?,
    )
    .canonicalize()?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let c: Candidate = serde_json::from_str(&line)?;
        let mut row =
            json!({"arm":"C0","candidate_id":c.candidate_id,"paths":[],"prefilter_hits":0});
        match answer(&root, &c) {
            Ok(true) => {
                row["outcome"] = json!("confirmed");
                row["prefilter_hits"] = json!(1);
                row["paths"] = json!([[c.source.span.point(), c.sink.span.point()]]);
            }
            Ok(false) => row["outcome"] = json!("not_confirmed"),
            Err(reason) => {
                row["outcome"] = json!("unknown");
                row["unknown_reason"] = json!(reason);
            }
        }
        println!("{row}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reaches(text: &str, source: &str, sink: &str, parameter: bool) -> bool {
        let span = |at: usize, len: usize| Span::new(at as u32, (at + len) as u32);
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, text, SourceType::tsx()).parse();
        assert!(parsed.diagnostics.is_empty());
        let built = SemanticBuilder::new_compiler()
            .with_build_nodes(true)
            .build(&parsed.program);
        confirms(
            &built.semantic,
            span(text.find(source).unwrap(), source.len()),
            span(text.rfind(sink).unwrap(), sink.len()),
            parameter,
        )
    }

    #[test]
    fn source_order_kills_and_symbol_identity() {
        for (body, expected) in [
            ("const {a} = read(); let b; ({b} = a); emit(b)", true),
            ("let a = read(); let b = hash(a); a = 0; emit(b)", true),
            ("let a = read(); if (false) a = 0; emit(a)", false),
            ("let a = read(); { let a = 0; emit(a) }", false),
            ("let a = read(); (() => { a = 0 })(); emit(a)", true),
            ("let a = read(); (() => emit(a))()", false),
            ("emit(a); let a = read()", false),
            ("let a = read(); let arr = []; arr[a] = 0; emit(a)", true),
        ] {
            let text = format!("function f() {{ {body} }}");
            let start = body.find("emit(").unwrap() + 5;
            let sink = &body[start..start + 1];
            // Use the call span so the earlier sink stays unambiguous in the last two examples.
            assert_eq!(
                reaches(&text, "read()", &format!("emit({sink})"), false),
                expected,
                "{body}"
            );
        }
    }

    #[test]
    fn parameter_and_direct_containment() {
        assert!(reaches(
            "const f = ({ a, b }: Pair) => emit(b)",
            "{ a, b }: Pair",
            "emit(b)",
            true
        ));
        assert!(reaches(
            "const f = () => emit(read())",
            "read()",
            "emit(read())",
            false
        ));
        assert!(!reaches(
            "const f = (x: string) => 1; const g = (x: string) => emit(x)",
            "x: string",
            "emit(x)",
            true
        ));
    }

    #[test]
    fn locator_counts_codepoints_and_preserves_crlf() {
        let loc = Locator {
            path: "x.ts".into(),
            sl: 2,
            sc: 3,
            el: 2,
            ec: 4,
        };
        let text = "a\r\n😀éx";
        assert_eq!(loc.bytes(text).unwrap().source_text(text), "x");
    }
}
