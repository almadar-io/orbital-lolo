use orbital_lolo::{parse_str, ParseError};

fn program(knob: &str) -> String {
    format!(
        r#"app Probe
orbital ProbeOrbital {{
  entity Item [runtime] {{
    id : string!
  }}
  trait Main -> Item {{
    config {{
{knob}
    }}
    initial: idle
    state idle {{ INIT -> idle }}
  }}
  page "/" -> Main [initial]
}}"#
    )
}

#[test]
fn a_knob_annotation_stated_twice_is_a_parse_error() {
    for annotation in ["label", "description", "tier", "synonyms"] {
        let src = program(&format!(
            "      appName : string = \"x\"\n        @{annotation} \"A\"\n        @{annotation} \"B\""
        ));
        let err = parse_str(&src).expect_err("repeated annotation");
        assert!(
            matches!(&err, ParseError::DuplicateKnobAnnotation { annotation: a, .. } if a == annotation),
            "{annotation}: {err:?}"
        );
    }
}

#[test]
fn one_of_each_annotation_still_parses() {
    let src = program(
        "      appName : string = \"x\"\n        @label \"A\"\n        @description \"B\"\n        @synonyms \"C\"",
    );
    assert!(parse_str(&src).is_ok());
}
