use crate::validate::check;

const SCHEMA: &str = include_str!("../schema/requirement.schema.json");

fn requirement(technical: &str, checks: &str) -> String {
    format!(
        "id: gdpr-99
title: A test requirement
review: unreviewed draft
provisions:
  - article: \"32(1)\"
    celex: 32016R0679
applicability:
  conditions: [scope_declared]
  exceptions: []
facets:
  technical:
{technical}
checks:
{checks}"
    )
}

const PATH_CHECK: &str = "  transport_encryption:
    shape: path
    neutral_capable: false
    acceptance_criterion: Every discovered path is encrypted.
";

fn errors(text: &str) -> Vec<String> {
    check(SCHEMA, &[("gdpr-99.yaml".into(), text.into())]).unwrap_err()
}

#[test]
fn a_valid_requirement_passes() {
    let pack = check(
        SCHEMA,
        &[(
            "gdpr-99.yaml".into(),
            requirement("    check: transport_encryption", PATH_CHECK),
        )],
    )
    .unwrap();
    assert_eq!(pack[0]["id"], "gdpr-99");
}

#[test]
fn a_requirement_breaking_the_schema_fails() {
    let text =
        requirement("    check: transport_encryption", PATH_CHECK).replace("review", "rating");
    let errors = errors(&text);
    assert!(errors[0].starts_with("gdpr-99.yaml:"), "{errors:?}");
}

#[test]
fn a_check_with_an_unknown_shape_fails_the_schema() {
    let text = requirement(
        "    check: transport_encryption",
        &PATH_CHECK.replace("shape: path", "shape: maybe"),
    );
    assert_eq!(errors(&text).len(), 1);
}

#[test]
fn a_when_inside_any_of_fails_the_lint() {
    let technical = "    any_of:
      - check: transport_encryption
      - when:
          condition: scope_declared
          body:
            check: transport_encryption";
    let errors = errors(&requirement(technical, PATH_CHECK));
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`when` on `scope_declared` inside any_of")),
        "{errors:?}"
    );
}

#[test]
fn a_neutral_capable_check_inside_any_of_fails_the_lint() {
    let technical = "    any_of:
      - check: transport_encryption
      - check: datastores_encrypted";
    let checks = format!(
        "{PATH_CHECK}  datastores_encrypted:
    shape: inventory
    neutral_capable: true
    acceptance_criterion: Every eligible datastore is encrypted.
"
    );
    let errors = errors(&requirement(technical, &checks));
    assert!(
        errors
            .iter()
            .any(|e| e.contains("check `datastores_encrypted` can return a neutral value")),
        "{errors:?}"
    );
}

#[test]
fn a_facet_naming_an_undeclared_check_fails() {
    let errors = errors(&requirement("    check: missing_check", PATH_CHECK));
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`missing_check` is not declared")),
        "{errors:?}"
    );
}

#[test]
fn two_requirements_with_one_id_fail() {
    let text = requirement("    check: transport_encryption", PATH_CHECK);
    let errors = check(
        SCHEMA,
        &[("a.yaml".into(), text.clone()), ("b.yaml".into(), text)],
    )
    .unwrap_err();
    assert!(errors.iter().any(|e| e.contains("gdpr-99")), "{errors:?}");
}

#[test]
fn malformed_yaml_fails() {
    assert_eq!(errors("id: [unclosed").len(), 1);
}
