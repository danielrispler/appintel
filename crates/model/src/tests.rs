use super::*;
use serde_json::json;

#[test]
fn seven_fact_classes_round_trip_with_e2_keys_and_a_stored_locator() {
    let unit = json!({"path":"a.ts","start_byte":1,"end_byte":5,"sl":1,"sc":2,
                      "el":1,"ec":6,"content_sha256":"81f52337ebb4cb1669bb802c708807dde0519d15cb102a6313d26ad5cd821713"});
    for (class, key, attrs) in [
        (
            "route_handler",
            json!({"framework":"next_app","method":"GET","path":"/users"}),
            json!({}),
        ),
        ("server_action", json!({"name":"SaveUser"}), json!({})),
        (
            "orm_site",
            json!({"orm":"prisma","model":"User","op":"read"}),
            json!({}),
        ),
        ("env_key", json!({"name":"API_URL"}), json!({})),
        (
            "outbound_call",
            json!({"client":"fetch","package":"","operation":""}),
            json!({"target_route":"external","method":"GET"}),
        ),
        (
            "call_edge",
            json!({"target":"repo:b.ts#save"}),
            json!({"edge_scope":"cross_file"}),
        ),
        (
            "import_resolution",
            json!({"target":"ext:express"}),
            json!({}),
        ),
    ] {
        let row = json!({"repo":"fixture","unit":unit,"class":class,"key":key,"attrs":attrs});
        let fact: Fact = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(serde_json::to_value(fact).unwrap(), row);
    }
}

#[test]
fn unresolved_fields_survive_storage_and_empty_fetch_fields_are_resolved() {
    let key = FactKey::OrmSite {
        orm: Orm::Prisma,
        model: KeyField::unresolved(),
        op: OrmOperation::Read,
    };
    let value = serde_json::to_value(&key).unwrap();
    assert_eq!(value["key"]["model"], "unresolved");
    assert!(
        !serde_json::from_value::<FactKey>(value)
            .unwrap()
            .is_resolved()
    );
    assert!(
        FactKey::OutboundCall {
            client: Client::Fetch,
            package: "".into(),
            operation: "".into()
        }
        .is_resolved()
    );
    assert!(!FactKey::EnvKey { name: "".into() }.is_resolved());
    assert!(
        serde_json::from_value::<FactKey>(json!({"class":"orm_site",
        "key":{"orm":"drizzle","op":"read"}}))
        .is_err()
    );
}

#[test]
fn call_edge_population_comes_from_the_target_and_callers_path() {
    for (target, scope) in [
        ("repo:src/a.ts#f", Some(EdgeScope::SameFile)),
        ("repo:src/b.ts#f", Some(EdgeScope::CrossFile)),
        ("ext:pkg#f", Some(EdgeScope::External)),
        ("unresolved", None),
    ] {
        let key = FactKey::CallEdge {
            target: target.into(),
        };
        assert_eq!(key.edge_scope("src/a.ts"), scope);
    }
}

#[test]
fn parse_manifest_round_trips_every_e2_status() {
    for (wire, status) in [
        ("parsed", ParseStatus::Parsed),
        ("parse_error", ParseStatus::ParseError),
        ("excluded", ParseStatus::Excluded),
    ] {
        let row = json!({"repo":"demo","path":"src/page.tsx","status":wire});
        let record: ParseManifestRecord = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(record.status, status);
        assert_eq!(serde_json::to_value(record).unwrap(), row);
    }
}

#[test]
fn locator_uses_half_open_bytes_and_e2_unicode_coordinates() {
    let source = "headé\r\n😀x\n";
    let locator = Locator::from_source("src/a.ts", source, 4..13).unwrap();
    assert_eq!(
        locator.content_sha256,
        "103dd6fc9264957ea0c9be3dc9bc80649d1ad77935f6582d7b4a49bc8d72606f"
    );
    assert_eq!((locator.start_byte, locator.end_byte), (4, 13));
    assert_eq!(
        (locator.sl, locator.sc, locator.el, locator.ec),
        (1, 5, 2, 3)
    );
    assert!(Locator::from_source("src/a.ts", source, 5..13).is_none());
    assert!(Locator::from_source("src/a.ts", source, 4..4).is_none());
}

