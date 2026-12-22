//! Generates the language reference's construct table from `src/syntax/ast.rs`'s own
//! declarations and doc comments.

use quote::ToTokens;
use std::fmt::Write;

const SOURCE: &str = "src/syntax/ast.rs";

fn doc_of(attrs: &[syn::Attribute]) -> String {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .filter_map(|a| match &a.meta {
            syn::Meta::NameValue(nv) => match &nv.value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(s),
                    ..
                }) => Some(s.value().trim().to_string()),
                _ => None,
            },
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

/// `text` without its `Box<…>` wrappers: how the parser stores a node is no part of the language.
fn unboxed(mut text: String) -> String {
    while let Some(at) = text.find("Box<") {
        let inner = at + "Box<".len();
        let mut depth = 1;
        let end = text[inner..]
            .char_indices()
            .find(|(_, c)| {
                depth += match c {
                    '<' => 1,
                    '>' => -1,
                    _ => 0,
                };
                depth == 0
            })
            .map(|(offset, _)| inner + offset)
            .unwrap_or_else(|| panic!("unbalanced type {text}"));
        text.replace_range(end..=end, "");
        text.replace_range(at..inner, "");
    }
    text
}

fn type_text(ty: &syn::Type) -> String {
    let text = ty
        .to_token_stream()
        .to_string()
        .replace(" < ", "<")
        .replace("< ", "<")
        .replace(" >", ">")
        .replace(" ,", ",")
        .replace(" :: ", "::");
    unboxed(text)
}

fn field(out: &mut String, name: &str, ty: &str, doc: &str) {
    write!(
        out,
        "ConstructField {{ name: {name:?}, ty: {ty:?}, doc: {doc:?} }}, "
    )
    .unwrap();
}

/// The language the installed `@almadar/core` of this tree provides (`orbLanguage.version` of the file the workspace's
/// `ORB_CORE_PACKAGE` names): the newest language this build's grammar reads (G-CROSS-872).
fn built_language() {
    println!("cargo:rerun-if-env-changed=ORB_CORE_PACKAGE");
    let path = std::env::var("ORB_CORE_PACKAGE")
        .expect("ORB_CORE_PACKAGE names @almadar/core's package.json (orbital-rust/.cargo/config.toml [env])");
    println!("cargo:rerun-if-changed={path}");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let manifest: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path}: {e}"));
    let language = manifest["orbLanguage"]["version"]
        .as_str()
        .unwrap_or_else(|| panic!("{path} declares no orbLanguage.version"));
    println!("cargo:rustc-env=ORB_LANGUAGE_BUILT={language}");
}

fn main() {
    built_language();
    println!("cargo:rerun-if-changed={SOURCE}");
    let source = std::fs::read_to_string(SOURCE).expect("read ast.rs");
    let file = syn::parse_file(&source).expect("parse ast.rs");
    let mut out = String::from("static CONSTRUCTS: &[Construct] = &[\n");
    for item in &file.items {
        let (name, kind, doc, fields) = match item {
            syn::Item::Struct(s) if matches!(s.vis, syn::Visibility::Public(_)) => {
                let mut fields = String::new();
                for f in &s.fields {
                    if let Some(ident) = &f.ident {
                        field(
                            &mut fields,
                            &ident.to_string(),
                            &type_text(&f.ty),
                            &doc_of(&f.attrs),
                        );
                    }
                }
                (s.ident.to_string(), "struct", doc_of(&s.attrs), fields)
            }
            syn::Item::Enum(e) if matches!(e.vis, syn::Visibility::Public(_)) => {
                let mut fields = String::new();
                for v in &e.variants {
                    let ty = v
                        .fields
                        .iter()
                        .map(|f| type_text(&f.ty))
                        .collect::<Vec<_>>()
                        .join(", ");
                    field(&mut fields, &v.ident.to_string(), &ty, &doc_of(&v.attrs));
                }
                (e.ident.to_string(), "enum", doc_of(&e.attrs), fields)
            }
            _ => continue,
        };
        writeln!(
            out,
            "    Construct {{ name: {name:?}, kind: {kind:?}, doc: {doc:?}, fields: &[{fields}] }},"
        )
        .unwrap();
    }
    out.push_str("];\n");
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("ast_reference.rs");
    std::fs::write(dest, out).expect("write ast_reference.rs");
}
