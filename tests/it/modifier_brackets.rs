//! App and page modifiers share one `[key: value, …]` bracket grammar:
//! `app NAME [version: …, description: …, theme: …, locales: […], …]` and
//! `page "/p" -> A, B [view: …, access: …, title: …]`.

use orbital_core_base::schema::{PageAccess, PageIndexing, PageMeta, PageRef};
use orbital_lolo::{format_program, parse_and_lower_str, parse_str};

const BODY: &str = r#"
orbital Home {
  entity HomeState [runtime] {
    id : string!
  }

  trait HomeView -> HomeState {
    initial: idle

    state idle {
      INIT -> idle
        (render-ui main { type: typography, content: (i18n/t "hero.title") })
    }
  }

  page "/" as HomePage -> HomeView
}
"#;

const LEGACY_HEADER: &str = r#"app std-home "1.0.0"
"The home page"
theme "orb-light"
locales [en, ar, sl]
public "./public"
"#;

const BRACKET_HEADER: &str = r#"app std-home [
  version: "1.0.0",
  description: "The home page",
  theme: "orb-light",
  locales: [en, ar, sl],
  public: "./public"
]
"#;

/// The lowered program as JSON with minted ids and the ledger removed, so two
/// parses of equivalent source compare equal.
fn shape(source: &str) -> serde_json::Value {
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(map) => {
                map.remove("ledger");
                for value in map.values_mut() {
                    strip(value);
                }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            serde_json::Value::String(s) => {
                let minted = s.len() == 30
                    && ["orb_", "ent_", "trt_", "evt_", "pag_"]
                        .iter()
                        .any(|p| s.starts_with(p));
                if minted {
                    *s = "ID".to_string();
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(parse_and_lower_str(source).expect("lower")).unwrap();
    strip(&mut value);
    value
}

fn program(header: &str) -> String {
    format!("{header}{BODY}")
}

fn with_page(options: &str) -> String {
    program(BRACKET_HEADER).replace(
        r#"page "/" as HomePage -> HomeView"#,
        &format!(r#"page "/" as HomePage -> HomeView {options}"#),
    )
}

fn inline_page(source: &str) -> orbital_core_base::schema::PageDefinition {
    let schema = parse_and_lower_str(source).expect("lower");
    match &schema.orbitals[0].pages.as_ref().expect("pages")[0] {
        PageRef::Inline(p) => p.clone(),
        other => panic!("expected inline page, got {other:?}"),
    }
}

#[test]
fn the_legacy_header_is_a_lowering_error_naming_the_bracket_form() {
    let err = parse_and_lower_str(&program(LEGACY_HEADER)).unwrap_err().to_string();
    assert!(err.contains("ORB_L_APP_HEADER_LEGACY"), "{err}");
    assert!(err.contains("app NAME [ version:"), "{err}");
    parse_and_lower_str(&program(BRACKET_HEADER)).expect("control: the bracket form lowers");
}

#[test]
fn the_legacy_header_is_marked_and_the_bracket_is_not() {
    assert!(parse_str(&program(LEGACY_HEADER)).unwrap().app.legacy_lines);
    assert!(
        !parse_str(&program(BRACKET_HEADER))
            .unwrap()
            .app
            .legacy_lines
    );
}

#[test]
fn control_a_bare_app_line_is_not_legacy() {
    let p = parse_str(&program("app std-home\n")).unwrap();
    assert!(!p.app.legacy_lines);
    assert_eq!(p.app.description, None);
}

#[test]
fn site_modifiers_lower_into_schema_site() {
    let header = r#"app std-home [
  version: "1.0.0",
  origin: "https://orb.almadar.io",
  icon: "/favicon.svg",
  siteName: "Orb",
  signIn: "/login"
]
"#;
    let site = parse_and_lower_str(&program(header))
        .unwrap()
        .site
        .expect("site");
    assert_eq!(site.origin.as_deref(), Some("https://orb.almadar.io"));
    assert_eq!(site.icon.as_deref(), Some("/favicon.svg"));
    assert_eq!(site.name.as_deref(), Some("Orb"));
    assert_eq!(site.sign_in.as_deref(), Some("/login"));
}

const THEMES_HEADER: &str = r#"app std-home [
  version: "1.0.0",
  theme: "almadar-light",
  themes: ["almadar-dark", "clay-light"]
]
"#;

#[test]
fn the_themes_a_program_switches_to_lower_into_schema_themes() {
    let schema = parse_and_lower_str(&program(THEMES_HEADER)).expect("lower");
    assert_eq!(theme_names(&schema), vec!["almadar-dark", "clay-light"]);
    assert!(matches!(
        schema.theme,
        Some(orbital_core_base::schema::ThemeRef::Reference(ref k)) if k == "almadar-light"
    ));
}

#[test]
fn control_no_themes_modifier_means_no_themes() {
    assert!(parse_and_lower_str(&program(BRACKET_HEADER))
        .unwrap()
        .themes
        .is_none());
}

/// Each entry of the lowered `themes`: a registry key as written, an inline theme as `inline:<name>`.
fn theme_names(schema: &orbital_core_base::schema::OrbitalSchema) -> Vec<String> {
    schema
        .themes
        .iter()
        .flatten()
        .map(|theme| match theme {
            orbital_core_base::schema::ThemeRef::Reference(key) => key.clone(),
            orbital_core_base::schema::ThemeRef::Inline(definition) => format!("inline:{}", definition.name),
        })
        .collect()
}

const OWN_THEMES_HEADER: &str = r##"app std-home [
  version: "1.0.0",
  theme: "almadar-light",
  themes: ["clay-light", {
    name: "brand-serif"
    displayName: "Brand, serif"
    tokens {
      colors {
        primary: "#111111"
      }
      typeScale {
        displayFamily: "Amiri, serif"
      }
    }
    variants {
      dark {
        colors {
          primary: "#eeeeee"
        }
      }
    }
  }]
]
"##;

#[test]
fn a_themes_entry_may_define_a_theme_inline_beside_a_registry_key() {
    let schema = parse_and_lower_str(&program(OWN_THEMES_HEADER)).expect("lower");
    assert_eq!(theme_names(&schema), vec!["clay-light", "inline:brand-serif"]);
    let own = schema.themes.as_ref().and_then(|themes| themes[1].as_inline()).expect("the inline entry");
    assert_eq!(own.display_name.as_deref(), Some("Brand, serif"));
    assert_eq!(
        own.tokens.type_scale.as_ref().and_then(|scale| scale.display_family.as_deref()),
        Some("Amiri, serif")
    );
    assert!(own.variants.as_ref().is_some_and(|variants| variants.contains_key("dark")));
}

#[test]
fn edge_an_inline_themes_entry_needs_a_name() {
    let header = "app std-home [version: \"1.0.0\", themes: [{\n  displayName: \"Brand\"\n}]]\n";
    assert!(parse_and_lower_str(&program(header)).is_err());
}

#[test]
fn edge_a_themes_entry_is_a_key_or_an_inline_theme_and_nothing_else() {
    let header = "app std-home [version: \"1.0.0\", themes: [brand]]\n";
    assert!(parse_and_lower_str(&program(header)).is_err());
}

#[test]
fn own_themes_survive_format_and_unlower() {
    let schema = parse_and_lower_str(&program(OWN_THEMES_HEADER)).expect("lower");
    let wire = |schema: &orbital_core_base::schema::OrbitalSchema| serde_json::to_value(&schema.themes).unwrap();
    let formatted = format_program(&parse_str(&program(OWN_THEMES_HEADER)).expect("parse"));
    assert_eq!(wire(&parse_and_lower_str(&formatted).expect("reparse")), wire(&schema), "{formatted}");
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(wire(&parse_and_lower_str(&text).expect("lower the unlowered text")), wire(&schema), "{text}");
}

#[test]
fn themes_survive_format_and_unlower() {
    let schema = parse_and_lower_str(&program(THEMES_HEADER)).expect("lower");
    let formatted = format_program(&parse_str(&program(THEMES_HEADER)).expect("parse"));
    assert!(
        formatted.contains("themes: [\"almadar-dark\", \"clay-light\"]"),
        "{formatted}"
    );
    assert_eq!(theme_names(&parse_and_lower_str(&formatted).expect("reparse")), theme_names(&schema));
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(theme_names(&parse_and_lower_str(&text).expect("lower the unlowered text")), theme_names(&schema));
}

const ENTRIES_HEADER: &str = "app std-home [\n  version: \"1.0.0\",\n  signIn: \"/login\",\n  entries: [\"/cli-auth\", \"/invite/:code\"]\n]\n";

#[test]
fn outside_entry_routes_lower_into_schema_site_entries() {
    let schema = parse_and_lower_str(&program(ENTRIES_HEADER)).expect("lower");
    let site = schema.site.clone().expect("site");
    assert_eq!(site.entries, vec!["/cli-auth".to_string(), "/invite/:code".to_string()]);
    assert_eq!(site.sign_in.as_deref(), Some("/login"), "beside signIn, which it leaves alone");
    assert_eq!(
        serde_json::to_value(&schema).unwrap()["site"]["entries"],
        serde_json::json!(["/cli-auth", "/invite/:code"]),
        "the .orb key is site.entries"
    );
    let empty = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", signIn: \"/login\", entries: []]\n")).expect("lower");
    assert!(empty.site.expect("site").entries.is_empty(), "edge: an empty list declares no entry");
}