#[cfg(unix)]
#[test]
fn security_12_invalid_locators_are_dropped_and_recorded() {
    use std::{collections::BTreeMap, fs};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir_all(root.join("src")).unwrap();
    for path in [
        root.join("src/a.ts"),
        root.join("missing.ts"),
        dir.path().join("outside.ts"),
    ] {
        fs::write(path, "abc\n").unwrap();
    }
    let manifest = BTreeMap::from([(
        "src/a.ts".into(),
        "edeaaff3f1774ad2888673770c6d64097e391bc362d7d6fb34982ddf0efd18cb".into(),
    )]);
    let valid = Locator::from_source("src/a.ts", "abc\n", 0..3).unwrap();
    let mut validator = LocatorValidator::new(&root, &manifest).unwrap();
    assert_eq!(validator.read(&valid).as_deref(), Some("abc"));
    assert!(validator.dropped().is_empty());

    for (bad, reason) in [
        (
            Locator {
                path: "../outside.ts".into(),
                ..valid.clone()
            },
            DropReason::UnsafePath,
        ),
        (
            Locator {
                path: "missing.ts".into(),
                ..valid.clone()
            },
            DropReason::NotInManifest,
        ),
        (
            Locator {
                end_byte: 5,
                ..valid.clone()
            },
            DropReason::InvalidRange,
        ),
        (
            Locator {
                content_sha256: "0".repeat(64),
                ..valid.clone()
            },
            DropReason::HashMismatch,
        ),
    ] {
        assert_eq!(validator.read(&bad), None);
        let drop = validator.dropped().last().unwrap();
        assert_eq!((&drop.locator, drop.reason), (&bad, reason));
    }
    assert_eq!(validator.dropped().len(), 4);
}

#[cfg(unix)]
#[test]
fn matching_range_in_a_changed_unit_is_dropped() {
    let root = tempfile::tempdir().unwrap();
    let locator = Locator::from_source("a.ts", "abc\n", 0..3).unwrap();
    let manifest = std::collections::BTreeMap::from([("a.ts".into(), content_sha256(b"abc\n"))]);
    std::fs::write(root.path().join("a.ts"), "abc\nchanged").unwrap();
    let mut validator = LocatorValidator::new(root.path(), &manifest).unwrap();
    assert_eq!(validator.read(&locator), None);
    assert_eq!(validator.dropped()[0].reason, DropReason::HashMismatch);
}

#[test]
fn locator_creation_requires_a_repository_relative_path() {
    for path in [
        "/outside.ts",
        "../outside.ts",
        "src/../outside.ts",
        "",
        "./file.ts",
        "a\0b.ts",
    ] {
        assert!(Locator::from_source(path, "a", 0..1).is_none(), "{path:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_manifest_entry_cannot_redirect_a_locator_through_a_symlink() {
    use std::{collections::BTreeMap, fs, os::unix::fs::symlink};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("repo");
    let outside = fixture.path().join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("a.ts"), "abc").unwrap();
    symlink(outside.join("a.ts"), root.join("link.ts")).unwrap();
    symlink(&outside, root.join("dir")).unwrap();

    let manifest = BTreeMap::from([
        ("link.ts".into(), content_sha256(b"abc")),
        ("dir/a.ts".into(), content_sha256(b"abc")),
    ]);
    let mut validator = LocatorValidator::new(&root, &manifest).unwrap();
    for path in manifest.keys() {
        let locator = Locator::from_source(path, "abc", 0..3).unwrap();
        assert_eq!(validator.read(&locator), None);
        assert_eq!(
            validator.dropped().last().unwrap().reason,
            DropReason::UnsafePath
        );
    }
}

#[cfg(unix)]
#[test]
fn a_valid_hash_cannot_authorize_inconsistent_line_or_byte_ranges() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.ts"), "a😀\nz").unwrap();
    let locator = Locator::from_source("a.ts", "a😀\nz", 1..6).unwrap();
    let manifest =
        std::collections::BTreeMap::from([("a.ts".into(), content_sha256("a😀\nz".as_bytes()))]);
    let mut validator = LocatorValidator::new(root.path(), &manifest).unwrap();
    assert_eq!(validator.read(&locator).as_deref(), Some("😀\n"));
    for bad in [
        Locator {
            el: 1,
            ..locator.clone()
        },
        Locator {
            sc: 0,
            ..locator.clone()
        },
        Locator {
            end_byte: 4,
            ..locator.clone()
        },
        Locator {
            start_byte: usize::MAX,
            ..locator
        },
    ] {
        assert_eq!(validator.read(&bad), None);
        assert_eq!(
            validator.dropped().last().unwrap().reason,
            DropReason::InvalidRange
        );
    }
}

