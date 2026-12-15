// The `[hot]` tag on a tick line and on a transition line: the author says the loops under it must compile to an
// island (P-039). Parses (en/sl), lowers to `hot`, round-trips through the formatter, and is absent when untagged.

use orbital_lolo::{format_program, parse_and_lower_str, parse_str, ParseError};
use serde_json::Value;

fn source(transition_tags: &str, tick_tags: &str) -> String {
    format!(
        r#"app Clock
orbital ClockOrbital {{
  entity Frame [runtime] {{
    id : string!
    n : number = 0
  }}
  trait Spin -> Frame {{
    initial: idle
    state idle {{
      INIT -> idle{transition_tags}
        (set @entity.n (array/reduce [1, 2, 3] 0 (fn (a b) (+ @a @b))))
    }}
    ticks {{
      turn every 100{tick_tags}
        (set @entity.n (+ @entity.n 1))
    }}
  }}
}}"#
    )
}

fn first_trait(orb: &orbital_core_base::schema::types::OrbitalSchema) -> Value {
    serde_json::to_value(orb).unwrap()["orbitals"][0]["traits"][0].clone()
}

fn first_transition(trait_json: &Value) -> Value {
    trait_json["stateMachine"]["transitions"][0].clone()
}

#[test]
fn a_hot_tick_lowers_to_hot() {
    let spin = first_trait(&parse_and_lower_str(&source("", " [hot]")).unwrap());
    assert_eq!(spin["ticks"][0]["hot"], Value::Bool(true), "{spin}");
}

#[test]
fn a_hot_transition_lowers_to_hot() {
    let spin = first_trait(&parse_and_lower_str(&source(" [hot]", "")).unwrap());
    assert_eq!(first_transition(&spin)["hot"], Value::Bool(true), "{spin}");
}

#[test]
fn control_untagged_lines_carry_no_hot() {
    let spin = first_trait(&parse_and_lower_str(&source("", "")).unwrap());
    assert!(spin["ticks"][0].get("hot").is_none(), "{spin}");
    assert!(first_transition(&spin).get("hot").is_none(), "{spin}");
}

#[test]
fn hot_combines_with_visible_on_a_tick() {
    let spin = first_trait(&parse_and_lower_str(&source("", " [visible, hot]")).unwrap());
    assert_eq!(spin["ticks"][0]["hot"], Value::Bool(true), "{spin}");
    assert_eq!(
        spin["ticks"][0]["whileVisible"],
        Value::Bool(true),
        "{spin}"
    );
}

#[test]
fn a_transition_refuses_any_other_tag() {
    let err = parse_str(&source(" [visible]", "")).expect_err("a transition only takes [hot]");
    assert!(
        matches!(&err, ParseError::InvalidTransitionTag { .. }),
        "{err:?}"
    );
}

#[test]
fn the_formatter_round_trips_both_tags() {
    let program = parse_str(&source(" [hot]", " [hot]")).unwrap();
    let formatted = format_program(&program);
    assert!(formatted.contains("INIT -> idle [hot]"), "{formatted}");
    assert!(formatted.contains("turn every 100ms [hot]"), "{formatted}");
    let spin = first_trait(&parse_and_lower_str(&formatted).unwrap());
    assert_eq!(spin["ticks"][0]["hot"], Value::Bool(true));
    assert_eq!(first_transition(&spin)["hot"], Value::Bool(true));
}

#[test]
fn the_slovenian_tag_lowers_identically() {
    let sl = r#"aplikacija Clock
orbitala ClockOrbital {
  entiteta Frame [izvajanje] {
    id : niz!
  }
  znacilnost Spin -> Frame [odjemalec] {
    zacetno: idle
    stanje idle {
      INIT -> idle [vroce]
    }
    utripi {
      turn vsak 100 [vroce]
        (nastavi @entity.id "x")
    }
  }
}"#;
    let spin = first_trait(&parse_and_lower_str(sl).unwrap());
    assert_eq!(spin["ticks"][0]["hot"], Value::Bool(true), "{spin}");
    assert_eq!(first_transition(&spin)["hot"], Value::Bool(true), "{spin}");
}
