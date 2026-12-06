//! Track T (P-058 v20): each program here validates 0/0 today and the kernel then refuses a value at run time; each
//! red case names the gap, and its control is the same program written so the kernel admits it.

use orbital_compiler::validate_comprehensive_without_services;
use orbital_lolo::parse_and_lower_str;

fn errors_naming(source: &str, needle: &str) -> Vec<String> {
    let schema = parse_and_lower_str(source).expect("parse+lower");
    validate_comprehensive_without_services(&schema)
        .errors
        .iter()
        .map(|e| format!("{} {}: {}", e.code.as_str(), e.path, e.message))
        .filter(|line| line.contains(needle))
        .collect()
}

fn getenv_program(value_type: &str) -> String {
    format!(
        r#"
    orbital Env {{
        entity EnvRun [runtime] {{
            id : string!
            mode : string = ""
        }}
        trait EnvRead -> EnvRun {{
            initial: idle
            state idle {{
                INIT -> idle
                    (os/getenv "NODE_ENV" {{ emit: {{ success: READ_ENV failure: ENV_UNREAD }} }})
                READ_ENV -> idle
                    (set @entity.mode "read")
                ENV_UNREAD -> idle
                    (set @entity.mode "none")
            }}
            listens {{
                READ_ENV {{
                    value : {{ value : {value_type} }}!
                }}
                ENV_UNREAD {{
                    error : string?
                }}
            }}
        }}
        page "/env" -> EnvRead
    }}
"#
    )
}

/// G-CROSS-1033: `os/getenv` answers `{ value: { value? } }`; a listener declaring the inner value required is refused
/// by the kernel for an unset variable.
#[test]
fn a_required_view_of_an_optional_os_answer_is_refused() {
    let found = errors_naming(&getenv_program("string!"), "READ_ENV");
    assert!(!found.is_empty(), "READ_ENV declares value.value required over an optional answer, validate must refuse it");
}

#[test]
fn control_an_optional_view_of_an_optional_os_answer_is_admitted() {
    let found = errors_naming(&getenv_program("string?"), "READ_ENV");
    assert!(found.is_empty(), "{found:?}");
}

fn persist_program(edit_fields: &str, failure_code: &str) -> String {
    format!(
        r#"
    orbital Notes {{
        entity Note [persistent: notes] {{
            id : string!
            title : string!
            status : "active" | "inactive"! = "active"
            @read none "probe"
            @create anyone
            @update anyone
            @delete anyone
        }}
        trait NoteEdit -> Note {{
            initial: idle
            state idle {{
                INIT -> idle
                    (render-ui main {{ type: "button", label: "go", action: "EDIT", actionPayload: {{ title: "t", status: "active" }} }})
                EDIT -> idle
                    (set @entity.title ?title)
                    (persist create Note {{ title: "x", status: ?status }} {{ emit: {{ success: SAVED failure: NOT_SAVED }} }})
                SAVED -> idle
                    (render-ui main {{ type: "typography", content: "saved" }})
                NOT_SAVED -> idle
                    (render-ui main {{ type: "typography", content: @payload.code }})
            }}
            listens {{
                EDIT {{
                    {edit_fields}
                }}
                SAVED {{ }}
                NOT_SAVED {{
                    error : string!
                    code : {failure_code}
                }}
            }}
        }}
        page "/notes" -> NoteEdit
    }}
"#
    )
}

const OPTIONAL_EDIT: &str = r#"title : string
                    status : "active" | "inactive""#;
const REQUIRED_EDIT: &str = r#"title : string!
                    status : "active" | "inactive"!"#;

/// G-CROSS-760 / G-CROSS-496: an event-optional payload field set into a field the entity requires.
#[test]
fn an_optional_payload_field_set_into_a_required_field_is_refused() {
    let found = errors_naming(&persist_program(OPTIONAL_EDIT, "string?"), "@entity.title");
    assert!(!found.is_empty(), "?title may be absent, Note.title is required");
}

