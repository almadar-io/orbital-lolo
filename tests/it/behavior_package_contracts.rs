//! Behavior-package contract resolution (ruling 3, `Almadar_Behavior_Packages.md`
//! §5): the loader finds a `uses`-imported behavior's parse-time contract in
//! an INSTALLED package's `.lolo` sources (`orb.source`) — `@almadar/std`
//! included, no embedded fallback (Phase 2). A package declaring no source has
//! no contracts and is an error.
//!
//! No chdir, no env: every case builds a `BehaviorPackage` fixture pointing at
//! a temp dir and passes it through `LowerOptions`, so filesystem discovery
//! (`orbital_core::behavior_packages::discover`) is never exercised here —
//! that's Wave 1's `orbital-core` test suite.

use orbital_core_base::behavior_packages::BehaviorPackage;
use orbital_lolo::{parse_and_lower_str_with, LoloError, LowerError, LowerOptions};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// A behavior `.lolo` publishing one trait per name in `traits`.
fn behavior_lolo(key: &str, traits: &[&str]) -> String {
    let mut out = format!("app {key} [version: \"1.0.0\", description: \"fixture\"]\norbital FixtureOrbital {{\n  entity FixtureView [runtime] {{\n    id : string!\n  }}\n");
    for t in traits {
        out.push_str(&format!(
            "  trait {t} -> @rebindable FixtureView {{\n    initial: idle\n    state idle {{\n      INIT -> idle\n        (render-ui main {{ type: typography, content: \"x\" }})\n    }}\n  }}\n  page \"/{t}\" as {t}Page -> {t}\n"
        ));
    }
    out.push_str("}\n");
    out
}

/// Writes a minimal installed-package layout (`package.json` + a `.lolo` tree
/// publishing `behaviors`, each `(key, traits)`) under `tmp`, and returns the
/// `BehaviorPackage` L1 resolves against — bypassing `discover()` entirely,
/// per this file's no-chdir/no-env rule. `with_source: false` declares only a
/// materialized registry.
fn package(
    tmp: &Path,
    name: &str,
    prefix: &str,
    version: &str,
    behaviors: &[(&str, &[&str])],
    with_source: bool,
) -> BehaviorPackage {
    let root = tmp.join(name.replace(['/', '@'], "_"));
    let registry = root.join("behaviors/registry");
    let source = root.join("behaviors/lolo");
    fs::create_dir_all(&registry).expect("mkdir registry");
    fs::create_dir_all(&source).expect("mkdir source");
    for (key, traits) in behaviors {
        fs::write(source.join(format!("{key}.lolo")), behavior_lolo(key, traits)).expect("write lolo");
    }

    let package_json = serde_json::json!({
        "name": name,
        "version": version,
        "orb": {
            "prefix": prefix,
            "registry": "behaviors/registry",
            "language": ">=0.0.0",
        },
    });
    fs::write(
        root.join("package.json"),
        serde_json::to_string_pretty(&package_json).unwrap(),
    )
    .expect("write package.json");

    BehaviorPackage {
        name: name.to_string(),
        version: version.to_string(),
        prefix: prefix.to_string(),
        root,
        registry: orbital_core_base::behavior_packages::RegistrySource::Materialized(registry),
        files: Vec::new(),
        lolo_source: with_source.then_some(source),
        vectors: None,
        sidecars: Vec::new(),
        language_range: ">=0.0.0".to_string(),
        std_peer_range: None,
        core_range: None,
        is_link: false,
    }
}

/// A `.lolo` orbital that `uses` one behavior and references `Alias.traits.<member>`.
fn using_lolo(from: &str, member: &str) -> String {
    format!(
        r#"
orbital FixtureOrbital {{
  uses Widget from "{from}"

  entity Item [persistent: items] {{
    id : string!
  }}

  trait ItemWidget = Widget.traits.{member} -> Item {{
  }}
}}
"#
    )
}

/// A minimal installed `@almadar/std` package with no declared behaviors.
/// Every lower now requires SOME installed std (Phase 2, ruling 1 —
/// `LoloContracts::load` errors otherwise) even when a test's source only
/// exercises a non-std package's contracts.
fn minimal_std_package(tmp: &Path) -> BehaviorPackage {
    package(tmp, "@almadar/std", "almadar-std", "0.0.1", &[], true)
}

