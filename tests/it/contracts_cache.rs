//! A lowering reads the behavior contracts of every installed package. Live
//! behavior packages make one `orb resolve` lower dozens of imported `.lolo`
//! files, so the contracts are loaded once per process per set of packages, and
//! an edited `.lolo` is seen on the next lookup.

use orbital_core_base::behavior_packages::discover;
use orbital_lolo::registry::LoloContracts;
use std::sync::Arc;

const LOLO: &str = "app zz-new [version: \"1.0.0\", description: \"x\"]\norbital ZzOrbital {\n  entity ZzView [runtime] {\n    id : string!\n  }\n  trait ZzBar -> @rebindable ZzView {\n    initial: idle\n    state idle {\n      INIT -> idle\n        (render-ui main { type: typography, content: \"x\" })\n    }\n  }\n  page \"/zz\" as ZzPage -> ZzBar\n}\n";

#[test]
fn unchanged_packages_load_once_and_a_new_lolo_is_seen() {
    let tmp = tempfile::tempdir().unwrap();
    let pkg = orbital_test_support::fake_package(tmp.path(), "@almadar/std", "almadar-std", "1.0.0", &[]);
    orbital_test_support::link_installed_core(tmp.path(), std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
    let packages = discover(tmp.path(), &tmp.path().join("store")).unwrap();
    let first = LoloContracts::load_shared(&packages).unwrap();
    let again = LoloContracts::load_shared(&packages).unwrap();
    assert!(Arc::ptr_eq(&first, &again), "an unchanged package set is not loaded again");
    assert!(first.get_behavior("zz-new", &Default::default()).unwrap().is_none(), "control: not yet authored");

    std::fs::write(pkg.join("behaviors/lolo/zz-new.lolo"), LOLO).unwrap();
    let behavior = first.get_behavior("zz-new", &Default::default()).unwrap().expect("a new .lolo is derived on demand");
    assert!(behavior.has_trait("ZzBar"));
}

#[test]
fn under_an_immutable_root_a_second_open_reads_the_index_and_the_contract_without_touching_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let canonical = root.canonicalize().unwrap();
    orbital_core_base::read_set::declare_immutable_roots(vec![root.clone(), canonical]).expect("this test binary declares the roots once");
    let pkg = orbital_test_support::fake_package(&root, "@almadar/std", "almadar-std", "1.0.0", &[]);
    orbital_test_support::link_installed_core(&root, std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
    std::fs::write(pkg.join("behaviors/lolo/zz-first.lolo"), LOLO.replace("ZzBar", "ZzFirst").replace("ZzOrbital", "ZzOne")).unwrap();
    let packages = discover(&root, &root.join("store")).unwrap();
    let contracts = LoloContracts::load_shared(&packages).unwrap();
    assert!(contracts.get_behavior("zz-first", &Default::default()).unwrap().expect("first open").has_trait("ZzFirst"));

    std::fs::write(pkg.join("behaviors/lolo/zz-first.lolo"), LOLO.replace("ZzBar", "ZzEdited").replace("ZzOrbital", "ZzOne")).unwrap();
    std::fs::write(pkg.join("behaviors/lolo/zz-late.lolo"), LOLO).unwrap();
    let second = LoloContracts::load_shared(&discover(&root, &root.join("store")).unwrap()).unwrap();
    assert!(second.get_behavior("zz-first", &Default::default()).unwrap().expect("second open").has_trait("ZzFirst"), "the contract is the first open's: the file was not read again");
    assert!(second.get_behavior("zz-late", &Default::default()).unwrap().is_none(), "the folder was not walked again");
}
