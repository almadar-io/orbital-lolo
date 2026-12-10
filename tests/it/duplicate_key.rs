//! A key given twice in one object literal (ELOLO_DUPLICATE_RECORD_KEY, G-ORB-689), or an attribute given twice on one
//! element (ELOLO_DUPLICATE_KEY), is a parse error (main's G-ORB-699, merged 2026-12-10). Lowering kept only the later value, so the earlier one vanished with
//! no error: a merged DataList field block dropped its new column while `orb validate` was green.

use orbital_lolo::parse_str;

fn program(effect: &str) -> String {
    format!(
        r#"app probe [version: "1.0.0", description: "duplicate-key probe"]

orbital ProbeOrbital {{
  entity Probe [runtime] {{
    id : string!
    title : string = ""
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

fn parse_err(effect: &str) -> String {
    match parse_str(&program(effect)) {
        Ok(_) => panic!("expected a parse error for effect: {effect}"),
        Err(e) => format!("{e:?}"),
    }
}

fn parse_ok(effect: &str) {
    if let Err(e) = parse_str(&program(effect)) {
        panic!("expected effect to parse: {effect}\n  got: {e:?}");
    }
}

#[test]
fn a_key_given_twice_in_an_object_is_rejected() {
    let err = parse_err(r#"(render-ui main { type: typography, content: "a", content: "b" })"#);
    assert!(
        err.contains("ELOLO_DUPLICATE_RECORD_KEY") && err.contains("content"),
        "{err}"
    );
}

#[test]
fn a_key_given_twice_in_a_block_object_is_rejected() {
    let err = parse_err(
        "(render-ui main <DataList entity={@entity} itemClickEvent={PICK} fields={[{\n          name: title\n          variant: body\n        }, {\n          name: priority\n          label: \"Priority\"\n          variant: badge\n          name: createdByName\n          label: \"Created by\"\n        }]} />)",
    );
    assert!(
        err.contains("ELOLO_DUPLICATE_RECORD_KEY") && err.contains("name"),
        "{err}"
    );
}

#[test]
fn a_quoted_key_repeating_a_bare_key_is_rejected() {
    let err = parse_err(r#"(render-ui main { type: typography, content: "a", "content": "b" })"#);
    assert!(err.contains("ELOLO_DUPLICATE_RECORD_KEY"), "{err}");
}

#[test]
fn an_attribute_given_twice_on_an_element_is_rejected() {
    let err = parse_err(r#"(render-ui main <Typography content={"a"} content={"b"} />)"#);
    assert!(
        err.contains("ELOLO_DUPLICATE_KEY") && err.contains("content"),
        "{err}"
    );
}

#[test]
fn control_the_same_key_in_sibling_and_nested_objects_parses() {
    parse_ok(
        r#"(render-ui main { type: stack, children: [{ type: typography, content: "a" }, { type: typography, content: "b" }] })"#,
    );
    parse_ok(r#"(render-ui main <Typography content={"a"} variant={body} />)"#);
}