fn lower_error(source: &str, options: &LowerOptions) -> LowerError {
    match parse_and_lower_str_with(source, options).expect_err("must fail to lower") {
        LoloError::Lower { inner, .. } => inner.innermost().clone(),
        other => panic!("expected a LowerError, got {other:?}"),
    }
}

#[test]
fn behavior_key_from_path_strips_the_prefix_segment() {
    assert_eq!(
        orbital_lolo::registry::behavior_key_from_path("almadar-behaviors/fake-test-widget"),
        "fake-test-widget"
    );
}

#[test]
fn a_behavior_only_in_an_installed_io_package_is_found_and_validates() {
    let tmp = TempDir::new().unwrap();
    let behaviors: &[(&str, &[&str])] = &[("fake-test-widget", &["Basic"])];
    let pkg = package(tmp.path(), "@almadar-io/behaviors", "almadar-behaviors", "0.0.1", behaviors, true);
    let options = LowerOptions {
        packages: vec![minimal_std_package(tmp.path()), pkg],
        ..Default::default()
    };

    let source = using_lolo("almadar-behaviors/fake-test-widget", "Basic");
    parse_and_lower_str_with(&source, &options)
        .expect("Basic is declared on fake-test-widget in the installed package's contracts");
}

#[test]
fn an_unknown_member_on_a_live_package_behavior_is_a_hard_error() {
    let tmp = TempDir::new().unwrap();
    let behaviors: &[(&str, &[&str])] = &[("fake-test-widget", &["Basic"])];
    let pkg = package(tmp.path(), "@almadar-io/behaviors", "almadar-behaviors", "0.0.1", behaviors, true);
    let options = LowerOptions {
        packages: vec![minimal_std_package(tmp.path()), pkg],
        ..Default::default()
    };

    let source = using_lolo("almadar-behaviors/fake-test-widget", "NotReal");
    let err = lower_error(&source, &options);
    assert!(
        matches!(&err, LowerError::UnknownTraitRef { member, .. } if member == "NotReal"),
        "expected UnknownTraitRef naming NotReal, got {err}"
    );
}

#[test]
fn an_unknown_trait_error_lists_the_traits_the_behavior_declares() {
    let tmp = TempDir::new().unwrap();
    let behaviors: &[(&str, &[&str])] = &[("fake-test-widget", &["Other", "Basic"])];
    let pkg = package(
        tmp.path(),
        "@almadar-io/behaviors",
        "almadar-behaviors",
        "0.0.1",
        behaviors,
        true,
    );
    let options = LowerOptions {
        packages: vec![minimal_std_package(tmp.path()), pkg],
        ..Default::default()
    };

    let err = lower_error(
        &using_lolo("almadar-behaviors/fake-test-widget", "NotReal"),
        &options,
    );
    assert!(
        matches!(&err, LowerError::UnknownTraitRef { declares, .. }
            if declares == &["Basic".to_string(), "Other".to_string()]),
        "expected the declared traits in name order, got {err}"
    );
    assert!(
        err.to_string().contains("it declares Basic, Other"),
        "got {err}"
    );
}

#[test]
fn an_unknown_trait_error_names_the_installed_behavior_that_declares_it() {
    let tmp = TempDir::new().unwrap();
    let behaviors: &[(&str, &[&str])] = &[("fake-test-widget", &["Basic"]), ("fake-test-band", &["BandRender"])];
    let pkg = package(tmp.path(), "@almadar-io/behaviors", "almadar-behaviors", "0.0.1", behaviors, true);
    let options = LowerOptions { packages: vec![minimal_std_package(tmp.path()), pkg], ..Default::default() };

    let err = lower_error(&using_lolo("almadar-behaviors/fake-test-widget", "BandRender"), &options);
    assert!(
        matches!(&err, LowerError::UnknownTraitRef { declared_by, .. }
            if declared_by == &["almadar-behaviors/fake-test-band".to_string()]),
        "expected the behavior that declares BandRender, got {err}"
    );
    assert!(err.to_string().contains("BandRender is declared by almadar-behaviors/fake-test-band"), "got {err}");

    let control = lower_error(&using_lolo("almadar-behaviors/fake-test-widget", "NotReal"), &options);
    assert!(
        matches!(&control, LowerError::UnknownTraitRef { declared_by, .. } if declared_by.is_empty()),
        "control: a trait no installed behavior declares names none, got {control}"
    );
    assert!(control.to_string().contains("check the name with `orb reference`"), "got {control}");
}