#[test]
fn control_no_entries_modifier_writes_no_entries_key() {
    let schema = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", signIn: \"/login\"]\n")).expect("lower");
    assert!(schema.site.as_ref().expect("site").entries.is_empty());
    assert!(serde_json::to_value(&schema).unwrap()["site"].get("entries").is_none());
    let only = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", entries: [\"/cli-auth\"]]\n")).expect("lower");
    assert_eq!(only.site.expect("entries alone make a site").entries, vec!["/cli-auth".to_string()]);
}

#[test]
fn entries_survive_format_and_unlower() {
    let schema = parse_and_lower_str(&program(ENTRIES_HEADER)).expect("lower");
    let formatted = format_program(&parse_str(&program(ENTRIES_HEADER)).expect("parse"));
    assert!(formatted.contains("entries: [\"/cli-auth\", \"/invite/:code\"]"), "{formatted}");
    assert_eq!(parse_and_lower_str(&formatted).expect("reparse").site, schema.site);
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(parse_and_lower_str(&text).expect("lower the unlowered text").site, schema.site);
}

#[test]
fn an_entries_value_that_is_no_list_of_strings_is_rejected() {
    let not_a_list = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", entries: \"/cli-auth\"]\n")).unwrap_err().to_string();
    assert!(not_a_list.contains("expected ["), "as every list modifier (`themes`, `egress`): {not_a_list}");
    for header in [
        "app std-home [version: \"1.0.0\", entries: [cliAuth]]\n",
        "app std-home [version: \"1.0.0\", entries: [\"/cli-auth\", 3]]\n",
    ] {
        let err = parse_and_lower_str(&program(header)).unwrap_err().to_string();
        assert!(err.contains("ORB_L_OPTION_VALUE"), "{header}: {err}");
    }
    assert!(parse_and_lower_str(&program("app std-home [version: \"1.0.0\", entries: [\"/cli-auth\"]]\n")).is_ok(), "control");
}

#[test]
fn control_no_site_modifiers_means_no_site() {
    assert!(parse_and_lower_str(&program(BRACKET_HEADER))
        .unwrap()
        .site
        .is_none());
}

#[test]
fn the_bracket_takes_commas_or_newlines_and_one_line() {
    let one_line = "app std-home [version: \"1.0.0\", description: \"The home page\", theme: \"orb-light\", locales: [en, ar, sl], public: \"./public\"]\n";
    let no_commas = "app std-home [\n  version: \"1.0.0\",\n  description: \"The home page\"\n  theme: \"orb-light\"\n  locales: [en ar sl]\n  public: \"./public\"\n]\n";
    let expected = shape(&program(BRACKET_HEADER));
    for header in [one_line, no_commas] {
        assert_eq!(shape(&program(header)), expected, "{header}");
    }
}

#[test]
fn an_inline_theme_block_is_a_bracket_value() {
    let header = "app std-home [\n  version: \"1.0.0\",\n  theme: {\n    name: \"brand\"\n    tokens { colors { primary: \"#123456\" } }\n  },\n  locales: [en]\n]\n";
    let schema = parse_and_lower_str(&program(header)).expect("lower");
    assert!(matches!(
        schema.theme,
        Some(orbital_core_base::schema::ThemeRef::Inline(_))
    ));
    assert_eq!(schema.locales, Some(vec!["en".to_string()]));
}

