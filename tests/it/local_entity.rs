//! Browser-stored entities: `[persistent: x, browser]` declares the rows live in
//! the browser, and `instances [ … ]` writes out the rows the entity starts with.
//! The retired `local` and `mock` header words are lowering errors with a fix-it.

use orbital_core_base::schema::{EntityDefinition, EntityRef, OrbitalSchema, SExpression};
use orbital_lolo::{format_program, parse_and_lower_str, parse_str};

fn primary(schema: &OrbitalSchema) -> &EntityDefinition {
    match &schema.orbitals[0].entity {
        EntityRef::Inline(def) => def,
        other => panic!("inline entity expected, got {other:?}"),
    }
}

fn program(tags: &str, body_extra: &str) -> String {
    format!(
        r#"app fixture [version: "1.0.0", description: "Fixture."]
orbital InvoiceOrbital {{
  entity Invoice [{tags}] {{
    id : string!
    client : string
    amount : number
    status : "draft" | "sent" | "paid"
{body_extra}
  }}
}}
"#
    )
}

const ROWS: &str = r#"    instances [
      { id: "INV-1042", client: "Noor Logistics", amount: 4200, status: sent },
      { id: "INV-1043", client: "Bled Studio", amount: 980, status: paid }
    ]"#;

#[test]
fn browser_lowers_to_a_browser_resident_persistent_entity() {
    let schema = parse_and_lower_str(&program("persistent: invoices, browser", "")).unwrap();
    let e = primary(&schema);
    assert!(e.browser);
    assert_eq!(e.collection.as_deref(), Some("invoices"));
    assert!(e.is_client_resident());
}

#[test]
fn the_retired_local_word_errors_with_the_browser_fix_it() {
    let err = parse_and_lower_str(&program("persistent: invoices, local", "")).unwrap_err().to_string();
    assert!(err.contains("ORB_E_HEADER_WORD_RETIRED") && err.contains("write `browser`"), "{err}");
}

#[test]
fn the_retired_mock_word_errors_with_the_delete_fix_it() {
    let err = parse_and_lower_str(&program("persistent: invoices, browser, mock", "")).unwrap_err().to_string();
    assert!(err.contains("ORB_E_HEADER_WORD_RETIRED") && err.contains("`mock`") && err.contains("delete it"), "{err}");
}

#[test]
fn instances_lower_to_the_written_rows() {
    let schema = parse_and_lower_str(&program("persistent: invoices, browser", ROWS)).unwrap();
    let rows = primary(&schema).instances.as_ref().expect("instances");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("id"), Some(&SExpression::String("INV-1042".into())));
    assert_eq!(rows[0].get("amount"), Some(&SExpression::Number(4200.0)));
    assert_eq!(rows[1].get("status"), Some(&SExpression::String("paid".into())));
}

#[test]
fn control_an_entity_without_the_new_tags_or_rows_is_unchanged() {
    let schema = parse_and_lower_str(&program("persistent: invoices", "")).unwrap();
    let e = primary(&schema);
    assert!(!e.browser);
    assert!(e.instances.is_none());
    assert!(!e.is_client_resident());
}

#[test]
fn tags_are_order_independent() {
    let a = parse_and_lower_str(&program("browser, persistent: invoices", "")).unwrap();
    assert!(primary(&a).browser);
}

#[test]
fn duplicate_instances_is_a_parse_error() {
    let err = parse_and_lower_str(&program("persistent: invoices, browser", &format!("{ROWS}\n{ROWS}")))
        .unwrap_err()
        .to_string();
    assert!(err.contains("ELOLO_DUPLICATE_INSTANCES"), "{err}");
}