#[test]
fn control_an_unknown_trait_on_a_behavior_with_no_traits_says_it_declares_none() {
    let tmp = TempDir::new().unwrap();
    let behaviors: &[(&str, &[&str])] = &[("fake-test-widget", &[])];
    let pkg = package(
        tmp.path(),
        "@almadar-io/behaviors",
        "almadar-behaviors",
        "0.0.1",
        behaviors,
        true,
    );
    let options = LowerOptions {
        packages: vec![minimal_std_package(tmp.path()), pkg],
        ..Default::default()
    };

    let err = lower_error(
        &using_lolo("almadar-behaviors/fake-test-widget", "NotReal"),
        &options,
    );
    assert!(
        err.to_string().contains("it declares no traits"),
        "got {err}"
    );
}

#[test]
fn the_same_behavior_name_in_two_non_std_packages_is_ambiguous() {
    let tmp = TempDir::new().unwrap();
    let behaviors: &[(&str, &[&str])] = &[("shared-widget", &["Basic"])];
    let pkg_a = package(tmp.path(), "@fixture/pkg-a", "pkg-a", "1.0.0", behaviors, true);
    let pkg_b = package(tmp.path(), "@fixture/pkg-b", "pkg-b", "1.0.0", behaviors, true);
    let options = LowerOptions {
        packages: vec![minimal_std_package(tmp.path()), pkg_a, pkg_b],
        ..Default::default()
    };

    // L1 resolves by bare behavior name (`behavior_key_from_path`), so which
    // package's prefix the `uses` path names is irrelevant to the ambiguity —
    // both packages declare `shared-widget`.
    let source = using_lolo("pkg-a/shared-widget", "Basic");
    let err = lower_error(&source, &options);
    assert!(
        matches!(&err, LowerError::AmbiguousBehavior { name, .. } if name == "shared-widget"),
        "expected AmbiguousBehavior naming shared-widget, got {err}"
    );
}

#[test]
fn an_installed_std_package_is_authoritative_with_no_fallback() {
    let tmp = TempDir::new().unwrap();
    // std-modal IS declared here (so the lookup doesn't skip as "unknown
    // import"), but WITHOUT `ModalRecordModal`. There is no embedded slice to
    // fall back to (Phase 2) — a miss on the installed std is simply a miss.
    let behaviors: &[(&str, &[&str])] = &[("std-modal", &["Other"])];
    let pkg = package(tmp.path(), "@almadar/std", "almadar-std", "0.0.1", behaviors, true);
    let options = LowerOptions {
        packages: vec![pkg],
        ..Default::default()
    };

    let source = using_lolo("std/behaviors/std-modal", "ModalRecordModal");
    let err = lower_error(&source, &options);
    assert!(
        matches!(&err, LowerError::UnknownTraitRef { member, behavior, .. }
            if member == "ModalRecordModal" && behavior == "std-modal"),
        "expected UnknownTraitRef against the INSTALLED std-modal, got {err}"
    );
}

#[test]
fn no_installed_std_package_reports_the_install_hint() {
    // `LoloContracts::load` requires an `almadar-std`-prefixed package on
    // EVERY lower (Phase 2, ruling 1) — a completely empty package list
    // fails before any `uses`-import check even runs.
    let source = using_lolo("std/behaviors/std-modal", "ModalRecordModal");
    let options = LowerOptions { packages: vec![], ..Default::default() };
    let err = lower_error(&source, &options);
    assert!(
        matches!(&err, LowerError::BehaviorPackageNotInstalled { package }
            if package == "@almadar/std"),
        "expected the structured not-installed variant naming @almadar/std, got {err}"
    );
    let message = err.to_string();
    assert!(
        message.contains("@almadar/std is not installed")
            && message.contains("run `orb update`")
            && message.contains("--global"),
        "expected the not-installed hint naming both install commands, got {message}"
    );
}