#[test]
fn an_unknown_app_modifier_is_rejected() {
    let err =
        parse_and_lower_str(&program("app std-home [version: \"1.0.0\", colour: \"red\"]\n")).unwrap_err();
    assert!(err.to_string().contains("ORB_L_OPTION_UNKNOWN"), "{err}");
}

#[test]
fn a_duplicate_app_modifier_is_rejected() {
    let err = parse_and_lower_str(&program(
        "app std-home [version: \"1.0.0\", theme: \"a-light\", theme: \"b-light\"]\n",
    ))
    .unwrap_err();
    assert!(err.to_string().contains("ORB_L_OPTION_DUPLICATE"), "{err}");
}

#[test]
fn a_non_string_site_value_is_rejected() {
    let err = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", origin: orb]\n")).unwrap_err();
    assert!(err.to_string().contains("ORB_L_OPTION_VALUE"), "{err}");
}

#[test]
fn page_modifiers_lower_onto_the_page() {
    let page = inline_page(&with_page(
        "[\n  access: public,\n  indexing: index,\n  title: \"Home\",\n  description: (i18n/t \"meta.description\")\n]",
    ));
    assert_eq!(page.access, Some(PageAccess::Public));
    assert_eq!(page.indexing, Some(PageIndexing::Index));
    assert_eq!(page.title, Some(PageMeta::Literal("Home".to_string())));
    assert_eq!(
        page.description,
        Some(PageMeta::message("std-home:meta.description"))
    );
}

#[test]
fn control_omitted_page_modifiers_stay_absent() {
    let page = inline_page(&program(BRACKET_HEADER));
    assert_eq!((page.access, page.indexing), (None, None));
    assert!(page.title.is_none() && page.description.is_none());
    let json = serde_json::to_string(&page).unwrap();
    for key in ["access", "indexing", "title", "description"] {
        assert!(!json.contains(&format!("\"{key}\"")), "{json}");
    }
}

#[test]
fn legacy_page_options_still_parse_alongside_new_ones() {
    let page = inline_page(&with_page(
        "[view: list, entity: HomeState, initial, access: authenticated]",
    ));
    assert_eq!(page.view_type.as_deref(), Some("list"));
    assert_eq!(page.primary_entity.as_deref(), Some("HomeState"));
    assert_eq!(page.is_initial, Some(true));
    assert_eq!(page.access, Some(PageAccess::Authenticated));
}

#[test]
fn not_found_lowers_onto_the_page_and_survives_format() {
    let source = with_page("[notFound]");
    let page = inline_page(&source);
    assert_eq!(page.is_not_found, Some(true));
    assert_eq!(page.is_initial, None);
    let formatted = format_program(&parse_str(&source).expect("parse"));
    assert!(formatted.contains("[notFound]"), "{formatted}");
    assert_eq!(inline_page(&formatted).is_not_found, Some(true));
    let control = inline_page(&program(BRACKET_HEADER));
    assert_eq!(control.is_not_found, None);
    assert!(!serde_json::to_string(&control).unwrap().contains("isNotFound"));
}

#[test]
fn not_found_lowers_beside_initial_in_either_order() {
    for options in ["[initial, notFound]", "[notFound, initial]"] {
        let page = inline_page(&with_page(options));
        assert_eq!((page.is_initial, page.is_not_found), (Some(true), Some(true)));
    }
}

#[test]
fn an_unknown_page_modifier_is_rejected_not_dropped() {
    let err = parse_and_lower_str(&with_page("[layout: wide]")).unwrap_err();
    assert!(err.to_string().contains("ORB_L_OPTION_UNKNOWN"), "{err}");
}

#[test]
fn a_duplicate_page_modifier_is_rejected() {
    let err =
        parse_and_lower_str(&with_page("[access: public, access: authenticated]")).unwrap_err();
    assert!(err.to_string().contains("ORB_L_OPTION_DUPLICATE"), "{err}");
}

#[test]
fn an_invalid_access_value_is_rejected() {
    let err = parse_and_lower_str(&with_page("[access: private]")).unwrap_err();
    assert!(err.to_string().contains("ORB_P_ACCESS_INVALID"), "{err}");
}

#[test]
fn an_invalid_indexing_value_is_rejected() {
    let err = parse_and_lower_str(&with_page("[indexing: follow]")).unwrap_err();
    assert!(err.to_string().contains("ORB_P_INDEXING_INVALID"), "{err}");
}

#[test]
fn metadata_bound_to_an_entity_is_rejected() {
    for value in [
        "@entity.name",
        "(str/concat \"a\" \"b\")",
        "(i18n/t @entity.key)",
    ] {
        let err = parse_and_lower_str(&with_page(&format!("[title: {value}]"))).unwrap_err();
        assert!(
            err.to_string().contains("ORB_P_META_FRAME"),
            "{value}: {err}"
        );
    }
}

#[test]
fn many_traits_keep_their_roster_with_a_multiline_bracket() {
    let traits: Vec<String> = (0..18).map(|i| format!("T{i}")).collect();
    let source = format!(
        "{BRACKET_HEADER}orbital Home {{\n  page \"/\" as HomePage -> {} [\n    access: public,\n    title: \"Home\"\n  ]\n}}\n",
        traits.join(", ")
    );
    let prog = parse_str(&source).expect("parse");
    let page = &prog.orbitals[0].pages[0];
    assert_eq!(page.traits, traits);
    assert_eq!(page.access, Some(PageAccess::Public));
}

#[test]
fn a_page_reference_carries_explicit_overrides_and_omits_the_rest() {
    let source = format!(
        "{BRACKET_HEADER}orbital Home {{\n  uses Up from \"./up\"\n  entity HomeState [runtime] {{\n    id : string!\n  }}\n  page \"/x\" = Up.pages.Main [access: authenticated]\n}}\n"
    );
    let schema = parse_and_lower_str(&source).expect("lower");
    match &schema.orbitals[0].pages.as_ref().expect("pages")[0] {
        PageRef::Object(o) => {
            assert_eq!(o.access, Some(PageAccess::Authenticated));
            assert!(o.indexing.is_none() && o.title.is_none());
        }
        other => panic!("expected reference, got {other:?}"),
    }
}