#[test]
fn a_row_that_is_not_an_object_is_a_parse_error() {
    let err = parse_and_lower_str(&program("persistent: invoices, browser", "    instances [\"INV-1\"]"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("ELOLO_INSTANCE_NOT_A_ROW"), "{err}");
}

#[test]
fn arabic_and_slovenian_spellings_lower_identically() {
    let ar = "مدار InvoiceOrbital {\n  كيان Invoice [دائم: invoices, متصفح] {\n    id : نص!\n    amount : رقم\n    نسخ [\n      { id: \"INV-1\", amount: 5 }\n    ]\n  }\n}\n";
    let sl = "orbitala InvoiceOrbital {\n  entiteta Invoice [trajno: invoices, brskalnik] {\n    id : niz!\n    amount : stevilo\n    primerki [\n      { id: \"INV-1\", amount: 5 }\n    ]\n  }\n}\n";
    for source in [ar, sl] {
        let schema = parse_and_lower_str(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        let e = primary(&schema);
        assert_eq!(e.instances.as_ref().map(Vec::len), Some(1), "{source}");
        assert!(e.browser, "{source}");
    }
}

#[test]
fn the_formatter_round_trips_tags_and_rows() {
    let source = program("persistent: invoices, browser", ROWS);
    let formatted = format_program(&parse_str(&source).unwrap());
    let before = serde_json::to_value(parse_and_lower_str(&source).unwrap()).unwrap();
    let after = serde_json::to_value(parse_and_lower_str(&formatted).unwrap_or_else(|e| panic!("{e}\n{formatted}"))).unwrap();
    let entity = |mut v: serde_json::Value| {
        let mut e = v["orbitals"][0]["entity"].take();
        e.as_object_mut().unwrap().remove("id");
        e
    };
    assert_eq!(entity(before), entity(after), "{formatted}");
}

const LOCALE_ROWS: &str = r#"    instances [
      { id: "INV-1042", client: "Noor Logistics", amount: 4200, status: sent }
    ]
    instances ar [
      { id: "INV-1042", client: "نور للخدمات اللوجستية", amount: 4200, status: sent }
    ]
    instances sl [
      { id: "INV-1042", client: "Noor Logistika", amount: 4200, status: sent }
    ]"#;

#[test]
fn locale_instances_lower_per_locale_beside_the_default_rows() {
    let schema = parse_and_lower_str(&program("persistent: invoices, browser", LOCALE_ROWS)).unwrap();
    let e = primary(&schema);
    assert_eq!(e.instances.as_ref().map(Vec::len), Some(1));
    let by_locale = e.locale_instances.as_ref().expect("locale instances");
    assert_eq!(by_locale.keys().cloned().collect::<Vec<_>>(), vec!["ar".to_string(), "sl".to_string()]);
    assert_eq!(by_locale["ar"][0].get("client"), Some(&SExpression::String("نور للخدمات اللوجستية".into())));
}

#[test]
fn control_without_locale_blocks_there_are_no_locale_instances() {
    let schema = parse_and_lower_str(&program("persistent: invoices, browser", ROWS)).unwrap();
    assert!(primary(&schema).locale_instances.is_none());
}

#[test]
fn a_locale_block_written_twice_is_a_parse_error() {
    let twice = format!("{LOCALE_ROWS}\n    instances ar [\n      {{ id: \"INV-1042\" }}\n    ]");
    let err = parse_and_lower_str(&program("persistent: invoices, browser", &twice)).unwrap_err().to_string();
    assert!(err.contains("ELOLO_DUPLICATE_INSTANCES"), "{err}");
}

#[test]
fn the_formatter_round_trips_locale_blocks() {
    let source = program("persistent: invoices, browser", LOCALE_ROWS);
    let formatted = format_program(&parse_str(&source).unwrap());
    assert!(formatted.contains("instances ar ["), "{formatted}");
    let before = serde_json::to_value(parse_and_lower_str(&source).unwrap()).unwrap();
    let after = serde_json::to_value(parse_and_lower_str(&formatted).unwrap_or_else(|e| panic!("{e}\n{formatted}"))).unwrap();
    let entity = |mut v: serde_json::Value| {
        let mut e = v["orbitals"][0]["entity"].take();
        e.as_object_mut().unwrap().remove("id");
        e
    };
    assert_eq!(entity(before), entity(after), "{formatted}");
}

// EXEC-STORE-4: `store: Driver` binds an entity's row asks to a store-driver orbital.
#[test]
fn store_tag_and_app_key_lower_to_the_driver_binding() {
    let entity = parse_and_lower_str(&program("persistent: invoices, store: Rows", "")).unwrap();
    assert_eq!(primary(&entity).store.as_deref(), Some("Rows"));
    assert_eq!(primary(&entity).collection.as_deref(), Some("invoices"));
    assert_eq!(entity.store, None);
    let app = parse_and_lower_str(&program("persistent: invoices", "").replace(
        "app fixture [version: \"1.0.0\", description: \"Fixture.\"]",
        "app fixture [version: \"1.0.0\", description: \"Fixture.\", store: Rows]",
    ))
    .unwrap();
    assert_eq!(app.store.as_deref(), Some("Rows"));
    assert_eq!(primary(&app).store, None);
    let control = parse_and_lower_str(&program("persistent: invoices", "")).unwrap();
    assert_eq!((control.store.as_deref(), primary(&control).store.as_deref()), (None, None));
}

#[test]
fn store_is_refused_where_it_binds_nothing() {
    let source = "orbital O {\n  expects entity Invoice [persistent, store: Rows]\n  entity E { id : string! }\n}\n";
    let err = parse_and_lower_str(source).unwrap_err().to_string();
    assert!(err.contains("`store` describe a provider"), "{err}");
    let err = parse_and_lower_str(&program("persistent, store", "")).unwrap_err().to_string();
    assert!(err.contains("':' after `store`"), "{err}");
}

#[test]
fn the_formatter_round_trips_the_store_binding() {
    let source = program("persistent: invoices, store: Rows", "").replace(
        "app fixture [version: \"1.0.0\", description: \"Fixture.\"]",
        "app fixture [version: \"1.0.0\", description: \"Fixture.\", store: Rows]",
    );
    let formatted = format_program(&parse_str(&source).unwrap());
    assert!(formatted.contains("store: Rows]") && formatted.contains("[persistent: invoices, store: Rows]"), "{formatted}");
    let before = serde_json::to_value(parse_and_lower_str(&source).unwrap()).unwrap();
    let after = serde_json::to_value(parse_and_lower_str(&formatted).unwrap()).unwrap();
    assert_eq!(before, after);
}

#[test]
fn control_localized_entity_without_the_browser_word_is_not_browser_resident() {
    let ar = "مدار InvoiceOrbital {\n  كيان Invoice [دائم: invoices] {\n    id : نص!\n  }\n}\n";
    let sl = "orbitala InvoiceOrbital {\n  entiteta Invoice [trajno: invoices] {\n    id : niz!\n  }\n}\n";
    for source in [ar, sl] {
        assert!(!primary(&parse_and_lower_str(source).unwrap()).browser, "{source}");
    }
}

#[test]
fn an_explicit_empty_instances_block_lowers_to_an_explicit_empty_list() {
    let schema = parse_and_lower_str(&program("persistent: invoices", "    instances []")).unwrap();
    assert_eq!(primary(&schema).instances.as_ref().map(Vec::len), Some(0));
    let json = serde_json::to_value(&schema).unwrap();
    assert_eq!(json["orbitals"][0]["entity"]["instances"], serde_json::json!([]));
}

#[test]
fn control_no_instances_block_stays_absent_and_rows_stay_rows() {
    let none = parse_and_lower_str(&program("persistent: invoices", "")).unwrap();
    assert!(primary(&none).instances.is_none());
    let json = serde_json::to_value(&none).unwrap();
    assert!(json["orbitals"][0]["entity"].get("instances").is_none());
    let rows = parse_and_lower_str(&program("persistent: invoices", ROWS)).unwrap();
    assert_eq!(primary(&rows).instances.as_ref().map(Vec::len), Some(2));
}

#[test]
fn the_formatter_keeps_an_explicit_empty_instances_block() {
    let source = program("persistent: invoices", "    instances []");
    let formatted = format_program(&parse_str(&source).unwrap());
    assert!(formatted.contains("instances []"), "{formatted}");
    let again = parse_and_lower_str(&formatted).unwrap();
    assert_eq!(primary(&again).instances.as_ref().map(Vec::len), Some(0));
}

#[test]
fn a_duplicate_empty_instances_block_is_a_parse_error() {
    let err = parse_and_lower_str(&program("persistent: invoices", "    instances []\n    instances []"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("ELOLO_DUPLICATE_INSTANCES"), "{err}");
}
