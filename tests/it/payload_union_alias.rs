use orbital_lolo::parse_and_lower_str;
use serde_json::Value;

fn program(payload_type: &str) -> String {
    format!(
        r#"app correlation-union [version: "1.0.0"]
type Correlation = string | number
type Request = {{ requestId : Correlation! }}
orbital Probe {{
  entity Session [runtime] {{
    id : string!
    requestId : Correlation = 0
    request : Request
  }}
  trait Main -> Session {{
    initial: ready
    state ready {{ INIT -> ready }}
    emits {{ ANSWER -> external {{ requestId : {payload_type}! }} }}
    listens {{ REQUEST {{ requestId : {payload_type}! }} }}
  }}
}}
"#
    )
}

#[test]
fn primitive_union_alias_payload_matches_inline_union_in_every_value_position() {
    let lower = |ty: &str| -> Value {
        serde_json::to_value(parse_and_lower_str(&program(ty)).unwrap()).unwrap()
    };
    let aliased = lower("Correlation");
    let inline = lower("(string | number)");
    let a = &aliased["orbitals"][0]["traits"][0];
    let b = &inline["orbitals"][0]["traits"][0];
    // The alias is provenance on the field itself ("projectedFrom"); everything else, variants included, is identical.
    let strip = |mut v: Value| -> Value {
        if let Some(events) = v.as_array_mut() {
            for event in events {
                for field in event["payloadSchema"].as_array_mut().into_iter().flatten() {
                    field.as_object_mut().unwrap().remove("projectedFrom");
                }
            }
        }
        v
    };
    assert_eq!(a["emits"][0]["payloadSchema"][0]["projectedFrom"]["type"], "Correlation");
    assert!(b["emits"][0]["payloadSchema"][0].get("projectedFrom").is_none());
    assert_eq!(strip(a["emits"].clone()), strip(b["emits"].clone()));
    assert_eq!(
        strip(a["stateMachine"]["events"].clone()),
        strip(b["stateMachine"]["events"].clone())
    );
    assert_eq!(a["emits"][0]["payloadSchema"][0]["type"], "union");
    let fields = aliased["orbitals"][0]["entity"]["fields"]
        .as_array()
        .unwrap();
    assert_eq!(
        fields.iter().find(|f| f["name"] == "requestId").unwrap()["type"],
        "union"
    );
    assert_eq!(
        fields.iter().find(|f| f["name"] == "request").unwrap()["properties"]["requestId"]["type"],
        "union"
    );
}

#[test]
fn unknown_and_vocabulary_alias_payload_controls_remain_rejected() {
    let unknown = program("Missing");
    assert!(parse_and_lower_str(&unknown).is_err());
    let vocabulary = program("Correlation").replace(
        "type Correlation = string | number",
        "type Correlation = idle | active",
    );
    assert!(parse_and_lower_str(&vocabulary).is_err());
}

#[test]
fn string_literal_union_alias_and_named_alias_are_accepted_in_an_emits_payload() {
    let source = r#"app emit-alias [version: "1.0.0"]
type Verdict = "expected" | "unwanted"
type Program = SExpr
orbital Probe {
  entity Session [runtime] { id : string! }
  trait Main -> Session {
    initial: ready
    state ready { INIT -> ready }
    emits { ANSWER -> external { verdict : Verdict!, program : Program! } }
  }
}
"#;
    let inline = source.replace("verdict : Verdict!, program : Program!", r#"verdict : ("expected" | "unwanted")!, program : SExpr!"#);
    let payload = |src: &str| -> Value {
        let mut fields = serde_json::to_value(parse_and_lower_str(src).expect("aliases validate in an emits payload")).unwrap()
            ["orbitals"][0]["traits"][0]["emits"][0]["payloadSchema"]
            .clone();
        for field in fields.as_array_mut().into_iter().flatten() {
            field.as_object_mut().unwrap().remove("projectedFrom");
        }
        fields
    };
    let aliased = payload(source);
    assert_eq!(aliased, payload(&inline));
    assert!(aliased.as_array().unwrap().iter().all(|f| f.get("entity").is_none()));
}

#[test]
fn g_orb_701_bool_lowers_to_boolean_in_entity_fields_and_payload_schemas() {
    let spelled = |ty: &str| -> Value {
        serde_json::to_value(parse_and_lower_str(&program(ty).replace("requestId : Correlation = 0", "done : bool = false")).unwrap()).unwrap()
    };
    let schema = spelled("bool");
    let text = serde_json::to_string(&schema).unwrap();
    assert!(!text.contains("\"bool\""), "no `bool` spelling survives lowering: {text}");
    let written = spelled("boolean");
    assert_eq!(schema["orbitals"][0]["traits"][0]["emits"], written["orbitals"][0]["traits"][0]["emits"]);
}
