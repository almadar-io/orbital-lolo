//! `@<op> none "<reason>"` — a directive's omission, declared.
//!
//! Runtime behaviour is identical to leaving the directive out. What it buys is
//! the ability to tell a CONSIDERED omission from a forgotten one: without it a
//! lint must flag both, and a lint that flags correct code forever is one
//! authors learn to scroll past — costing the signal on the real gaps.
//!
//! The reason is mandatory, so the waiver can never become a quiet way to
//! silence a policy that IS expressible.

use orbital_core_base::schema::EntityRef;
use orbital_lolo::parse_and_lower_str;

fn entity_source(directives: &str) -> String {
    format!(
        r#"app fixture [version: "1.0.0", description: "Fixture."]
orbital ReplyOrbital {{
  entity TicketReply [persistent: ticketreplies] {{
{directives}
    id : string!
    authorId : Person
  }}
}}
orbital PersonOrbital {{
  entity Person [persistent: people, identity] {{
    id : string!
    name : string!
    email : email
    role : "agent" | "supervisor" = agent
  }}
}}
"#
    )
}

/// The inline `TicketReply` definition, wherever it is declared.
fn ticket_reply(
    schema: &orbital_core_base::schema::OrbitalSchema,
) -> &orbital_core_base::schema::EntityDefinition {
    schema
        .orbitals
        .iter()
        .flat_map(|orb| std::iter::once(&orb.entity).chain(orb.auxiliary_entities.iter().flatten()))
        .find_map(|r| match r {
            EntityRef::Inline(def) if def.name == "TicketReply" => Some(def),
            _ => None,
        })
        .expect("TicketReply is declared")
}

#[test]
fn a_waiver_records_the_reason_and_leaves_the_policy_absent() {
    let schema = parse_and_lower_str(&entity_source(
        r#"    @read none "visibility follows the Ticket, which a per-row predicate cannot join""#,
    ))
    .expect("parses");
    let entity = ticket_reply(&schema);

    // Absent, exactly as if it had never been written — the runtime must not
    // start denying rows because the author explained themselves.
    assert!(entity.read_policy.is_none(), "a waiver is not a policy");
    let waivers = entity.access_waivers.as_ref().expect("waiver recorded");
    assert_eq!(
        waivers.read.as_deref(),
        Some("visibility follows the Ticket, which a per-row predicate cannot join")
    );
    assert!(waivers.create.is_none(), "only the waived op is recorded");
}

#[test]
fn a_waiver_without_a_reason_is_rejected() {
    let err = parse_and_lower_str(&entity_source("    @read none")).expect_err("must not parse");
    assert!(
        format!("{err}").contains("ELOLO_ACCESS_WAIVER_NEEDS_REASON"),
        "expected the missing-reason error, got: {err}"
    );
}

