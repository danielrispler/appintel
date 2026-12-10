use super::*;
use serde_json::json;

const NOTICE: &str = "# Privacy notice\n\nWe share data with Stripe, Inc. for payments.\n";

fn quote(text: &str, passage: &str) -> DocumentLocator {
    let start = text.find(passage).unwrap();
    DocumentLocator {
        document_sha256: content_sha256(text.as_bytes()),
        start_byte: start,
        end_byte: start + passage.len(),
        quote_sha256: content_sha256(passage.as_bytes()),
    }
}

#[test]
fn a_document_locator_reads_back_its_quote_from_the_supplied_file_by_hash() {
    let locator = quote(NOTICE, "Stripe, Inc.");
    assert_eq!(
        locator.read_back(Some(NOTICE.as_bytes())).as_deref(),
        Ok("Stripe, Inc.")
    );
    assert_eq!(locator.read_back(None), Err(DropReason::SourceUnavailable));
    let edited = NOTICE.replace("payments", "billing");
    assert_eq!(
        locator.read_back(Some(edited.as_bytes())),
        Err(DropReason::HashMismatch)
    );
    for (start_byte, end_byte) in [(5, 5), (5, 4), (5, NOTICE.len() + 1)] {
        let bad = DocumentLocator {
            start_byte,
            end_byte,
            ..locator.clone()
        };
        assert_eq!(
            bad.read_back(Some(NOTICE.as_bytes())),
            Err(DropReason::InvalidRange)
        );
    }
    let wrong_quote = DocumentLocator {
        quote_sha256: content_sha256(b"Adyen"),
        ..locator
    };
    assert_eq!(
        wrong_quote.read_back(Some(NOTICE.as_bytes())),
        Err(DropReason::HashMismatch)
    );
}

#[test]
fn a_declaration_locator_reads_back_the_stored_item_listed_in_its_context_version() {
    let item = "{\"recipient\":\"Stripe\",\"role\":\"processor\"}";
    let item_hash = content_sha256(item.as_bytes());
    let locator = DeclarationLocator {
        item_hash: item_hash.clone(),
        context_version: "v1".into(),
    };
    let manifest = [content_sha256(b"other"), item_hash.clone()];
    assert_eq!(
        locator.read_back(Some(&manifest), Some(item)).as_deref(),
        Ok(item)
    );
    // The version is not held, or the store lost the item's content.
    assert_eq!(
        locator.read_back(None, Some(item)),
        Err(DropReason::SourceUnavailable)
    );
    assert_eq!(
        locator.read_back(Some(&manifest), None),
        Err(DropReason::SourceUnavailable)
    );
    // The item is held but belongs to another version.
    assert_eq!(
        locator.read_back(Some(&manifest[..1]), Some(item)),
        Err(DropReason::NotInManifest)
    );
}

#[test]
fn a_catalogue_locator_reads_back_its_entry_from_the_loaded_catalogue() {
    let loaded = content_sha256(b"catalogue v1");
    let entry = ("stripe", "Stripe, Inc.");
    let locator = CatalogueLocator {
        catalogue_sha256: loaded.clone(),
        entry_id: "stripe".into(),
    };
    assert_eq!(locator.read_back(&loaded, Some(&entry)), Ok(&entry));
    // The entry was removed from the loaded catalogue.
    assert_eq!(
        locator.read_back::<()>(&loaded, None),
        Err(DropReason::NotInManifest)
    );
    // Another catalogue is loaded: its entry may say something else.
    assert_eq!(
        locator.read_back(&content_sha256(b"catalogue v2"), Some(&entry)),
        Err(DropReason::HashMismatch)
    );
}

#[test]
fn a_code_locator_keeps_its_m2_wire_shape_and_the_others_are_tagged_by_kind() {
    // As M1 and M2 stored and exported it: the bare code locator, no tag.
    let m2 = json!({"path":"a.ts","start_byte":1,"end_byte":5,"sl":1,"sc":2,"el":1,"ec":6,
                    "content_sha256":"81f52337ebb4cb1669bb802c708807dde0519d15cb102a6313d26ad5cd821713"});
    let code: EvidenceLocator = serde_json::from_value(m2.clone()).unwrap();
    assert_eq!(
        code.as_code().map(|l| (l.path.as_str(), l.start_byte)),
        Some(("a.ts", 1))
    );
    assert_eq!(serde_json::to_value(&code).unwrap(), m2);

    for (locator, wire) in [
        (
            EvidenceLocator::Declaration(DeclarationLocator {
                item_hash: "i".into(),
                context_version: "v".into(),
            }),
            json!({"kind":"declaration","item_hash":"i","context_version":"v"}),
        ),
        (
            EvidenceLocator::Document(DocumentLocator {
                document_sha256: "d".into(),
                start_byte: 3,
                end_byte: 9,
                quote_sha256: "q".into(),
            }),
            json!({"kind":"document","document_sha256":"d","start_byte":3,"end_byte":9,
                   "quote_sha256":"q"}),
        ),
        (
            EvidenceLocator::Catalogue(CatalogueLocator {
                catalogue_sha256: "c".into(),
                entry_id: "stripe".into(),
            }),
            json!({"kind":"catalogue","catalogue_sha256":"c","entry_id":"stripe"}),
        ),
    ] {
        assert_eq!(serde_json::to_value(&locator).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<EvidenceLocator>(wire).unwrap(),
            locator
        );
        assert_eq!(locator.as_code(), None);
    }

    for bad in [
        json!({"kind":"runtime","trace":"t"}),
        json!({"kind":"code","path":"a.ts"}),
        json!({"kind":"document","document_sha256":"d"}),
        json!({"path":"a.ts"}),
    ] {
        assert!(
            serde_json::from_value::<EvidenceLocator>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn every_origin_of_decision_0002_has_its_stored_name() {
    let names = [
        (Origin::StaticObservation, "static_observation"),
        (Origin::RuntimeObservation, "runtime_observation"),
        (Origin::UserDeclaration, "user_declaration"),
        (Origin::Documented, "documented"),
        (Origin::AiInference, "ai_inference"),
    ];
    for (origin, name) in names {
        assert_eq!(origin.as_str(), name);
        assert_eq!(name.parse::<Origin>(), Ok(origin));
        assert_eq!(serde_json::to_value(origin).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<Origin>(json!(name)).unwrap(),
            origin
        );
    }
    assert!("static".parse::<Origin>().is_err());
}

#[test]
fn a_document_offset_inside_a_character_is_an_invalid_range() {
    let text = "Empfänger: Stripe\n";
    let locator = quote(text, "Empfänger");
    let split = DocumentLocator {
        end_byte: locator.start_byte + 5,
        ..locator
    };
    assert_eq!(
        split.read_back(Some(text.as_bytes())),
        Err(DropReason::InvalidRange)
    );
}
