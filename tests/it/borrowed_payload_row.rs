//! A payload field typed by a record the orbital borrows (`expects entity X { … }`) lowers to that record's row, the
//! promised shape, exactly as a field typed by a record the orbital owns does.

use orbital_core_base::schema::{OrbitalSchema, PayloadField};
use orbital_lolo::parse_and_lower_str;

fn program(client: &str) -> String {
    format!(
        r#"app fixture [version: "1.0.0", description: "Fixture."]
orbital Holders {{
  {client}

  entity Holder [persistent: holders] {{
    id : string!
    count : number = 0
  }}

  trait Sync -> Holder {{
    initial: idle

    state idle {{
      INIT -> idle
      SYNC -> idle
    }}

    listens {{
      SYNC {{
        data : [Client]!
      }}
    }}
  }}
}}
"#
    )
}

fn data_field(schema: &OrbitalSchema) -> PayloadField {
    let trait_def = schema.orbitals[0]
        .traits
        .iter()
        .find_map(|t| match t {
            orbital_core_base::schema::TraitReference::Inline(td) if td.name == "Sync" => Some(td.clone()),
            _ => None,
        })
        .expect("the Sync trait");
    trait_def
        .state_machine
        .events
        .iter()
        .flatten()
        .find(|e| e.key == "SYNC")
        .and_then(|e| e.payload_schema.as_ref())
        .and_then(|fields| fields.iter().find(|f| f.name == "data").cloned())
        .expect("SYNC carries data")
}

fn property_names(field: &PayloadField) -> Vec<String> {
    field.properties.iter().flatten().map(|p| p.name.clone()).collect()
}

const SHAPE: &str = "{\n    id : string!\n    name : string!\n    memberIds : [string] = []\n  }";

#[test]
fn a_payload_typed_by_a_borrowed_record_lowers_to_its_promised_row() {
    let schema = parse_and_lower_str(&program(&format!("expects entity Client {SHAPE}"))).expect("lowers");
    let field = data_field(&schema);
    assert_eq!(field.field_type, "[object]");
    assert_eq!(field.entity.as_deref(), Some("Client"));
    assert_eq!(property_names(&field), ["id", "name", "memberIds"]);
}

#[test]
fn a_payload_typed_by_a_borrowed_identity_lowers_to_its_promised_row() {
    let schema = parse_and_lower_str(&program(&format!("expects entity Client [identity] {SHAPE}"))).expect("lowers");
    let field = data_field(&schema);
    assert_eq!(field.entity.as_deref(), Some("Client"));
    assert_eq!(property_names(&field), ["id", "name", "memberIds"]);
}

#[test]
fn control_an_owned_record_lowers_the_same_row() {
    let schema =
        parse_and_lower_str(&program(&format!("entity Client [persistent: clients] {SHAPE}"))).expect("lowers");
    let field = data_field(&schema);
    assert_eq!(field.field_type, "[object]");
    assert_eq!(field.entity.as_deref(), Some("Client"));
    assert_eq!(property_names(&field), ["id", "name", "memberIds"]);
}

#[test]
fn control_a_borrowed_record_without_a_shape_stays_an_opaque_reference() {
    let schema = parse_and_lower_str(&program("expects entity Client")).expect("lowers");
    let field = data_field(&schema);
    assert_eq!(field.field_type, "[Client]");
    assert_eq!(field.entity, None);
}