#[test]
fn an_empty_reason_is_rejected() {
    let err =
        parse_and_lower_str(&entity_source(r#"    @read none """#)).expect_err("must not parse");
    assert!(
        format!("{err}").contains("ELOLO_ACCESS_WAIVER_NEEDS_REASON"),
        "expected the missing-reason error, got: {err}"
    );
}

#[test]
fn a_waiver_and_a_real_policy_for_the_same_op_collide() {
    // Declaring both is a contradiction: either the rule is expressible or it
    // is not. Same error the duplicate-directive check already raises.
    let err = parse_and_lower_str(&entity_source(
        "    @read none \"cannot join\"\n    @read (= (object/get @entity authorId) @user.id)",
    ))
    .expect_err("must not parse");
    assert!(
        format!("{err}").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"),
        "expected the duplicate-directive error, got: {err}"
    );
}

#[test]
fn waiving_one_operation_leaves_the_others_enforced() {
    let schema = parse_and_lower_str(&entity_source(
        "    @read none \"cannot join across entities\"\n    @delete (= @user.role \"supervisor\")",
    ))
    .expect("parses");
    let entity = ticket_reply(&schema);
    assert!(entity.read_policy.is_none());
    assert!(
        entity.delete_policy.is_some(),
        "a waived @read must not disturb a declared @delete"
    );
}

#[test]
fn g_std_218_read_server_records_its_reason_apart_from_an_open_read_waiver() {
    let schema = parse_and_lower_str(&entity_source(
        "    @read server \"looked up before any viewer exists\"",
    ))
    .expect("lowers");
    let reply = ticket_reply(&schema);
    assert!(reply.read_policy.is_none());
    let waivers = reply.access_waivers.as_ref().expect("recorded");
    assert_eq!(waivers.read_server.as_deref(), Some("looked up before any viewer exists"));
    assert_eq!(waivers.read, None, "a server-only read is not the open-read waiver");
}

#[test]
fn read_public_records_its_reason_beside_the_read_predicate() {
    let schema = parse_and_lower_str(&entity_source(
        "    @read (or (= @user.role \"agent\") (= (object/get @entity status) \"published\"))\n    @read public \"published tickets are the public board\"",
    ))
    .expect("lowers");
    let reply = ticket_reply(&schema);
    assert!(reply.read_policy.is_some(), "the predicate is kept as written");
    let waivers = reply.access_waivers.as_ref().expect("recorded");
    assert_eq!(waivers.read_public.as_deref(), Some("published tickets are the public board"));
    assert_eq!(waivers.read, None, "a public arm is not the open-read waiver");
}

#[test]
fn read_public_needs_a_reason_and_collides_with_another_read_waiver() {
    let message = |directives: &str| match parse_and_lower_str(&entity_source(directives)) {
        Ok(_) => panic!("expected a parse error for {directives:?}"),
        Err(err) => err.to_string(),
    };
    assert!(message("    @read public").contains("ELOLO_ACCESS_WAIVER_NEEDS_REASON"));
    assert!(message("    @read public \"\"").contains("ELOLO_ACCESS_WAIVER_NEEDS_REASON"));
    assert!(message("    @read none \"x\"\n    @read public \"r\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @read public \"r\"\n    @read public \"s\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @read public \"r\"\n    @read none \"x\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @read public \"r\"\n    @read server \"x\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    parse_and_lower_str(&entity_source("    @read public \"r\"\n    @read (= @user.role \"agent\")"))
        .expect("control: the predicate may follow the public line");
}

#[test]
fn g_std_218_read_server_needs_a_reason_and_collides_with_another_read_directive() {
    assert!(parse_and_lower_str(&entity_source("    @read server")).is_err());
    assert!(parse_and_lower_str(&entity_source("    @read server \"\"")).is_err());
    assert!(parse_and_lower_str(&entity_source("    @read server \"a\"\n    @read none \"b\"")).is_err());
    assert!(parse_and_lower_str(&entity_source("    @read server \"a\"\n    @read (= @user.role \"agent\")")).is_err());
}

#[test]
fn create_server_records_its_reason_apart_from_a_create_waiver() {
    let schema = parse_and_lower_str(&entity_source("    @create server \"created by the invite flow\""))
        .expect("lowers");
    let reply = ticket_reply(&schema);
    assert!(reply.create_policy.is_none());
    let waivers = reply.access_waivers.as_ref().expect("recorded");
    assert_eq!(waivers.create_server.as_deref(), Some("created by the invite flow"));
    assert_eq!(waivers.create, None, "a server-created entity is not the open-create waiver");
}

#[test]
fn create_server_needs_a_reason_and_collides_with_another_create_directive() {
    let message = |directives: &str| match parse_and_lower_str(&entity_source(directives)) {
        Ok(_) => panic!("expected a parse error for {directives:?}"),
        Err(err) => err.to_string(),
    };
    assert!(message("    @create server").contains("ELOLO_ACCESS_WAIVER_NEEDS_REASON"));
    assert!(message("    @create server \"\"").contains("ELOLO_ACCESS_WAIVER_NEEDS_REASON"));
    assert!(message("    @create none \"x\"\n    @create server \"r\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @create server \"r\"\n    @create server \"s\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @create (= 1 1)\n    @create (= 2 2)").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @create server \"r\"\n    @create none \"x\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    parse_and_lower_str(&entity_source("    @create server \"r\"\n    @read (= @user.role \"agent\")"))
        .expect("control: another operation's directive stands beside it");
}

#[test]
fn control_read_server_is_unchanged_by_the_create_form() {
    let schema = parse_and_lower_str(&entity_source("    @read server \"looked up before any viewer exists\""))
        .expect("lowers");
    let waivers = ticket_reply(&schema).access_waivers.as_ref().expect("recorded");
    assert_eq!(waivers.read_server.as_deref(), Some("looked up before any viewer exists"));
    assert_eq!(waivers.create_server, None);
}

#[test]
fn create_server_stands_beside_a_create_predicate_that_governs_viewer_steps() {
    for directives in [
        "    @create server \"the sign-in binder writes a first row\"\n    @create (= @user.role \"owner\")",
        "    @create (= @user.role \"owner\")\n    @create server \"the sign-in binder writes a first row\"",
    ] {
        let schema = parse_and_lower_str(&entity_source(directives)).expect("lowers");
        let reply = ticket_reply(&schema);
        assert!(reply.create_policy.is_some(), "{directives:?}");
        assert_eq!(
            reply.access_waivers.as_ref().and_then(|w| w.create_server.as_deref()),
            Some("the sign-in binder writes a first row"),
            "{directives:?}"
        );
    }
}

/// EXEC-FIELD-4: `@<op> anyone` opens one write to every viewer, the anonymous one included, as a fact of the IR.
#[test]
fn anyone_records_an_open_write_apart_from_none_and_from_a_predicate() {
    let schema = parse_and_lower_str(&entity_source("    @create anyone\n    @update anyone\n    @delete anyone"))
        .expect("lowers");
    let reply = ticket_reply(&schema);
    assert!(reply.create_policy.is_none() && reply.update_policy.is_none() && reply.delete_policy.is_none());
    let waivers = reply.access_waivers.as_ref().expect("recorded");
    assert!(waivers.create_anyone && waivers.update_anyone && waivers.delete_anyone, "{waivers:?}");
    assert_eq!((waivers.create.as_deref(), waivers.update.as_deref(), waivers.delete.as_deref()), (None, None, None));
}

#[test]
fn control_none_does_not_open_a_write_to_anyone() {
    let schema = parse_and_lower_str(&entity_source("    @create none \"the composing program decides\"")).expect("lowers");
    let waivers = ticket_reply(&schema).access_waivers.as_ref().expect("recorded");
    assert!(!waivers.create_anyone);
    assert_eq!(waivers.create.as_deref(), Some("the composing program decides"));
}

#[test]
fn anyone_stands_alone_and_is_not_a_read_rule() {
    let message = |directives: &str| match parse_and_lower_str(&entity_source(directives)) {
        Ok(_) => panic!("expected a parse error for {directives:?}"),
        Err(err) => err.to_string(),
    };
    assert!(message("    @create anyone\n    @create none \"x\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @create (= 1 1)\n    @create anyone").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @create anyone\n    @create server \"r\"").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @update anyone\n    @update anyone").contains("ELOLO_DUPLICATE_ACCESS_DIRECTIVE"));
    assert!(message("    @read anyone").contains("ELOLO_READ_ANYONE"));
    assert!(message("    @create anyone \"a reason\"").contains("ELOLO_ANYONE_TAKES_NO_REASON"));
    parse_and_lower_str(&entity_source("    @create anyone\n    @update (= @user.role \"agent\")"))
        .expect("control: another operation's directive stands beside it");
}
