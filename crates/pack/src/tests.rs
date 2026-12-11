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
text:
  - provision: \"32(1)\"
    quote: A quoted passage.
    attribution: Regulation (EU) 2016/679, CC BY 4.0
covers: [A part.]
excludes: [Another part.]
applicability:
  conditions: [scope_declared]
  exceptions: []
facets:
  technical:
{technical}
claim_types_needed: [calls_endpoint]
checks:
{checks}measures:
  - text: A measure.
    source: ours
guidance:
  - authority: EDPB
    title: A guideline
human_decisions: [judgement]"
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

mod shipped_pack {
    use crate::{Requirement, Tree, requirements, validate::check};

    fn find(id: &str) -> &'static Requirement {
        requirements()
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("{id} is in the pack"))
    }

    fn applicability(id: &str) -> (Vec<&'static str>, Vec<&'static str>) {
        let tree = &find(id).applicability;
        (
            tree.conditions.iter().map(String::as_str).collect(),
            tree.exceptions.iter().map(String::as_str).collect(),
        )
    }

    #[test]
    fn the_pack_holds_the_five_requirements() {
        let mut ids: Vec<&str> = requirements().iter().map(|r| r.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["gdpr-12", "gdpr-13", "gdpr-3", "gdpr-6", "gdpr-9"]);
    }

    #[test]
    fn every_requirement_is_an_unreviewed_draft() {
        for r in requirements() {
            assert_eq!(r.review, "unreviewed draft", "{}", r.id);
        }
    }

    #[test]
    fn the_applicability_trees_are_the_approved_ones() {
        let gate = vec!["scope_declared", "processes_personal_data"];
        assert_eq!(applicability("gdpr-3"), (gate.clone(), vec![]));
        assert_eq!(
            applicability("gdpr-6"),
            (
                gate.clone(),
                vec![
                    "exception_recorded(\"13(4)\")",
                    "exception_recorded(\"14(5)\")"
                ]
            )
        );
        assert_eq!(
            applicability("gdpr-9"),
            (gate.clone(), vec!["exception_recorded(\"17(3)\")"])
        );
        assert_eq!(applicability("gdpr-12"), (gate.clone(), vec![]));
        assert_eq!(applicability("gdpr-13"), (gate, vec![]));
    }

    #[test]
    fn every_requirement_carries_every_section_1_field() {
        for r in requirements() {
            let id = &r.id;
            assert!(!r.provisions.is_empty(), "{id} provisions");
            assert!(
                !r.text.is_empty()
                    && r.text
                        .iter()
                        .all(|t| !t.quote.is_empty() && !t.attribution.is_empty()),
                "{id} text"
            );
            assert!(!r.covers.is_empty(), "{id} covers");
            assert!(!r.excludes.is_empty(), "{id} excludes");
            assert!(!r.claim_types_needed.is_empty(), "{id} claim types");
            assert!(
                !r.measures.is_empty() && r.measures.iter().all(|m| !m.source.is_empty()),
                "{id} measures"
            );
            assert!(!r.guidance.is_empty(), "{id} guidance");
            assert!(!r.human_decisions.is_empty(), "{id} human decisions");
            assert!(!r.facets.is_empty(), "{id} facets");
        }
    }

    fn checks_of<'a>(tree: &'a Tree, out: &mut Vec<&'a str>) {
        match tree {
            Tree::Check(name) => out.push(name),
            Tree::AllOf(kids) | Tree::AnyOf(kids) => kids.iter().for_each(|k| checks_of(k, out)),
            Tree::When { body, .. } | Tree::Unless { body, .. } => checks_of(body, out),
        }
    }

    #[test]
    fn every_declared_check_is_used_and_every_used_check_declared() {
        for r in requirements() {
            let mut used = Vec::new();
            r.facets.values().for_each(|t| checks_of(t, &mut used));
            for name in &used {
                assert!(
                    r.checks.contains_key(*name),
                    "{} uses undeclared {name}",
                    r.id
                );
            }
            for name in r.checks.keys() {
                assert!(
                    used.contains(&name.as_str()),
                    "{} declares unused {name}",
                    r.id
                );
            }
        }
    }

    #[test]
    fn the_section_4_2_rows_are_declared_with_their_shapes() {
        let shape = |id: &str, name: &str| format!("{:?}", find(id).checks[name].shape);
        assert_eq!(shape("gdpr-9", "erasure_reaches_datastores"), "Inventory");
        assert_eq!(shape("gdpr-12", "transport_encryption"), "Path");
        assert_eq!(shape("gdpr-12", "no_personal_data_in_logs"), "Path");
        assert_eq!(shape("gdpr-13", "transfer_status_established"), "Inventory");
        assert_eq!(shape("gdpr-6", "recipients_stated_in_notice"), "Inventory");
        assert_eq!(shape("gdpr-3", "retention_mechanism"), "Inventory");
    }

    #[test]
    fn a_declared_check_without_implementation_is_unknown_not_implemented() {
        let run = appintel_store::Run {
            id: "r".into(),
            snapshot: appintel_store::Snapshot {
                repository: "repo".into(),
                revision: "rev".into(),
            },
            started_at: String::new(),
            analyser_fingerprint: String::new(),
            entities: Default::default(),
            claims: vec![],
            coverage: Default::default(),
            questions: Default::default(),
        };
        let inputs = crate::Inputs {
            run: &run,
            catalogue: crate::Catalogue::embedded(),
            stale_entries: &Default::default(),
            decisions: &Default::default(),
        };
        let ctx = crate::Ctx {
            inputs: &inputs,
            resolution: crate::Resolution::new(&run),
            run: run.clone(),
            questions: Default::default(),
        };
        // An id no pack declares, so the fallback is tested whatever is
        // implemented later.
        let at = crate::At {
            ctx: &ctx,
            requirement: find("gdpr-12"),
        };
        let result = crate::check("a_check_no_pack_declares", &at);
        assert_eq!(result.value, crate::Value::Unknown);
        assert!(result.coverage.statement.contains("check not implemented"));
    }

    #[test]
    fn the_schema_requires_the_section_1_fields() {
        let schema = include_str!("../schema/requirement.schema.json");
        let text =
            include_str!("../requirements/gdpr-3.yaml").replace("\nmeasures:", "\nmeasurez:");
        assert!(check(schema, &[("gdpr-3.yaml".into(), text)]).is_err());
    }
}