/// G-CROSS-760 (second case): an event-optional enum written into a required entity field by `persist create`.
#[test]
fn an_optional_payload_field_in_a_create_row_for_a_required_field_is_refused() {
    let found = errors_naming(&persist_program(OPTIONAL_EDIT, "string?"), "status");
    assert!(!found.is_empty(), "?status may be absent, Note.status is required");
}

#[test]
fn control_required_payload_fields_into_required_fields_are_admitted() {
    let program = persist_program(REQUIRED_EDIT, "string?");
    assert!(errors_naming(&program, "@entity.title").is_empty());
    assert!(errors_naming(&program, "status").is_empty());
}

/// G-CROSS-769: a failure listener asks for a field the operator's failure may not carry (`persist` failure `code`).
#[test]
fn a_failure_listener_requiring_a_field_the_failure_may_omit_is_refused() {
    let found = errors_naming(&persist_program(REQUIRED_EDIT, "string!"), "NOT_SAVED");
    assert!(!found.is_empty(), "persist failure `code` is absent for an uncoded cause");
}

#[test]
fn control_a_failure_listener_reading_the_optional_field_as_optional_is_admitted() {
    assert!(errors_naming(&persist_program(REQUIRED_EDIT, "string?"), "NOT_SAVED").is_empty());
}

fn stamp_program(field_type: &str) -> String {
    format!(
        r#"
    orbital Stamps {{
        entity Stamp [persistent: stamps] {{
            id : string!
            createdAt : {field_type}
            @read none "probe"
            @create anyone
            @update anyone
            @delete anyone
        }}
        trait StampWrite -> Stamp {{
            initial: idle
            state idle {{
                INIT -> idle
                    (render-ui main {{ type: "typography", content: "p" }})
                    (set @entity.createdAt @now)
                    (persist create Stamp {{ createdAt: @now }} {{ emit: {{ success: SAVED failure: NOT_SAVED }} }})
                SAVED -> idle
                    (render-ui main {{ type: "typography", content: "saved" }})
                NOT_SAVED -> idle
                    (render-ui main {{ type: "typography", content: @payload.error }})
            }}
            listens {{
                SAVED {{ }}
                NOT_SAVED {{
                    error : string!
                }}
            }}
        }}
        page "/stamps" -> StampWrite
    }}
"#
    )
}

/// G-CROSS-870 / G-CROSS-700 (hold on erlang): `@now` is an instant; `set` and a `persist create` row into a `number`
/// field are refused.
#[test]
fn now_into_a_number_field_is_refused_by_set_and_persist() {
    let found = errors_naming(&stamp_program("number = 0"), "createdAt");
    assert!(found.len() >= 2, "both the set and the create row: {found:?}");
}

#[test]
fn control_now_into_an_instant_field_is_admitted() {
    assert!(errors_naming(&stamp_program("instant?"), "createdAt").is_empty());
}

fn knob_program(knob: &str) -> String {
    format!(
        r#"
    orbital Labels {{
        entity LabelRun [runtime] {{
            id : string!
        }}
        trait LabelShow -> LabelRun {{
            initial: idle
            state idle {{
                INIT -> idle
                    (render-ui main {{ type: "typography", content: "p" }})
                    (emit SHOWN {{ text: @config.label }})
            }}
            emits {{
                SHOWN {{ text : string! }}
            }}
            config {{
                {knob}
            }}
        }}
        page "/labels" -> LabelShow
    }}
"#
    )
}

/// G-STD-498: a knob with no default reads null where no call site sets it, so it may not fill a required slot.
#[test]
fn a_knob_with_no_default_into_a_required_payload_field_is_refused() {
    let found = errors_naming(&knob_program("label : string"), "SHOWN");
    assert!(!found.is_empty(), "@config.label has no default and no call site");
}

#[test]
fn control_a_knob_with_a_default_into_a_required_payload_field_is_admitted() {
    assert!(errors_naming(&knob_program("label : string = \"x\""), "SHOWN").is_empty());
}
