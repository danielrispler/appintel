//! The pack lint: nothing inside an `any_of` subtree may yield a neutral
//! value (`verification.md` section 3.3). It reads each check's declaration
//! and never expands the check.

/// A requirement expression as a pack declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// A named check and whether it declares it can return a neutral value.
    Check {
        name: String,
        neutral_capable: bool,
    },
    AllOf(Vec<Expr>),
    AnyOf(Vec<Expr>),
    When {
        condition: String,
        body: Box<Expr>,
    },
    Unless {
        exception: String,
        body: Box<Expr>,
    },
}

/// One rule violation, naming the offending node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintError {
    pub message: String,
}

/// Every place the expression breaks the rule; empty means it is valid.
pub fn lint(expr: &Expr) -> Vec<LintError> {
    let mut errors = Vec::new();
    walk(expr, false, &mut errors);
    errors
}

fn walk(expr: &Expr, in_any_of: bool, errors: &mut Vec<LintError>) {
    let mut reject = |what: String| {
        if in_any_of {
            errors.push(LintError {
                message: format!("{what} inside any_of"),
            });
        }
    };
    match expr {
        Expr::Check {
            name,
            neutral_capable,
        } => {
            if *neutral_capable {
                reject(format!("check `{name}` can return a neutral value"));
            }
        }
        Expr::AllOf(kids) => kids.iter().for_each(|k| walk(k, in_any_of, errors)),
        Expr::AnyOf(kids) => kids.iter().for_each(|k| walk(k, true, errors)),
        Expr::When { condition, body } => {
            reject(format!("`when` on `{condition}`"));
            walk(body, in_any_of, errors);
        }
        Expr::Unless { exception, body } => {
            reject(format!("`unless` on `{exception}`"));
            walk(body, in_any_of, errors);
        }
    }
}
