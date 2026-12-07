//! A record literal that states one key twice is a parse error naming both positions (G-ORB-689).

use orbital_lolo::parse_str;

fn program(effect: &str) -> String {
    format!(
        r#"app probe [version: "1.0.0", description: "duplicate key probe"]

orbital ProbeOrbital {{
  entity Probe [runtime] {{
    total : number = 0
  }}

  trait ProbeRun -> Probe {{
    initial: idle

    state idle {{
      INIT -> idle
        {effect}
    }}
  }}

  page "/probe" as ProbePage -> ProbeRun
}}
"#
    )
}

#[test]
fn a_repeated_key_in_a_render_tree_names_both_positions() {
    let src = program(r#"(render-ui main { type: "stack", align: "start", align: "end" })"#);
    let err = match parse_str(&src) {
        Ok(_) => panic!("expected a parse error for a repeated key"),
        Err(e) => format!("{e:?}"),
    };
    assert!(err.contains("ELOLO_DUPLICATE_RECORD_KEY"), "{err}");
    assert!(err.contains("key 'align' is stated twice"), "{err}");
    assert!(err.contains("first at 13:") && err.contains("again at 13:"), "{err}");
}

#[test]
fn control_distinct_keys_parse() {
    let src = program(r#"(render-ui main { type: "stack", align: "start", gap: "md" })"#);
    if let Err(e) = parse_str(&src) {
        panic!("distinct keys must parse: {e:?}");
    }
}