#[test]
fn a_package_declaring_no_source_has_no_contracts_and_is_an_error() {
    let tmp = TempDir::new().unwrap();
    let bare = package(tmp.path(), "@almadar-io/behaviors", "almadar-behaviors", "0.0.1", &[], false);
    let options = LowerOptions { packages: vec![minimal_std_package(tmp.path()), bare], ..Default::default() };
    let source = using_lolo("almadar-behaviors/fake-test-widget", "Basic");
    let err = match parse_and_lower_str_with(&source, &options).expect_err("must fail") {
        LoloError::Lower { inner, .. } => inner.innermost().to_string(),
        other => other.to_string(),
    };
    assert!(
        err.contains("ORB_BEHAVIOR_PACKAGE_NO_SOURCE") && err.contains("@almadar-io/behaviors@0.0.1"),
        "{err}"
    );
}

/// A std atom whose `label` knob holds a catalog key and whose `id` knob is plain text.
fn labelled_atom() -> &'static str {
    r#"app fake-labelled [version: "1.0.0", description: "fixture"]
type Opt = { value : string!, label : MessageKey! }
orbital FixtureOrbital {
  entity FixtureView [runtime] {
    id : string!
  }
  trait Labelled -> @rebindable FixtureView {
    initial: idle
    state idle {
      INIT -> idle
        (render-ui main { type: typography, content: (i18n/t @config.label), title: @config.id, items: (array/map @config.options (fn o (i18n/t @o.label))) })
    }
    config {
      label : MessageKey = "fallback"
      id : string = "x"
      options : [Opt] = []
    }
  }
  page "/l" as LabelledPage -> Labelled
}
"#
}

#[test]
fn a_call_site_message_key_wiring_is_typed_from_the_atom_and_qualified_with_the_caller() {
    let tmp = TempDir::new().unwrap();
    let std = package(tmp.path(), "@almadar/std", "almadar-std", "0.0.1", &[], true);
    fs::write(std.lolo_source.as_ref().unwrap().join("fake-labelled.lolo"), labelled_atom()).unwrap();
    let options = LowerOptions { packages: vec![std], ..Default::default() };
    let source = r#"app site [version: "1.0.0", description: "site", locales: [en]]

uses Atom from "std/behaviors/fake-labelled"

orbital FixtureOrbital {
  entity Item [runtime] {
    id : string!
  }

  trait Begin = Atom.traits.Labelled -> Item {
    config {
      label: "begin"
      id: "begin"
      options: [{ value: "spring", label: "season.spring" }]
    }
  }
}
"#;
    let schema = parse_and_lower_str_with(source, &options).expect("lower");
    let json = serde_json::to_string(&schema).unwrap();
    assert!(json.contains(r#""label":{"type":"MessageKey","default":"site:begin""#), "{json}");
    assert!(json.contains(r#""id":{"type":"unknown","default":"begin""#), "control: a string knob stays as written: {json}");
    assert!(json.contains(r#"{"value":"spring","label":"site:season.spring"}"#), "a key inside a record list takes the caller's name: {json}");
}

fn labelled_organism() -> &'static str {
    r#"app fake-landing [version: "1.0.0", description: "fixture"]
uses Atom from "std/behaviors/fake-labelled"
orbital LandingOrbital {
  entity LandingView [runtime] {
    id : string!
  }
  trait Title = Atom.traits.Labelled -> LandingView {
    config {
      label: "title"
      id: "title"
    }
  }
  page "/landing" as LandingPage -> Title
}
"#
}

#[test]
fn an_imported_orbitals_trait_override_types_a_message_key_from_the_atom_and_qualifies_it_with_the_caller() {
    let tmp = TempDir::new().unwrap();
    let std = package(tmp.path(), "@almadar/std", "almadar-std", "0.0.1", &[], true);
    let src = std.lolo_source.as_ref().unwrap();
    fs::write(src.join("fake-labelled.lolo"), labelled_atom()).unwrap();
    fs::write(src.join("fake-landing.lolo"), labelled_organism()).unwrap();
    let options = LowerOptions { packages: vec![std], ..Default::default() };
    let source = r#"app site [version: "1.0.0", description: "site", locales: [en]]

uses Landing from "std/behaviors/fake-landing"

orbital Page = Landing.orbitals.LandingOrbital {
  traits {
    Title { config { label: "headline" id: "headline" } }
  }
}
"#;
    let schema = parse_and_lower_str_with(source, &options).expect("lower");
    let json = serde_json::to_string(&schema).unwrap();
    assert!(json.contains(r#""label":{"type":"MessageKey","default":"site:headline""#), "{json}");
    assert!(json.contains(r#""id":{"type":"unknown","default":"headline""#), "control: a string knob stays as written: {json}");
}
