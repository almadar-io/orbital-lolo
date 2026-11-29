//! `random-bytes`, `credential-status` and `credential-forget` lower to the contract form and survive the formatter.

use orbital_core_base::json_value::{from_json_value};
use orbital_core_base::schema::TraitReference;
use orbital_lolo::{format_program, parse_and_lower_str, parse_str};
use serde_json::{json, Value};

fn program(effect: &str) -> String {
    let config = if effect.contains("@config.token") { r#"config { token: secret = "TOKEN_NAME" }"# } else { "" };
    format!(
        r#"orbital DemoOrbital {{
  entity Demo [runtime] {{
    id : string!
  }}

  trait DemoFlow -> Demo {{
    {config}
    initial: idle
    state idle {{
      INIT -> idle
        (render-ui main {{ type: "box" }})
      GO -> idle
        {effect}
    }}
  }}
}}"#
    )
}

fn effects_of(src: &str) -> Vec<Value> {
    let schema = parse_and_lower_str(src).expect("fixture must lower");
    let TraitReference::Inline(td) = &schema.orbitals[0].traits[0] else {
        panic!("expected an inline trait");
    };
    let sm = serde_json::to_value(&td.state_machine).unwrap();
    sm["transitions"]
        .as_array()
        .expect("transitions")
        .iter()
        .find(|t| t["event"] == "GO")
        .and_then(|t| t["effects"].as_array().cloned())
        .expect("transition effects")
}

#[test]
fn random_bytes_lowers_to_the_contract_form() {
    let effects = effects_of(&program("(random-bytes 32 { emit: { success: DRAWN, failure: DRAW_FAILED } })"));
    assert_eq!(
        effects,
        vec![json!(["random-bytes", 32.0, { "emit": { "success": "DRAWN", "failure": "DRAW_FAILED" } }])]
    );
}

#[test]
fn the_credential_effects_lower_with_the_knob_binding() {
    for head in ["credential-status", "credential-forget"] {
        let effects = effects_of(&program(&format!("({head} @config.token {{ emit: {{ success: DONE }} }})")));
        assert_eq!(
            effects,
            vec![json!([head, "@config.token", { "emit": { "success": "DONE" } }])],
            "{head}"
        );
    }
}

#[test]
fn control_options_are_optional() {
    assert_eq!(effects_of(&program("(random-bytes 8)")), vec![json!(["random-bytes", 8.0])]);
}

#[test]
fn the_formatter_keeps_the_three_heads() {
    for call in [
        "(random-bytes 16 { emit: { success: DRAWN } })",
        "(credential-status @config.token { emit: { success: DONE } })",
        "(credential-forget @config.token)",
    ] {
        let src = program(call);
        let formatted = format_program(&parse_str(&src).expect("parse"));
        let head = call.split_whitespace().next().unwrap();
        assert!(formatted.contains(head), "{formatted}");
        assert_eq!(effects_of(&formatted), effects_of(&src), "{call}");
    }
}

const CONNECT: &str = r#"(credential-connect { credential: @config.token, tokenEndpoint: "https://auth.example/token", grant: "authorization_code", code: @payload.code, redirectUri: "https://app.example/cb", clientId: @config.token, clientAuth: basic } { emit: { success: DONE } })"#;

#[test]
fn credential_connect_lowers_its_request_object_and_options() {
    let src = program(CONNECT);
    let effects = effects_of(&src);
    let connect = &effects[0];
    assert_eq!(connect[0], json!("credential-connect"));
    assert_eq!(connect[1]["credential"], json!("@config.token"));
    assert_eq!(connect[1]["clientAuth"], json!("basic"));
    assert_eq!(connect[1]["code"], json!("@payload.code"));
    assert_eq!(connect[2], json!({ "emit": { "success": "DONE" } }));
}

const OAUTH_CLIENT: &str = r#"{ tag: google, mode: real, issuer: "https://accounts.google.com", clientId: @config.token, clientSecret: @config.token, clientAuth: post }"#;

fn oauth_client_json() -> Value {
    json!({ "tag": "google", "mode": "real", "issuer": "https://accounts.google.com", "clientId": "@config.token", "clientSecret": "@config.token", "clientAuth": "post" })
}

#[test]
fn the_oauth_effects_lower_with_bare_words_as_strings() {
    let first = |call: &str| effects_of(&program(&format!("{call}\n        (credential-forget @config.token)"))).remove(0);
    let status = first("(oauth-connection-status google { emit: { success: DONE } })");
    assert_eq!(status, json!(["oauth-connection-status", "google", { "emit": { "success": "DONE" } }]));
    let forget = first("(oauth-connection-forget github)");
    assert_eq!(forget, json!(["oauth-connection-forget", "github"]));
    let authorize = first(&format!(
        r#"(oauth-authorize {OAUTH_CLIENT} {{ redirectUri: "https://a/cb", scope: ["openid"], params: {{ access_type: "offline" }} }} {{ emit: {{ success: DONE }} }})"#
    ));
    assert_eq!(
        authorize,
        json!(["oauth-authorize", oauth_client_json(),
            { "redirectUri": "https://a/cb", "scope": ["openid"], "params": { "access_type": "offline" } },
            { "emit": { "success": "DONE" } }])
    );
}