#[test]
fn the_formatter_prints_brackets_and_round_trips() {
    for (source, lowerable) in [
        (program(LEGACY_HEADER), program(BRACKET_HEADER)),
        (
            with_page("[access: public, indexing: noindex, title: (i18n/t \"meta.title\")]"),
            with_page("[access: public, indexing: noindex, title: (i18n/t \"meta.title\")]"),
        ),
    ] {
        let formatted = format_program(&parse_str(&source).expect("parse"));
        assert!(
            formatted.contains("app std-home [\n  version: \"1.0.0\",\n"),
            "{formatted}"
        );
        assert!(
            !formatted.contains("\ntheme \"") && !formatted.contains("\nlocales ["),
            "{formatted}"
        );
        assert_eq!(shape(&lowerable), shape(&formatted), "{formatted}");
        let reparsed = parse_str(&formatted).unwrap();
        assert!(!reparsed.app.legacy_lines);
    }
}

#[test]
fn the_formatter_writes_page_metadata_as_source() {
    let formatted = format_program(
        &parse_str(&with_page(
            "[access: public, title: \"Say \\\"hi\\\"\", description: (i18n/t \"meta.d\")]",
        ))
        .unwrap(),
    );
    assert!(formatted.contains("access: public,"), "{formatted}");
    assert!(formatted.contains(r#"title: "Say \"hi\"","#), "{formatted}");
    assert!(
        formatted.contains(r#"description: (i18n/t "meta.d")"#),
        "{formatted}"
    );
}

#[test]
fn localized_bracket_keys_and_values_lower_like_english() {
    let english = "app Shop [\n  version: \"1.0.0\",\n  theme: \"orb-light\",\n  locales: [en, sl],\n  signIn: \"/prijava\"\n]\norbital Shop {\n  entity Item [runtime] {\n    id : string!\n  }\n  page \"/\" as Home -> View [access: authenticated, indexing: noindex, title: \"Domov\"]\n}\n";
    let slovene = "aplikacija Shop [\n  razlicica: \"1.0.0\",\n  tema: \"orb-light\",\n  jeziki: [en, sl],\n  prijava: \"/prijava\"\n]\norbitala Shop {\n  entiteta Item [runtime] {\n    id : string!\n  }\n  stran \"/\" as Home -> View [dostop: prijavljen, indeksiranje: brezIndeksa, naziv: \"Domov\"]\n}\n";
    assert_eq!(shape(slovene), shape(english));
}

#[test]
fn a_positional_version_is_legacy_and_a_lowering_error() {
    let positional = "app std-home \"1.0.0\" [\n  description: \"The home page\",\n  theme: \"orb-light\",\n  locales: [en, ar, sl],\n  public: \"./public\"\n]\n";
    assert!(parse_str(&program(positional)).unwrap().app.legacy_lines);
    let err = parse_and_lower_str(&program(positional)).unwrap_err().to_string();
    assert!(err.contains("ORB_L_APP_HEADER_LEGACY"), "{err}");
    assert_eq!(parse_and_lower_str(&program(BRACKET_HEADER)).unwrap().version.as_deref(), Some("1.0.0"));
}

#[test]
fn a_version_both_positional_and_in_the_bracket_is_rejected() {
    let err = parse_and_lower_str(&program("app std-home \"1.0.0\" [version: \"2.0.0\"]\n")).unwrap_err();
    assert!(err.to_string().contains("ORB_L_OPTION_DUPLICATE"), "{err}");
}

const GRANTS_PROGRAM: &str = r#"app Shop [
  version: "1.0.0",
  egress: ["https://api.example.org"],
  fs: { "/data/**": [read] },
  stdio: [out],
  deployment: { api: [Orders, Billing], web: [Storefront] }
]

orbital Orders [
  fs: { "/data/orders/**": [read, write, create] },
  exec: ["git"],
  net: { "db.internal:5432": [tcp], "0.0.0.0:8080": [listen] },
  env: ["HOME"],
  stdio: [out, err],
  sys: [memory, power-state],
  desktop: [notify]
] {
  entity Order [runtime] {
    id : string!
  }
}

orbital Billing {
  entity Bill [runtime] {
    id : string!
  }
}

orbital Storefront {
  entity Item [runtime] {
    id : string!
  }
}
"#;

fn grants_error(source: &str) -> String {
    parse_and_lower_str(source).expect_err("must not lower").to_string()
}

#[test]
fn app_and_orbital_grants_lower_beside_egress_and_absent_stays_none() {
    use orbital_core_base::os_grants::{DesktopKind, FsMode, NetKind, StdioKind, SysKind};
    let schema = parse_and_lower_str(GRANTS_PROGRAM).expect("lower");
    let app = schema.os_grants.as_ref().expect("app-level grants");
    assert!(app.fs_allows(std::path::Path::new("/data/a"), FsMode::Read));
    assert!(app.stdio_allows(StdioKind::Out) && !app.stdio_allows(StdioKind::Err));
    let units = schema.deployment.as_ref().expect("deployment");
    assert_eq!(units["api"], ["Orders", "Billing"]);
    assert_eq!(units["web"], ["Storefront"]);
    assert_eq!(schema.egress.as_deref(), Some(&["https://api.example.org".to_string()][..]));

    let orders = schema.orbitals[0].os_grants.as_ref().expect("orbital grants");
    assert!(orders.fs_allows(std::path::Path::new("/data/orders/x"), FsMode::Create));
    assert!(!orders.fs_allows(std::path::Path::new("/data/x"), FsMode::Read), "the app level is not folded in");
    assert!(orders.exec_allows("git") && orders.env_allows("HOME"));
    assert!(orders.net_allows("db.internal", 5432, NetKind::Tcp));
    assert!(orders.net_allows("0.0.0.0", 8080, NetKind::Listen));
    assert!(orders.sys_allows(SysKind::PowerState) && orders.desktop_allows(DesktopKind::Notify));
    assert!(schema.orbitals[1].os_grants.is_none());

    let plain = parse_and_lower_str(&GRANTS_PROGRAM.replace("fs: { \"/data/**\": [read] },\n  stdio: [out],\n  deployment: { api: [Orders, Billing], web: [Storefront] }", "")).expect("lower");
    assert!(plain.os_grants.is_none() && plain.deployment.is_none());
}

#[test]
fn grants_survive_format_and_unlower() {
    let schema = parse_and_lower_str(GRANTS_PROGRAM).expect("lower");
    let formatted = format_program(&parse_str(GRANTS_PROGRAM).expect("parse"));
    for needle in ["fs: { \"/data/**\": [read] }", "deployment: { api: [Orders, Billing], web: [Storefront] }", "exec: [\"git\"]", "sys: [memory, power-state]"] {
        assert!(formatted.contains(needle), "{needle}\n{formatted}");
    }
    let again = parse_and_lower_str(&formatted).expect("reparse");
    assert_eq!(again.os_grants, schema.os_grants);
    assert_eq!(again.deployment, schema.deployment);
    assert_eq!(again.orbitals[0].os_grants, schema.orbitals[0].os_grants);
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    let back = parse_and_lower_str(&text).expect("lower the unlowered text");
    assert_eq!(back.os_grants, schema.os_grants);
    assert_eq!(back.deployment, schema.deployment);
    assert_eq!(back.orbitals[0].os_grants, schema.orbitals[0].os_grants);
}

#[test]
fn a_grant_word_outside_the_closed_set_is_an_invalid_entry() {
    let err = grants_error(&GRANTS_PROGRAM.replace("[read, write, create]", "[read, wrte]"));
    assert!(err.contains("ORB_OS_GRANT_ENTRY_INVALID"), "{err}");
    let err = grants_error(&GRANTS_PROGRAM.replace("sys: [memory, power-state]", "sys: [gpu]"));
    assert!(err.contains("ORB_OS_GRANT_ENTRY_INVALID"), "{err}");
}

#[test]
fn grant_brackets_reject_unknown_and_repeated_keys_like_the_app_bracket() {
    let err = grants_error(&GRANTS_PROGRAM.replace("exec: [\"git\"],", "exec: [\"git\"], execs: [\"x\"],"));
    assert!(err.contains("ORB_L_OPTION_UNKNOWN"), "{err}");
    let err = grants_error(&GRANTS_PROGRAM.replace("exec: [\"git\"],", "exec: [\"git\"], exec: [\"ls\"],"));
    assert!(err.contains("ORB_L_OPTION_DUPLICATE"), "{err}");
    let err = grants_error(&GRANTS_PROGRAM.replace("stdio: [out],", "stdio: [out], stdio: [err],"));
    assert!(err.contains("ORB_L_OPTION_DUPLICATE"), "{err}");
    let err = grants_error(&GRANTS_PROGRAM.replace("web: [Storefront]", "api: [Storefront]"));
    assert!(err.contains("ORB_L_OPTION_DUPLICATE"), "{err}");
}

#[test]
fn a_kv_grant_lowers_per_store_and_mode_and_survives_format_and_unlower() {
    use orbital_core_base::os_grants::KvMode;
    let source = GRANTS_PROGRAM.replace("  desktop: [notify]\n", "  desktop: [notify],\n  kv: { rows: [read, write], \"rows-log*\": [read] }\n");
    let schema = parse_and_lower_str(&source).expect("lower");
    let orders = schema.orbitals[0].os_grants.as_ref().expect("orbital grants");
    assert!(orders.kv_allows("rows", KvMode::Write) && orders.kv_allows("rows-log-2", KvMode::Read));
    assert!(!orders.kv_allows("rows-log-2", KvMode::Write), "control: the glob grants read only");
    assert!(!orders.kv_allows("other", KvMode::Read), "control: an unnamed store");
    assert!(schema.os_grants.as_ref().expect("app grants").kv.is_empty(), "control: the app level declares none");

    let formatted = format_program(&parse_str(&source).expect("parse"));
    assert!(formatted.contains(r#"kv: { "rows": [read, write], "rows-log*": [read] }"#), "{formatted}");
    assert_eq!(parse_and_lower_str(&formatted).expect("reparse").orbitals[0].os_grants, schema.orbitals[0].os_grants);
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(parse_and_lower_str(&text).expect("lower the unlowered text").orbitals[0].os_grants, schema.orbitals[0].os_grants);

    let err = grants_error(&source.replace("[read, write]", "[read, wrte]"));
    assert!(err.contains("ORB_OS_GRANT_ENTRY_INVALID"), "{err}");
    let err = grants_error(&source.replace("kv: { rows: [read, write],", "kv: { rows: [read, write], rows: [read],"));
    assert!(err.contains("ORB_L_OPTION_DUPLICATE"), "edge: a store named twice: {err}");
}

#[test]
fn a_dev_grant_lowers_per_target_and_kind_and_survives_format_and_unlower() {
    use orbital_core_base::os_grants::{DevKind, DevResource};
    let source = GRANTS_PROGRAM.replace(
        "  desktop: [notify]\n",
        "  desktop: [notify],\n  dev: { \"mmio:0x09000000+0x1000\": [read, write], \"irq:33\": [wait, ack] }\n",
    );
    let schema = parse_and_lower_str(&source).expect("lower");
    let orders = schema.orbitals[0].os_grants.as_ref().expect("orbital grants");
    let mmio = DevResource::Mmio { base: 0x0900_0000, offset: 0x18, width: 4 };
    assert!(orders.dev_allows(&mmio, DevKind::Read) && orders.dev_allows(&DevResource::Irq { line: 33 }, DevKind::Ack));
    assert!(!orders.dev_allows(&DevResource::Irq { line: 34 }, DevKind::Wait), "control: an ungranted line");
    assert!(schema.os_grants.as_ref().expect("app grants").dev.is_empty(), "control: the app level declares none");

    let formatted = format_program(&parse_str(&source).expect("parse"));
    assert!(formatted.contains(r#"dev: { "mmio:0x09000000+0x1000": [read, write], "irq:33": [wait, ack] }"#), "{formatted}");
    assert_eq!(parse_and_lower_str(&formatted).expect("reparse").orbitals[0].os_grants, schema.orbitals[0].os_grants);
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(parse_and_lower_str(&text).expect("lower the unlowered text").orbitals[0].os_grants, schema.orbitals[0].os_grants);

    let err = grants_error(&source.replace("[wait, ack]", "[wait, poke]"));
    assert!(err.contains("ORB_OS_GRANT_ENTRY_INVALID"), "{err}");
    let err = grants_error(&source.replace("\"mmio:0x09000000+0x1000\": [read, write]", "uart: [read, write]"));
    assert!(err.contains("ORB_OS_GRANT_ENTRY_INVALID"), "edge: an unquoted target: {err}");
    let err = grants_error(&source.replace("\"irq:33\": [wait, ack]", "\"irq:33\": [wait], \"irq:33\": [ack]"));
    assert!(err.contains("ORB_L_OPTION_DUPLICATE"), "edge: a target named twice: {err}");
}

fn protocol_program(page_lines: &str) -> String {
    format!(
        "app Srv [version: \"1.0.0\"]\norbital Srv {{\n  entity Req [runtime] {{\n    id : string!\n  }}\n  trait Router -> Req {{\n    initial: idle\n    state idle {{\n      INIT -> idle\n    }}\n  }}\n  {page_lines}\n}}\n"
    )
}

const HTTP_PAGE: &str =
    r#"page http { host: "0.0.0.0", port: 8080, path: "/" } as Api -> Router [access: authenticated]"#;

fn lowered_error(source: &str) -> String {
    parse_and_lower_str(source).expect_err("must not lower").to_string()
}

#[test]
fn an_http_page_lowers_with_its_protocol_and_record_address() {
    let page = inline_page(&protocol_program(HTTP_PAGE));
    assert_eq!(page.protocol.as_deref(), Some("http"));
    assert_eq!(page.path, "");
    assert_eq!(page.name, "Api");
    assert_eq!(page.access, Some(PageAccess::Authenticated));
    let Some(orbital_core_base::schema::SExpression::Object(address)) = &page.address else {
        panic!("expected a record address, got {:?}", page.address);
    };
    assert_eq!(address["port"], orbital_core_base::schema::SExpression::Number(8080.0));
    assert_eq!(address["host"], orbital_core_base::schema::SExpression::String("0.0.0.0".into()));
    assert!(!page.is_route());
}

#[test]
fn an_address_value_is_an_expression_never_spliced_into_a_string() {
    let page = inline_page(&protocol_program(
        r#"page http { host: @config.host, port: @config.port, path: "/" } as Api -> Router"#,
    ));
    let Some(orbital_core_base::schema::SExpression::Object(address)) = &page.address else {
        panic!("expected a record address");
    };
    assert_eq!(address["host"], orbital_core_base::schema::SExpression::String("@config.host".into()));
    assert_eq!(address["port"], orbital_core_base::schema::SExpression::String("@config.port".into()));
}

#[test]
fn stdio_and_boot_pages_lower_without_an_address() {
    for word in ["stdio", "boot"] {
        let page = inline_page(&protocol_program(&format!("page {word} as P -> Router")));
        assert_eq!(page.protocol.as_deref(), Some(word));
        assert_eq!(page.path, "");
        assert!(page.address.is_none());
    }
}

#[test]
fn control_a_route_page_is_unchanged() {
    let page = inline_page(&protocol_program(r#"page "/dashboard" as Dash -> Router [access: authenticated]"#));
    assert!(page.protocol.is_none() && page.address.is_none());
    assert_eq!(page.path, "/dashboard");
    assert_eq!(page.name, "Dash");
    assert!(page.is_route());
    let json = serde_json::to_value(&page).unwrap();
    assert!(json.get("protocol").is_none() && json.get("address").is_none(), "{json}");
}

#[test]
fn an_unknown_protocol_word_is_a_lowering_error_listing_the_table() {
    let err = lowered_error(&protocol_program("page smtp as Mail -> Router"));
    assert!(err.contains("ORB_P_UNKNOWN_PROTOCOL") && err.contains("`smtp`"), "{err}");
    assert!(err.contains("`http`") && err.contains("`stdio`") && err.contains("`boot`"), "{err}");
}

#[test]
fn route_is_never_written_as_a_protocol_word() {
    let err = lowered_error(&protocol_program("page route as Home -> Router"));
    assert!(err.contains("ORB_P_UNKNOWN_PROTOCOL") && err.contains("string path"), "{err}");
}

#[test]
fn a_protocol_with_no_address_row_refuses_one_and_one_with_required_fields_demands_it() {
    let err = lowered_error(&protocol_program(r#"page stdio { host: "x" } as Mcp -> Router"#));
    assert!(err.contains("ORB_P_ADDRESS_UNEXPECTED"), "{err}");
    let err = lowered_error(&protocol_program("page http as Api -> Router"));
    assert!(err.contains("ORB_P_ADDRESS_REQUIRED") && err.contains("host") && err.contains("port"), "{err}");
}

#[test]
fn a_protocol_page_must_be_named() {
    let err = lowered_error(&protocol_program("page boot -> Router"));
    assert!(err.contains("ORB_P_PROTOCOL_PAGE_UNNAMED"), "{err}");
}

#[test]
fn protocol_pages_round_trip_through_format_and_unlower() {
    let source = protocol_program(&format!(
        "{HTTP_PAGE}\n  page stdio as Mcp -> Router\n  page boot as Background -> Router\n  page \"/\" as Home -> Router"
    ));
    let formatted = format_program(&parse_str(&source).expect("parse"));
    assert!(
        formatted.contains(r#"page http { host: "0.0.0.0", port: 8080, path: "/" } as Api -> Router"#),
        "{formatted}"
    );
    assert!(formatted.contains("page stdio as Mcp -> Router"), "{formatted}");
    assert!(formatted.contains("page boot as Background -> Router"), "{formatted}");
    assert_eq!(shape(&source), shape(&formatted), "{formatted}");
    assert_eq!(formatted, format_program(&parse_str(&formatted).unwrap()), "idempotent");

    let schema = parse_and_lower_str(&source).expect("lower");
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(shape(&text)["orbitals"][0]["pages"], shape(&source)["orbitals"][0]["pages"], "{text}");
}

#[test]
fn the_reference_form_carries_its_protocol_and_address_through_format() {
    let source = protocol_program(
        r#"page http { host: "0.0.0.0", port: 8080, path: "/" } = Server.pages.Api"#,
    );
    let parsed = parse_str(&source).expect("parse");
    let page = &parsed.orbitals[0].pages[0];
    assert_eq!(page.protocol.as_deref(), Some("http"));
    assert_eq!(page.reference.as_deref(), Some("Server.pages.Api"));
    let formatted = format_program(&parsed);
    assert!(
        formatted.contains(r#"page http { host: "0.0.0.0", port: 8080, path: "/" } = Server.pages.Api"#),
        "{formatted}"
    );
}

const TRAIT_HEADER_PROGRAM: &str = r#"app Hdr [version: "1.0.0"]
orbital Hdr {
  entity E [runtime] {
    id : string!
  }
  trait T -> E HEADER {
    initial: idle
    state idle {
      INIT -> idle
    }
  }
}
"#;

fn trait_with_header(header: &str) -> String {
    TRAIT_HEADER_PROGRAM.replace(" HEADER", header)
}

fn dispatch_of(source: &str) -> Option<orbital_core_base::schema::DispatchMode> {
    match &parse_and_lower_str(source).expect("lower").orbitals[0].traits[0] {
        orbital_core_base::schema::TraitReference::Inline(td) => td.dispatch.clone(),
        other => panic!("expected an inline trait, got {other:?}"),
    }
}

#[test]
fn trait_dispatch_words_lower_to_the_declared_mode() {
    use orbital_core_base::schema::DispatchMode;
    assert_eq!(dispatch_of(&trait_with_header(" [client]")), Some(DispatchMode::Client));
    assert_eq!(dispatch_of(&trait_with_header(" [server]")), Some(DispatchMode::Server));
}

fn owner_of(source: &str) -> Option<orbital_core_base::schema::StepOwner> {
    match &parse_and_lower_str(source).expect("lower").orbitals[0].traits[0] {
        orbital_core_base::schema::TraitReference::Inline(td) => td.owner.clone(),
        other => panic!("expected an inline trait, got {other:?}"),
    }
}

#[test]
fn owner_words_lower_to_the_declared_owner() {
    use orbital_core_base::schema::StepOwner;
    assert_eq!(owner_of(&trait_with_header(" [program]")), Some(StepOwner::Program));
    assert_eq!(owner_of(&trait_with_header(" [row]")), Some(StepOwner::Row));
    assert_eq!(owner_of(&trait_with_header(" [server, program]")), Some(StepOwner::Program));
    let json = serde_json::to_value(parse_and_lower_str(&trait_with_header(" [program]")).unwrap()).unwrap();
    assert_eq!(json["orbitals"][0]["traits"][0]["owner"], "program", "{json}");
    let json = serde_json::to_value(parse_and_lower_str(&trait_with_header(" [row]")).unwrap()).unwrap();
    assert_eq!(json["orbitals"][0]["traits"][0]["owner"], "row", "{json}");
}

#[test]
fn control_a_trait_with_no_owner_word_is_the_viewers_and_writes_no_owner_key() {
    assert_eq!(owner_of(&trait_with_header("")), None);
    assert_eq!(owner_of(&trait_with_header(" [client]")), None);
    let json = serde_json::to_value(parse_and_lower_str(&trait_with_header("")).unwrap()).unwrap();
    assert!(json["orbitals"][0]["traits"][0].get("owner").is_none(), "{json}");
}

#[test]
fn a_client_trait_cannot_declare_an_owner() {
    for header in [" [client program]", " [client, row]"] {
        let err = lowered_error(&trait_with_header(header));
        assert!(
            err.contains("a `[client]` trait is the viewer's; it cannot declare `program`/`row`"),
            "{header}: {err}"
        );
    }
    assert!(parse_and_lower_str(&trait_with_header(" [client]")).is_ok(), "control: a plain client trait lowers");
}

#[test]
fn a_trait_header_refuses_two_owner_words() {
    assert!(parse_str(&trait_with_header(" [program, row]")).is_err());
    assert!(parse_str(&trait_with_header(" [program]")).is_ok(), "control: one owner word parses");
}

#[test]
fn the_retired_optimistic_word_errors_with_its_fix_it() {
    let err = lowered_error(&trait_with_header(" [optimistic]"));
    assert!(
        err.contains("`[optimistic]` retired (P-071): write `[client]` for browser-only state, or nothing for a server trait painted by frames"),
        "{err}"
    );
    assert!(parse_and_lower_str(&trait_with_header(" [client]")).is_ok(), "control: `[client]` still lowers");
}

#[test]
fn owner_round_trips_through_format_and_unlower() {
    for header in [" [program]", " [row]", " [server, program]"] {
        let source = trait_with_header(header);
        let formatted = format_program(&parse_str(&source).expect("parse"));
        assert_eq!(shape(&source), shape(&formatted), "{formatted}");
        let text = orbital_lolo::schema_to_lolo(&parse_and_lower_str(&source).unwrap()).expect("schema_to_lolo");
        assert_eq!(
            shape(&text)["orbitals"][0]["traits"][0]["owner"],
            shape(&source)["orbitals"][0]["traits"][0]["owner"],
            "{text}"
        );
    }
    let formatted = format_program(&parse_str(&trait_with_header(" [row]")).unwrap());
    assert!(formatted.contains("trait T -> E [row] {"), "{formatted}");
    let text = orbital_lolo::schema_to_lolo(&parse_and_lower_str(&trait_with_header(" [program]")).unwrap()).unwrap();
    assert!(text.contains("trait T -> E [program] {"), "{text}");
}

#[test]
fn an_explicit_server_trait_serializes_dispatch_server_and_round_trips() {
    let source = trait_with_header(" [server]");
    let json = serde_json::to_value(parse_and_lower_str(&source).unwrap()).unwrap();
    assert_eq!(json["orbitals"][0]["traits"][0]["dispatch"], "server", "{json}");
    let printed = format_program(&parse_str(&source).expect("parse"));
    assert!(printed.contains("trait T -> E [server] {"), "{printed}");
    assert_eq!(dispatch_of(&printed), Some(orbital_core_base::schema::DispatchMode::Server));
}

#[test]
fn a_trait_header_refuses_server_with_another_dispatch_mode() {
    assert!(parse_str(&trait_with_header(" [client, server]")).is_err());
}

#[test]
fn control_a_trait_with_no_header_words_dispatches_on_the_server() {
    assert_eq!(dispatch_of(&trait_with_header("")), None);
    let json = serde_json::to_value(parse_and_lower_str(&trait_with_header("")).unwrap()).unwrap();
    assert!(json["orbitals"][0]["traits"][0].get("dispatch").is_none(), "{json}");
}

#[test]
fn retired_trait_header_words_error_with_their_fix_its() {
    for word in ["interaction", "integration", "lifecycle", "game-core", "game-entity", "game-ui"] {
        let err = lowered_error(&trait_with_header(&format!(" [{word}]")));
        assert!(
            err.contains("ORB_T_HEADER_WORD_RETIRED")
                && err.contains(&format!("`{word}`"))
                && err.contains("delete it (P-009: checks follow the page)"),
            "{word}: {err}"
        );
    }
    for word in ["instance", "collection"] {
        let err = lowered_error(&trait_with_header(&format!(" [{word}]")));
        assert!(err.contains("ORB_T_HEADER_WORD_RETIRED") && err.contains("delete it"), "{word}: {err}");
    }
    let err = lowered_error(&trait_with_header(" [local]"));
    assert!(err.contains("ORB_T_HEADER_WORD_RETIRED") && err.contains("write `[client]`"), "{err}");
}

#[test]
fn an_unknown_trait_header_word_points_at_capabilities() {
    let err = lowered_error(&trait_with_header(" [client, fetches]"));
    assert!(err.contains("ORB_T_UNKNOWN_HEADER_WORD") && err.contains("`fetches`"), "{err}");
    assert!(err.contains("move it to `;; @capabilities`"), "{err}");
}

#[test]
fn a_retired_header_word_error_is_located_at_the_word() {
    let source = trait_with_header(" [interaction]");
    let err = parse_and_lower_str(&source).unwrap_err();
    let located = orbital_lolo::lower_to_orb(&parse_str(&source).unwrap()).unwrap_err();
    let span = located.span().expect("located");
    assert_eq!(source.lines().nth(span.line as usize - 1).map(|l| l.contains("[interaction]")), Some(true), "{err}");
}

#[test]
fn trait_dispatch_round_trips_through_format_and_unlower() {
    for header in [" [client]"] {
        let source = trait_with_header(header);
        let formatted = format_program(&parse_str(&source).expect("parse"));
        assert!(formatted.contains(&format!("trait T -> E{header} {{")), "{formatted}");
        assert_eq!(shape(&source), shape(&formatted), "{formatted}");
        let text = orbital_lolo::schema_to_lolo(&parse_and_lower_str(&source).unwrap()).expect("schema_to_lolo");
        assert!(text.contains(&format!("trait T -> E{header} {{")), "{text}");
        assert_eq!(
            shape(&text)["orbitals"][0]["traits"][0]["dispatch"],
            shape(&source)["orbitals"][0]["traits"][0]["dispatch"],
            "{text}"
        );
    }
    let plain = format_program(&parse_str(&trait_with_header("")).unwrap());
    assert!(plain.contains("trait T -> E {"), "control: no brackets when no words\n{plain}");
}

// The share image a page shows in a link preview: an app default in the site bracket, a page's own in its bracket.
const IMAGE_HEADER: &str = "app std-home [\n  version: \"1.0.0\",\n  origin: \"https://orb.almadar.io\",\n  image: \"/img/share.jpg\"\n]\n";

#[test]
fn the_site_share_image_lowers_into_schema_site() {
    let site = parse_and_lower_str(&program(IMAGE_HEADER)).unwrap().site.expect("site");
    assert_eq!(site.image.as_deref(), Some("/img/share.jpg"));
}

#[test]
fn a_page_share_image_lowers_onto_the_page() {
    let page = inline_page(&with_page("[\n  access: public,\n  image: \"/img/home.jpg\"\n]"));
    assert_eq!(page.image.as_deref(), Some("/img/home.jpg"));
}

#[test]
fn control_no_image_modifier_means_no_image() {
    assert_eq!(parse_and_lower_str(&program(BRACKET_HEADER)).unwrap().site.and_then(|s| s.image), None);
    assert_eq!(inline_page(&with_page("[\n  access: public\n]")).image, None);
}

#[test]
fn share_images_survive_format_and_unlower() {
    let source = program(IMAGE_HEADER).replace(r#"page "/" as HomePage -> HomeView"#, "page \"/\" as HomePage -> HomeView [\n  image: \"/img/home.jpg\"\n]");
    let schema = parse_and_lower_str(&source).expect("lower");
    let images = |s: &orbital_core_base::schema::OrbitalSchema| {
        let page = match &s.orbitals[0].pages.as_ref().expect("pages")[0] {
            PageRef::Inline(p) => p.image.clone(),
            _ => None,
        };
        (s.site.as_ref().and_then(|x| x.image.clone()), page)
    };
    let formatted = format_program(&parse_str(&source).expect("parse"));
    assert_eq!(images(&parse_and_lower_str(&formatted).expect("reparse")), images(&schema), "{formatted}");
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(images(&parse_and_lower_str(&text).expect("lower the unlowered text")), images(&schema), "{text}");
    assert_eq!(images(&schema), (Some("/img/share.jpg".to_string()), Some("/img/home.jpg".to_string())));
}

// G-CROSS-805: the app header names the client hosts the program targets.
#[test]
fn the_hosts_a_program_targets_lower_into_schema_hosts_and_survive_format_and_unlower() {
    use orbital_core_base::client_hosts::ClientHost;
    let header = "app std-home [version: \"1.0.0\", hosts: [web, android]]\n";
    let schema = parse_and_lower_str(&program(header)).expect("lower");
    assert_eq!(schema.hosts, Some(vec![ClientHost::Web, ClientHost::Android]));
    let formatted = format_program(&parse_str(&program(header)).expect("parse"));
    assert!(formatted.contains("hosts: [web, android]"), "{formatted}");
    assert_eq!(parse_and_lower_str(&formatted).expect("reparse").hosts, schema.hosts);
    let text = orbital_lolo::schema_to_lolo(&schema).expect("schema_to_lolo");
    assert_eq!(parse_and_lower_str(&text).expect("lower the unlowered text").hosts, schema.hosts);
}

#[test]
fn control_no_hosts_modifier_writes_no_hosts_key() {
    let schema = parse_and_lower_str(&program("app std-home [version: \"1.0.0\"]\n")).expect("lower");
    assert_eq!(schema.hosts, None);
    assert!(serde_json::to_value(&schema).unwrap().get("hosts").is_none());
}

#[test]
fn a_host_the_language_does_not_know_or_names_twice_is_rejected() {
    let unknown = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", hosts: [web, server]]\n")).unwrap_err().to_string();
    assert!(unknown.contains("ORB_L_OPTION_UNKNOWN") && unknown.contains("server"), "{unknown}");
    let twice = parse_and_lower_str(&program("app std-home [version: \"1.0.0\", hosts: [web, web]]\n")).unwrap_err().to_string();
    assert!(twice.contains("ORB_L_OPTION_DUPLICATE"), "{twice}");
}