fn stored_unit() -> serde_json::Value {
    json!({"path":"app/api/users/route.ts","start_byte":0,"end_byte":4,"sl":1,"sc":1,
           "el":1,"ec":5,"content_sha256":"81f52337ebb4cb1669bb802c708807dde0519d15cb102a6313d26ad5cd821713"})
}

#[test]
fn a_fact_round_trips_with_its_enclosing_function_and_without_one() {
    let with = json!({"repo":"fixture","unit":stored_unit(),
        "function":{"repo":"fixture","path":"app/api/users/route.ts","symbol":"POST"},
        "class":"orm_site","key":{"orm":"prisma","model":"User","op":"delete"},"attrs":{}});
    let fact: Fact = serde_json::from_value(with.clone()).unwrap();
    assert_eq!(
        fact.function,
        Some(FunctionKey {
            repo: "fixture".into(),
            path: "app/api/users/route.ts".into(),
            symbol: "POST".into(),
        })
    );
    assert_eq!(serde_json::to_value(fact).unwrap(), with);

    // Module-level code has no enclosing function, and the stored form has
    // no `function` field at all, exactly as M1 wrote it.
    let without = json!({"repo":"fixture","unit":stored_unit(),
        "class":"env_key","key":{"name":"API_URL"},"attrs":{}});
    let fact: Fact = serde_json::from_value(without.clone()).unwrap();
    assert_eq!(fact.function, None);
    assert_eq!(serde_json::to_value(fact).unwrap(), without);
}

/// A cached M1 extraction result is the JSON of `(facts, parse manifest)`,
/// written before facts had an enclosing function. It still reads back, and
/// writes back byte for byte, so the cache needs no invalidation.
#[test]
fn a_cached_m1_extraction_result_still_deserialises() {
    let m1 = r#"[[{"repo":"/tmp/app","unit":{"path":"lib/users.ts","start_byte":56,"end_byte":82,"sl":3,"sc":10,"el":3,"ec":36,"content_sha256":"0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0"},"class":"orm_site","key":{"orm":"prisma","model":"User","op":"create"},"attrs":{"call_end":101}}],[{"repo":"/tmp/app","path":"lib/users.ts","status":"parsed"}]]"#;
    let (facts, parsed): (Vec<Fact>, Vec<ParseManifestRecord>) = serde_json::from_str(m1).unwrap();
    assert_eq!(facts[0].function, None);
    assert_eq!(parsed[0].status, ParseStatus::Parsed);
    assert_eq!(serde_json::to_string(&(facts, parsed)).unwrap(), m1);
}

#[test]
fn m2_fact_classes_round_trip_with_their_keys() {
    for (class, key) in [
        (
            "log_sink",
            json!({"library":"opentelemetry","operation":"setAttribute"}),
        ),
        (
            "middleware",
            json!({"framework":"next_app","matchers":["/dashboard/:path*","/api/:path*"]}),
        ),
        (
            "access_guard",
            json!({"package":"next-auth","operation":"getServerSession"}),
        ),
        (
            "data_field",
            json!({"orm":"drizzle","container":"users","path":"$.email"}),
        ),
        ("redaction", json!({"kind":"email"})),
        (
            "compose_service",
            json!({"name":"db","image":"postgres:16"}),
        ),
        (
            "datasource",
            json!({"orm":"prisma","name":"db","provider":"postgresql","env":"DATABASE_URL"}),
        ),
        ("workspace_package", json!({"name":"@acme/web"})),
        (
            "package_dependency",
            json!({"purl":"pkg:npm/%40prisma/client"}),
        ),
    ] {
        let row = json!({"repo":"fixture","unit":stored_unit(),
            "function":{"repo":"fixture","path":"app/api/users/route.ts","symbol":"POST"},
            "class":class,"key":key,"attrs":{}});
        let fact: Fact = serde_json::from_value(row.clone()).unwrap();
        assert!(fact.key.is_resolved(), "{class}");
        assert_eq!(serde_json::to_value(fact).unwrap(), row);
    }
}