#[test]
fn the_formatter_keeps_the_oauth_heads() {
    for call in [
        "(oauth-connection-status google { emit: { success: DONE } })".to_string(),
        "(oauth-connection-forget google)".to_string(),
        format!("(oauth-authorize {OAUTH_CLIENT} {{ redirectUri: \"https://a/cb\" }})"),
    ] {
        let src = program(&format!("{call}\n        (credential-forget @config.token)"));
        let formatted = format_program(&parse_str(&src).expect("parse"));
        assert!(formatted.contains(call.split_whitespace().next().unwrap()), "{formatted}");
        assert_eq!(effects_of(&formatted), effects_of(&src), "{call}");
    }
}

#[test]
fn the_authorize_key_lowers_as_written() {
    let first = |call: &str| effects_of(&program(&format!("{call}\n        (credential-forget @config.token)"))).remove(0);
    let keyed = first(&format!(
        r#"(oauth-authorize {OAUTH_CLIENT} {{ redirectUri: "https://a/cb" }} {{ key: @entity.id, emit: {{ success: DONE, failure: FAILED }} }})"#
    ));
    assert_eq!(keyed[3], json!({ "key": "@entity.id", "emit": { "success": "DONE", "failure": "FAILED" } }));
}

fn plain_program(effect: &str) -> String {
    program(effect).replace("    config { token: secret = \"TOKEN_NAME\" }\n", "")
}

#[test]
fn unicode_escapes_lower_to_the_characters_and_the_formatter_prints_control_characters_canonically() {
    let src = plain_program(r#"(set @entity.id "a\u{1F}b\u{0}c\u{1F600}d\u{e9}\u{7f}")"#);
    let effects = effects_of(&src);
    assert_eq!(effects, vec![json!(["set", "@entity.id", "a\u{1F}b\u{0}c\u{1F600}d\u{E9}\u{7F}"])]);
    let formatted = format_program(&parse_str(&src).expect("parse"));
    assert!(formatted.contains(r#""a\u{1F}b\u{0}c😀dé\u{7F}""#), "{formatted}");
    assert_eq!(effects_of(&formatted), effects);
    assert_eq!(format_program(&parse_str(&formatted).expect("reparse")), formatted);
    let control = plain_program(r#"(set @entity.id "plain \n \t text")"#);
    let again = format_program(&parse_str(&control).expect("parse"));
    assert!(again.contains(r#""plain \n \t text""#) && !again.contains("\\u{"), "{again}");
}

#[test]
fn an_invalid_unicode_escape_fails_lowering() {
    let err = parse_and_lower_str(&plain_program(r#"(set @entity.id "\u{D800}")"#)).expect_err("surrogate");
    assert!(err.to_string().contains("not a Unicode scalar value"), "{err}");
}

#[test]
fn the_credential_administration_effects_lower_with_their_request_object_and_survive_the_formatter() {
    for (call, expected) in [
        (
            "(credential-list { service: \"llm\" } { emit: { success: LISTED } })",
            json!(["credential-list", { "service": "llm" }, { "emit": { "success": "LISTED" } }]),
        ),
        (
            "(credential-set { service: \"KeysOrbital\", envVar: \"SALT\", value: @payload.value } { emit: { success: SAVED, failure: FAILED } })",
            json!(["credential-set", { "service": "KeysOrbital", "envVar": "SALT", "value": "@payload.value" }, { "emit": { "success": "SAVED", "failure": "FAILED" } }]),
        ),
        ("(credential-remove { service: \"a\", envVar: \"B\" })", json!(["credential-remove", { "service": "a", "envVar": "B" }])),
        ("(credential-test { service: \"a\" })", json!(["credential-test", { "service": "a" }])),
        ("(credential-mode { mode: \"real\" })", json!(["credential-mode", { "mode": "real" }])),
        ("(credential-rotate)", json!(["credential-rotate"])),
    ] {
        let src = program(&format!("{call}\n        (credential-forget @config.token)"));
        assert_eq!(effects_of(&src)[0], expected, "{call}");
        let formatted = format_program(&parse_str(&src).expect("parse"));
        assert!(formatted.contains(call.split_whitespace().next().unwrap()), "{formatted}");
        assert_eq!(effects_of(&formatted), effects_of(&src), "{call}");
    }
}

#[test]
fn access_check_lowers_its_request_with_bare_words_as_strings_and_survives_the_formatter() {
    let call = "(access-check { entity: Demo, action: create, row: { id: @payload.id }, identity: @payload.identity } { emit: { success: CHECKED, failure: CHECK_FAILED } })";
    let src = plain_program(call);
    assert_eq!(
        effects_of(&src),
        vec![json!(["access-check",
            { "entity": "Demo", "action": "create", "row": { "id": "@payload.id" }, "identity": "@payload.identity" },
            { "emit": { "success": "CHECKED", "failure": "CHECK_FAILED" } }])]
    );
    let formatted = format_program(&parse_str(&src).expect("parse"));
    assert!(formatted.contains("access-check"), "{formatted}");
    assert_eq!(effects_of(&formatted), effects_of(&src));
    let bare = plain_program("(access-check { entity: Demo, action: read, row: {}, identity: null })");
    assert_eq!(
        effects_of(&bare),
        vec![json!(["access-check", { "entity": "Demo", "action": "read", "row": {}, "identity": null }])],
        "control: the options are optional"
    );
}
