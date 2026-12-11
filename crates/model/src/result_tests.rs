//! Truth tables from `verification.md` section 3, written as literals.

use crate::*;
use Applicability as A;
use Cond::{False as F, NeedsReview as N, True as T, Unknown as U};
use Value::Violated as V;
use Value::{Exempt as E, NeedsReview as NR, NotApplicable as NA, Satisfied as S, Unknown as UN};
use std::ops::Not;

fn cov(complete: bool) -> Coverage {
    if complete {
        Coverage::complete("full")
    } else {
        Coverage::incomplete("partial")
    }
}

fn leaf(label: &str, v: Value, complete: bool) -> ReqResult {
    ReqResult::check(label, v, cov(complete))
}

fn cond(label: &str, v: Cond) -> CondResult {
    CondResult::new(label, v, cov(true))
}

#[test]
fn condition_and_table() {
    // Rows and columns in the order T, F, U, N.
    let table = [[T, F, U, N], [F, F, F, F], [U, F, U, U], [N, F, U, N]];
    for (i, a) in Cond::ALL.iter().enumerate() {
        for (j, b) in Cond::ALL.iter().enumerate() {
            assert_eq!(a.and(*b), table[i][j], "{a:?} and {b:?}");
        }
    }
}

#[test]
fn condition_or_table() {
    let table = [[T, T, T, T], [T, F, U, N], [T, U, U, U], [T, N, U, N]];
    for (i, a) in Cond::ALL.iter().enumerate() {
        for (j, b) in Cond::ALL.iter().enumerate() {
            assert_eq!(a.or(*b), table[i][j], "{a:?} or {b:?}");
        }
    }
}

#[test]
fn condition_not_and_laws() {
    assert_eq!([T.not(), F.not(), U.not(), N.not()], [F, T, U, N]);
    for a in Cond::ALL {
        for b in Cond::ALL {
            assert_eq!(a.and(b).not(), a.not().or(b.not()), "De Morgan {a:?} {b:?}");
            assert_eq!(a.or(b).not(), a.not().and(b.not()));
            assert_eq!(a.and(b), b.and(a));
            for c in Cond::ALL {
                assert_eq!(a.and(b).and(c), a.and(b.and(c)));
                assert_eq!(a.or(b).or(c), a.or(b.or(c)));
            }
        }
    }
}

#[test]
fn when_table() {
    // Columns: S, V, UN, NR, NA, E.
    let rows = [
        (T, [S, V, UN, NR, NA, E]),
        (F, [NA, NA, NA, NA, NA, E]),
        (U, [S, UN, UN, UN, NA, E]),
        (N, [S, NR, UN, NR, NA, E]),
    ];
    let bodies = [S, V, UN, NR, NA, E];
    for (c, expected) in rows {
        for (b, want) in bodies.iter().zip(expected) {
            assert_eq!(when_value(c, *b), want, "when({c:?}, {b:?})");
        }
    }
}

#[test]
fn unless_table() {
    let rows = [
        (T, [E, E, E, E, E, E]),
        (F, [S, V, UN, NR, NA, E]),
        (U, [S, UN, UN, UN, NA, E]),
        (N, [S, NR, UN, NR, NA, E]),
    ];
    let bodies = [S, V, UN, NR, NA, E];
    for (e, expected) in rows {
        for (b, want) in bodies.iter().zip(expected) {
            assert_eq!(unless_value(e, *b), want, "unless({e:?}, {b:?})");
        }
    }
}

#[test]
fn nesting_equivalences_hold_for_every_value() {
    for c1 in Cond::ALL {
        for c2 in Cond::ALL {
            for b in Value::ALL {
                assert_eq!(
                    when_value(c1, when_value(c2, b)),
                    when_value(c1.and(c2), b),
                    "when/when {c1:?} {c2:?} {b:?}"
                );
                assert_eq!(
                    unless_value(c1, unless_value(c2, b)),
                    unless_value(c1.or(c2), b),
                    "unless/unless {c1:?} {c2:?} {b:?}"
                );
                assert_eq!(
                    when_value(c1, unless_value(c2, b)),
                    unless_value(c2, when_value(c1, b)),
                    "when/unless {c1:?} {c2:?} {b:?}"
                );
            }
        }
    }
}

fn ranks(order: [Value; 4], vals: &[Value]) -> Value {
    let live: Vec<Value> = vals.iter().copied().filter(|v| !v.is_neutral()).collect();
    if live.is_empty() {
        return if vals.contains(&E) { E } else { NA };
    }
    order.into_iter().find(|o| live.contains(o)).unwrap()
}

fn kids(vals: &[Value]) -> Vec<ReqResult> {
    vals.iter()
        .enumerate()
        .map(|(i, v)| leaf(&format!("k{i}"), *v, true))
        .collect()
}

