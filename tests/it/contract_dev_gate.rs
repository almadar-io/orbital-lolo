//! C-LOLO-CONTRACT-SLICE-STALE-DEV (closed): the parse-time `uses`-import
//! contract check reads the loaded behavior-contract ladder
//! (`registry::LoloContracts`). It used to degrade an unknown-member error to
//! a skip under a dev-mode flag because the baked slice could lag the live
//! registries; that carve-out is gone — the check is now a hard error
//! unconditionally, in every mode. Resolves the real installed `@almadar/std`
//! package (Phase 2: no embedded fallback) so the trait/config names below
//! (`ModalRecordModal`, its `title` config key) are checked against the real
//! contract shape.

use orbital_lolo::{parse_and_lower_str_with, LowerOptions};
use std::path::Path;

const UNKNOWN_MEMBER_LOLO: &str = r#"
orbital DevGateOrbital {
  uses Modal from "std/behaviors/std-modal"

  entity Item [persistent: items] {
    id : string!
    name : string
  }

  trait ItemModal = Modal.traits.TotallyNotARealTrait -> Item {
  }
}
"#;

fn std_options() -> LowerOptions {
    let pkg = orbital_test_support::installed_package(
        "almadar-std",
        Path::new(env!("CARGO_MANIFEST_DIR")),
    );
    LowerOptions {
        packages: vec![pkg],
        ..Default::default()
    }
}

#[test]
fn unknown_trait_ref_always_errors() {
    let options = std_options();

    let err = parse_and_lower_str_with(UNKNOWN_MEMBER_LOLO, &options)
        .expect_err("unknown trait member on a known behavior must error");
    let msg = err.to_string();
    assert!(
        msg.contains("TotallyNotARealTrait"),
        "error names the unknown member: {msg}"
    );

    // Check 3.4 (typed config overrides) reads the same contracts ladder, so
    // it must error just as unconditionally.
    let cfg_err = parse_and_lower_str_with(CONFIG_TYPE_MISMATCH_LOLO, &options)
        .expect_err("a number on a string-typed knob must error");
    assert!(
        cfg_err.to_string().contains("title"),
        "error names the mismatched config key: {cfg_err}"
    );
}

/// Check 3.4 (typed config overrides) reads the same contracts ladder as the
/// unknown-member checks above.
const CONFIG_TYPE_MISMATCH_LOLO: &str = r#"
orbital DevGateConfigOrbital {
  uses Modal from "std/behaviors/std-modal"

  entity Item [persistent: items] {
    id : string!
    name : string
  }

  trait ItemModal = Modal.traits.ModalRecordModal -> Item {
    config {
      title: 42
    }
  }
}
"#;

/// G-STD-498: a `!` knob with no default (`label : MessageKey!` on std-rasm-textfield) must be supplied at the call site.
const RASM_TEXTFIELD_NO_LABEL_LOLO: &str = r#"
orbital RequiredKnobOrbital {
  uses TextField from "std/behaviors/std-rasm-textfield"

  entity Form [runtime] {
    id : string!
  }

  trait Name = TextField.traits.RasmTextField -> Form {
    config {
      id: "name"
    }
  }
}
"#;

#[test]
fn a_required_message_key_knob_left_out_of_a_call_site_is_refused() {
    let err = parse_and_lower_str_with(RASM_TEXTFIELD_NO_LABEL_LOLO, &std_options())
        .expect_err("a call site that omits the required `label` knob must be refused");
    let msg = err.to_string();
    assert!(msg.contains("label") && msg.contains("required"), "error names the missing knob: {msg}");
}

#[test]
fn a_required_message_key_knob_supplied_at_a_call_site_lowers() {
    let source = RASM_TEXTFIELD_NO_LABEL_LOLO.replace("id: \"name\"", "id: \"name\"\n      label: \"name\"");
    parse_and_lower_str_with(&source, &std_options()).expect("a call site that supplies the required knob lowers");
}