#[test]
fn m2_fact_classes_with_an_unknown_field_are_unresolved() {
    for key in [
        json!({"class":"log_sink","key":{"library":"unresolved","operation":"info"}}),
        json!({"class":"middleware","key":{"framework":"next_app","matchers":["unresolved"]}}),
        json!({"class":"access_guard","key":{"package":"next-auth","operation":"unresolved"}}),
        json!({"class":"data_field","key":{"orm":"prisma","container":"User","path":"unresolved"}}),
        json!({"class":"redaction","key":{"kind":""}}),
        json!({"class":"compose_service","key":{"name":"unresolved","image":""}}),
        json!({"class":"datasource","key":{"orm":"prisma","name":"db","provider":"unresolved","env":"DATABASE_URL"}}),
        json!({"class":"workspace_package","key":{"name":"unresolved"}}),
        json!({"class":"package_dependency","key":{"purl":"unresolved"}}),
    ] {
        let parsed: FactKey = serde_json::from_value(key.clone()).unwrap();
        assert!(!parsed.is_resolved(), "{key}");
    }
    // A Next.js middleware without a matcher runs on every route.
    assert!(
        FactKey::Middleware {
            framework: Framework::NextApp,
            matchers: Vec::new(),
        }
        .is_resolved()
    );
    // A nested package root whose manifest names no package; that is known.
    assert!(FactKey::WorkspacePackage { name: "".into() }.is_resolved());
    // A compose service that only builds has no image; that is known.
    assert!(
        FactKey::ComposeService {
            name: "web".into(),
            image: "".into(),
        }
        .is_resolved()
    );
}

#[test]
fn entity_kinds_keep_m1_names_and_add_the_m2_and_m3_kinds() {
    for (kind, wire) in [
        (EntityKind::File, "file"),
        (EntityKind::Symbol, "symbol"),
        (EntityKind::ExternalSymbol, "external_symbol"),
        (EntityKind::Flow, "flow"),
        (EntityKind::SinkSite, "sink_site"),
        (EntityKind::Function, "function"),
        (EntityKind::Endpoint, "endpoint"),
        (EntityKind::Service, "service"),
        (EntityKind::Datastore, "datastore"),
        (EntityKind::ExternalHost, "external_host"),
        (EntityKind::Package, "package"),
        (EntityKind::DataField, "data_field"),
        (EntityKind::ThirdParty, "third_party"),
        // Pack-owned kinds are namespaced (model section 1).
        (
            EntityKind::GdprProcessingActivity,
            "gdpr:processing_activity",
        ),
    ] {
        assert_eq!(kind.as_str(), wire);
        assert_eq!(serde_json::to_value(kind).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<EntityKind>(json!(wire)).unwrap(),
            kind
        );
    }
}

#[test]
fn datastore_types_are_the_model_section_1_types() {
    for (kind, wire) in [
        (DatastoreType::Relational, "relational"),
        (DatastoreType::Document, "document"),
        (DatastoreType::KeyValue, "key_value"),
        (DatastoreType::ObjectStore, "object_store"),
        (DatastoreType::FileVolume, "file_volume"),
        (DatastoreType::SearchIndex, "search_index"),
    ] {
        assert_eq!(kind.as_str(), wire);
        assert_eq!(serde_json::to_value(kind).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<DatastoreType>(json!(wire)).unwrap(),
            kind
        );
    }
}