fn each_combination(len: usize, f: &mut dyn FnMut(&[Value])) {
    let mut cur = Vec::new();
    fn go(len: usize, cur: &mut Vec<Value>, f: &mut dyn FnMut(&[Value])) {
        if cur.len() == len {
            return f(cur);
        }
        for v in Value::ALL {
            cur.push(v);
            go(len, cur, f);
            cur.pop();
        }
    }
    go(len, &mut cur, f);
}

#[test]
fn all_of_over_every_combination_of_up_to_three_children() {
    for len in 1..=3 {
        each_combination(len, &mut |vals| {
            let got = all_of("n", &kids(vals)).value;
            assert_eq!(got, ranks([V, UN, NR, S], vals), "all_of {vals:?}");
        });
    }
}

#[test]
fn any_of_over_every_combination_of_up_to_three_children() {
    for len in 1..=3 {
        each_combination(len, &mut |vals| {
            let got = any_of("n", &kids(vals)).value;
            assert_eq!(got, ranks([S, UN, NR, V], vals), "any_of {vals:?}");
        });
    }
}

#[test]
fn spot_checks_of_the_two_undecided_orders() {
    assert_eq!(all_of("n", &kids(&[NR, UN])).value, UN);
    assert_eq!(any_of("n", &kids(&[NR, UN])).value, UN);
    assert_eq!(all_of("n", &kids(&[S, V, UN])).value, V);
    assert_eq!(any_of("n", &kids(&[V, UN, S])).value, S);
    assert_eq!(any_of("n", &kids(&[V, V])).value, V);
}

#[test]
fn all_neutral_and_mixed_neutral() {
    assert_eq!(all_of("n", &kids(&[NA, NA])).value, NA);
    assert_eq!(all_of("n", &kids(&[NA, E])).value, E);
    assert_eq!(any_of("n", &kids(&[E, E])).value, E);
    assert_eq!(all_of("n", &kids(&[NA, S])).value, S);
    assert_eq!(all_of("n", &kids(&[E, V])).value, V);
    assert_eq!(any_of("n", &kids(&[E, V])).value, V);
    assert_eq!(any_of("n", &kids(&[NA, UN])).value, UN);
}

#[test]
fn applicability_table() {
    // Rows A: T, F, U, N. Columns X: T, F, U, N.
    let table = [
        [A::Exempt, A::Applies, A::Unknown, A::NeedsReview],
        [
            A::Exempt,
            A::NotApplicable,
            A::NotApplicable,
            A::NotApplicable,
        ],
        [A::Exempt, A::Unknown, A::Unknown, A::Unknown],
        [A::Exempt, A::NeedsReview, A::Unknown, A::NeedsReview],
    ];
    for (i, a) in Cond::ALL.iter().enumerate() {
        for (j, x) in Cond::ALL.iter().enumerate() {
            assert_eq!(applicability(*a, *x), table[i][j], "A={a:?} X={x:?}");
        }
    }
}

#[test]
fn deciding_children_at_the_nodes_value() {
    let r = all_of(
        "n",
        &[
            leaf("a", S, true),
            leaf("b", V, true),
            leaf("c", V, true),
            leaf("d", UN, true),
        ],
    );
    assert_eq!(
        (r.value, r.decided_by, r.limited_by),
        (V, vec![1, 2], vec![])
    );
}

#[test]
fn satisfied_is_decided_by_every_non_neutral_child() {
    let r = all_of(
        "n",
        &[leaf("a", S, true), leaf("b", NA, true), leaf("c", S, true)],
    );
    assert_eq!((r.value, r.decided_by), (S, vec![0, 2]));
}

#[test]
fn all_neutral_is_decided_by_the_exempt_children_or_all() {
    let r = all_of("n", &[leaf("a", NA, true), leaf("b", E, true)]);
    assert_eq!(r.decided_by, vec![1]);
    let r = any_of("n", &[leaf("a", NA, true), leaf("b", NA, true)]);
    assert_eq!(r.decided_by, vec![0, 1]);
}

#[test]
fn limited_by_names_non_deciding_children_with_incomplete_coverage() {
    // An incomplete neutral child limits too.
    let r = any_of(
        "n",
        &[
            leaf("a", S, true),
            leaf("b", V, false),
            leaf("c", NA, false),
            leaf("d", V, true),
        ],
    );
    assert_eq!(r.decided_by, vec![0]);
    assert_eq!(r.limited_by, vec![1, 2]);
    // A deciding child with incomplete coverage is not limiting, but the node is incomplete.
    let r = all_of("n", &[leaf("a", V, false)]);
    assert!(r.limited_by.is_empty());
    assert!(!r.coverage.complete);
}

