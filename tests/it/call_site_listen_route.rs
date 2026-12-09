//! A call-site listen on a trait reference is a route (G-ORB-698: a non-route line is still dropped, an owner call).

use orbital_lolo::parse_and_lower_str;

fn program(listens: &str) -> String {
    format!(
        r#"app consumer [version: "1.0.0"]
uses Base from "./base.orb"

orbital Consumer {{
  entity Item [runtime] {{
    id : string!
  }}
  trait Bound = Base.traits.Rows -> Item {{
    listens {{
      {listens}
    }}
  }}
}}
"#
    )
}

#[test]
fn control_a_routed_call_site_listen_lowers() {
    parse_and_lower_str(&program("Source.READY -> ROW_READ")).expect("a route lowers");
}