#[test]
fn m3_fact_classes_round_trip_with_their_keys() {
    for (class, key) in [
        (
            "cascade_relation",
            json!({"orm":"prisma","container":"Post","field":"$.author","references":"User"}),
        ),
        (
            "tls_verification_disabled",
            json!({"setting":"rejectUnauthorized"}),
        ),
        (
            "log_field_access",
            json!({"library":"pino","operation":"info","path":"$.email"}),
        ),
        (
            "schedule",
            json!({"scheduler":"node_cron","expression":"0 3 * * *","target":"repo:jobs/purge.ts#purge"}),
        ),
        (
            "expiry_setting",
            json!({"package":"ioredis","operation":"set","seconds":"3600"}),
        ),
        (
            "client_region",
            json!({"package":"@aws-sdk/client-s3","region":"eu-central-1"}),
        ),
    ] {
        let row = json!({"repo":"fixture","unit":stored_unit(),
            "function":{"repo":"fixture","path":"app/api/users/route.ts","symbol":"POST"},
            "class":class,"key":key,"attrs":{}});
        let fact: Fact = serde_json::from_value(row.clone()).unwrap();
        assert!(fact.key.is_resolved(), "{class}");
        assert_eq!(serde_json::to_value(fact).unwrap(), row);
    }
    // A Vercel cron names the route it requests, not a function.
    let vercel: FactKey = serde_json::from_value(json!({"class":"schedule",
        "key":{"scheduler":"vercel_cron","expression":"0 0 * * *","target":"/api/cron/purge"}}))
    .unwrap();
    assert!(vercel.is_resolved());
}

/// A cached M2 extraction result, with enclosing functions, M2 fact classes
/// and SDK attributes, reads back and writes back byte for byte after the M3
/// classes were added, so M2 caches need no invalidation.
#[test]
fn a_cached_m2_extraction_result_still_deserialises() {
    let m2 = r#"[[{"repo":"github.com/acme/shop","unit":{"path":"lib/users.ts","start_byte":56,"end_byte":82,"sl":3,"sc":10,"el":3,"ec":36,"content_sha256":"0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0"},"function":{"repo":"github.com/acme/shop","path":"lib/users.ts","symbol":"removeUser"},"class":"orm_site","key":{"orm":"prisma","model":"User","op":"delete"},"attrs":{"call_end":101,"call_excludes":[[70,80]]}},{"repo":"github.com/acme/shop","unit":{"path":"lib/mail.ts","start_byte":10,"end_byte":30,"sl":1,"sc":11,"el":1,"ec":31,"content_sha256":"0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0"},"function":{"repo":"github.com/acme/shop","path":"lib/mail.ts","symbol":"send"},"class":"outbound_call","key":{"client":"sdk","package":"@aws-sdk/client-ses","operation":"send"},"attrs":{"data_transfer":true,"sdk_level":"direct"}},{"repo":"github.com/acme/shop","unit":{"path":"prisma/schema.prisma","start_byte":20,"end_byte":25,"sl":2,"sc":3,"el":2,"ec":8,"content_sha256":"0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0"},"class":"data_field","key":{"orm":"prisma","container":"User","path":"$.email"},"attrs":{}}],[{"repo":"github.com/acme/shop","path":"lib/users.ts","status":"parsed"}]]"#;
    let read: (Vec<Fact>, Vec<ParseManifestRecord>) = serde_json::from_str(m2).unwrap();
    assert_eq!(read.0.len(), 3);
    assert_eq!(serde_json::to_string(&read).unwrap(), m2);
}

#[test]
fn m3_fact_classes_with_an_unknown_field_are_unresolved() {
    for key in [
        json!({"class":"cascade_relation","key":{"orm":"unresolved","container":"Post","field":"$.author","references":"User"}}),
        json!({"class":"cascade_relation","key":{"orm":"drizzle","container":"posts","field":"$.authorId","references":"unresolved"}}),
        json!({"class":"tls_verification_disabled","key":{"setting":"unresolved"}}),
        json!({"class":"log_field_access","key":{"library":"console","operation":"log","path":"unresolved"}}),
        json!({"class":"schedule","key":{"scheduler":"unresolved","expression":"0 3 * * *","target":"repo:jobs/purge.ts#purge"}}),
        json!({"class":"schedule","key":{"scheduler":"cron","expression":"unresolved","target":"repo:jobs/purge.ts#purge"}}),
        json!({"class":"schedule","key":{"scheduler":"cron","expression":"0 3 * * *","target":"unresolved"}}),
        json!({"class":"expiry_setting","key":{"package":"redis","operation":"expire","seconds":"unresolved"}}),
        json!({"class":"client_region","key":{"package":"@aws-sdk/client-s3","region":"unresolved"}}),
    ] {
        let parsed: FactKey = serde_json::from_value(key.clone()).unwrap();
        assert!(!parsed.is_resolved(), "{key}");
    }
}