#[test]
fn node_coverage_is_complete_only_when_every_child_is_and_children_keep_their_own() {
    let r = all_of("n", &[leaf("a", S, true), leaf("b", S, false)]);
    assert!(!r.coverage.complete);
    assert_eq!(r.children[0].coverage, Coverage::complete("full"));
    assert_eq!(r.children[1].coverage, Coverage::incomplete("partial"));
    assert!(all_of("n", &[leaf("a", S, true)]).coverage.complete);
}

#[test]
fn node_coverage_lists_what_its_children_listed_once() {
    let listed = |examined: &[&str], not_examined: &[&str]| {
        let mut l = leaf("c", S, true);
        l.coverage.examined = examined.iter().map(|k| (*k).to_owned()).collect();
        l.coverage.not_examined = not_examined.iter().map(|k| (*k).to_owned()).collect();
        l
    };
    let r = all_of(
        "n",
        &[listed(&["a", "b"], &["x"]), listed(&["b", "c"], &[])],
    );
    assert_eq!(r.coverage.examined, ["a", "b", "c"]);
    assert_eq!(r.coverage.not_examined, ["x"]);
}

/// Spec #170: a node names each reason its children gave for what they did
/// not examine once, with the items of every child that gave it.
#[test]
fn node_coverage_merges_its_childrens_gaps_by_reason() {
    let a = cov(false).with_gap(GapReason::FileNotParsed, ["file:x".to_owned()]);
    let b = cov(false)
        .with_gap(
            GapReason::FileNotParsed,
            ["file:y".to_owned(), "file:x".to_owned()],
        )
        .with_gap(GapReason::GuardByReference, []);
    let (a, b) = (ReqResult::check("a", S, a), ReqResult::check("b", S, b));
    let r = all_of("n", &[a, b]);
    assert_eq!(
        r.coverage.gaps,
        [
            Gap {
                reason: GapReason::FileNotParsed,
                items: vec!["file:x".into(), "file:y".into()],
            },
            Gap {
                reason: GapReason::GuardByReference,
                items: vec![],
            },
        ]
    );
    // A gap's items are not examined.
    assert_eq!(r.coverage.not_examined, ["file:x", "file:y"]);
}

#[test]
fn when_and_unless_are_decided_by_guard_and_body() {
    let w = when("w", &cond("g", T), &leaf("b", V, true));
    assert_eq!((w.value, w.decided_by.clone()), (V, vec![0, 1]));
    let u = unless(
        "u",
        &CondResult::new("e", F, cov(false)),
        &leaf("b", S, true),
    );
    assert_eq!(
        (u.value, u.decided_by, u.limited_by),
        (S, vec![0, 1], vec![])
    );
    assert!(!u.coverage.complete);
}

#[test]
fn contradictions_are_carried_up_without_duplicates() {
    let a = leaf("a", S, true).with_contradictions(&["c1", "c2"]);
    let b = leaf("b", S, true).with_contradictions(&["c2"]);
    let r = all_of("n", &[a, b]);
    assert_eq!(r.contradictions, vec!["c1", "c2"]);
}

fn check(name: &str, neutral: bool) -> Expr {
    Expr::Check {
        name: name.into(),
        neutral_capable: neutral,
    }
}

fn when_expr(body: Expr) -> Expr {
    Expr::When {
        condition: "c".into(),
        body: Box::new(body),
    }
}

fn unless_expr(body: Expr) -> Expr {
    Expr::Unless {
        exception: "e".into(),
        body: Box::new(body),
    }
}

#[test]
fn lint_rejects_when_unless_and_neutral_checks_inside_any_of() {
    assert_eq!(
        lint(&Expr::AnyOf(vec![
            check("a", false),
            when_expr(check("b", false))
        ]))
        .len(),
        1
    );
    assert_eq!(
        lint(&Expr::AnyOf(vec![unless_expr(check("b", false))])).len(),
        1
    );
    assert_eq!(
        lint(&Expr::AnyOf(vec![check("a", true), check("b", false)])).len(),
        1
    );
    // Nested deeper, through all_of and another any_of.
    let deep = Expr::AnyOf(vec![Expr::AllOf(vec![Expr::AnyOf(vec![when_expr(
        check("x", false),
    )])])]);
    assert_eq!(lint(&deep).len(), 1);
    // Everything wrong at once is reported once each.
    let all = Expr::AnyOf(vec![
        when_expr(check("n", true)),
        unless_expr(check("m", false)),
    ]);
    assert_eq!(lint(&all).len(), 3);
}

#[test]
fn lint_accepts_the_same_nodes_outside_any_of() {
    let ok = Expr::AllOf(vec![
        when_expr(unless_expr(check("a", true))),
        check("b", true),
        Expr::AnyOf(vec![check("c", false), check("d", false)]),
    ]);
    assert!(lint(&ok).is_empty());
}
