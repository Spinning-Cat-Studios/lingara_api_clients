//! The builder guard (ADR 18.12.26r §2): hand-written Rust builds a generated
//! model through `T::builder()`, never a struct literal, so an optional field
//! a later /v1 version adds breaks no caller in this repo.
//!
//! It reads the committed `rust/src/generated/models.rs` with `syn` for each
//! generated struct name and, for object structs, the required fields, then
//! parses every `.rs` file in `snippets/rust/`, `rust/src/` (outside
//! `generated/`) and `rust/conformance/` and fails:
//!
//! 1. every `Expr::Struct` whose path ends in a generated name (a `Pat::Struct`
//!    destructure is a different node, so it is never flagged);
//! 2. every method chain rooted at `T::builder()` that calls no setter for one
//!    of `T`'s required fields — a missing required field is otherwise a
//!    run-time `ConversionError`, and the snippets are only built, never run.
//!    A builder bound to a variable and set over several statements is not one
//!    chain, so it fails too.
//!
//! A site that must break a rule carries `// lingara: literal — <reason>` on
//! the line above. Known gaps: a hand-written type sharing a generated name is
//! a false positive, and `Self { … }` inside an `impl` of a generated type is
//! not seen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, ExprCall, ExprMethodCall, Fields, Item};

const MARKER: &str = "// lingara: literal";

/// The generated structs: every name, and each object struct's required
/// fields (a newtype has no builder, so no entry).
#[derive(Default)]
struct Generated {
    names: BTreeSet<String>,
    required: BTreeMap<String, Vec<String>>,
}

/// What one file's scan found: findings as `file:line: message`, and how many
/// marked sites it skipped.
#[derive(Default)]
struct Scan {
    findings: Vec<String>,
    marked: usize,
}

/// Reads the top-level structs of a generated `models.rs` (the `builder`
/// module's own structs are nested, so they are not read).
fn generated(models: &str) -> Generated {
    let file = syn::parse_file(models).expect("models.rs parses");
    let mut out = Generated::default();
    for item in file.items {
        let Item::Struct(s) = item else { continue };
        let name = s.ident.to_string();
        if let Fields::Named(fields) = &s.fields {
            let required = fields.named.iter().filter(|f| is_required(&f.attrs));
            out.required.insert(name.clone(), required.filter_map(|f| f.ident.as_ref().map(ToString::to_string)).collect());
        }
        out.names.insert(name);
    }
    out
}

/// typify 0.8 marks an optional `Option` field with
/// `skip_serializing_if = "::std::option::Option::is_none"`, an optional `Vec`
/// or map field with `default`, and a spec default with `default = "…"`; a
/// required-nullable `Option` has neither, matching the builder's
/// `Err("no value supplied …")` start.
fn is_required(attrs: &[syn::Attribute]) -> bool {
    let mut optional = false;
    for attr in attrs.iter().filter(|a| a.path().is_ident("serde")) {
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                optional = true;
            }
            if meta.path.is_ident("skip_serializing_if") {
                let value: syn::LitStr = meta.value()?.parse()?;
                optional |= value.value() == "::std::option::Option::is_none";
            } else if meta.input.peek(syn::Token![=]) {
                let _: syn::Expr = meta.value()?.parse()?;
            }
            Ok(())
        });
    }
    !optional
}

/// Scans one source file against the generated set.
fn scan(models: &Generated, file: &str, src: &str) -> Scan {
    let parsed = syn::parse_file(src).unwrap_or_else(|e| panic!("{file}: {e}"));
    let lines: Vec<&str> = src.lines().collect();
    let mut visitor = Visitor { models, file, lines, seen: BTreeSet::new(), scan: Scan::default() };
    visitor.visit_file(&parsed);
    visitor.scan
}

struct Visitor<'a> {
    models: &'a Generated,
    file: &'a str,
    lines: Vec<&'a str>,
    /// Builder roots already judged as part of an enclosing chain.
    seen: BTreeSet<(usize, usize)>,
    scan: Scan,
}

impl Visitor<'_> {
    /// True when the line above `line` (1-based) carries the marker; counts it.
    fn marked(&mut self, line: usize) -> bool {
        let above = line.checked_sub(2).and_then(|i| self.lines.get(i));
        let hit = above.is_some_and(|l| l.trim_start().starts_with(MARKER));
        self.scan.marked += usize::from(hit);
        hit
    }

    fn report(&mut self, line: usize, message: String) {
        if !self.marked(line) {
            self.scan.findings.push(format!("{}:{line}: {message}", self.file));
        }
    }

    /// `T` when `call` is `T::builder()` (or `path::T::builder()`) for a
    /// generated object struct.
    fn builder_root(&self, call: &ExprCall) -> Option<String> {
        let Expr::Path(path) = &*call.func else { return None };
        let segments: Vec<String> = path.path.segments.iter().map(|s| s.ident.to_string()).collect();
        let [.., ty, method] = segments.as_slice() else { return None };
        (method == "builder" && call.args.is_empty() && self.models.required.contains_key(ty)).then(|| ty.clone())
    }

    /// Judges the chain rooted at a builder call against its required fields.
    fn judge(&mut self, root: &ExprCall, ty: &str, setters: &BTreeSet<String>) {
        let start = root.span().start();
        if !self.seen.insert((start.line, start.column)) {
            return;
        }
        let missing: Vec<&String> = self.models.required[ty].iter().filter(|f| !setters.contains(*f)).collect();
        if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
            self.report(start.line, format!("{ty}::builder() sets no value for required {}", names.join(", ")));
        }
    }
}

impl<'ast> Visit<'ast> for Visitor<'_> {
    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        if let Some(last) = node.path.segments.last() {
            let name = last.ident.to_string();
            if self.models.names.contains(&name) {
                self.report(node.span().start().line, format!("struct literal of generated {name}: use {name}::builder()"));
            }
        }
        visit::visit_expr_struct(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let mut setters = BTreeSet::from([node.method.to_string()]);
        let mut receiver = &*node.receiver;
        while let Expr::MethodCall(inner) = receiver {
            setters.insert(inner.method.to_string());
            receiver = &inner.receiver;
        }
        if let Expr::Call(root) = receiver
            && let Some(ty) = self.builder_root(root)
        {
            self.judge(root, &ty, &setters);
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast ExprCall) {
        if let Some(ty) = self.builder_root(node) {
            self.judge(node, &ty, &BTreeSet::new());
        }
        visit::visit_expr_call(self, node);
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() && path.file_name().is_some_and(|n| n != "generated" && n != "target") {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn fixture_models() -> Generated {
    generated(
        r#"
        pub struct Plan {
            pub npc: String,
            #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
            pub agenda: Vec<String>,
            #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
            pub note: Option<String>,
            #[serde(default = "defaults::plan_beats")]
            pub beats: u16,
            #[serde(deserialize_with = "nullable")]
            pub latest: Option<String>,
        }
        pub struct Id(pub String);
        "#,
    )
}

/// 18.12.26r AC3: no unmarked construction of a generated model by struct
/// literal, and no builder chain short of a required field, remains in the
/// snippets, the library outside `generated/`, or the conformance harness.
#[test]
fn snippets_and_library_build_models_through_builders() {
    let root = super::workspace_root();
    let models = generated(&std::fs::read_to_string(root.join("rust/src/generated/models.rs")).unwrap());
    assert!(models.required.contains_key("DialoguePlanRequest"), "the generated set is read");
    let mut files = Vec::new();
    for dir in ["snippets/rust", "rust/src", "rust/conformance"] {
        rust_files(&root.join(dir), &mut files);
    }
    let (mut findings, mut marked) = (Vec::new(), 0);
    for path in &files {
        let name = path.strip_prefix(&root).unwrap_or(path).display().to_string();
        let found = scan(&models, &name, &std::fs::read_to_string(path).unwrap());
        findings.extend(found.findings);
        marked += found.marked;
    }
    println!("builder guard: {} files, {marked} marked site(s) skipped", files.len());
    assert!(findings.is_empty(), "build generated models with T::builder():\n{}", findings.join("\n"));
}

/// 18.12.26r AC4: a struct literal of a generated name is flagged, a
/// `Pat::Struct` destructure is not, and a marked site is skipped and counted.
#[test]
fn guard_flags_literals_not_patterns() {
    let models = fixture_models();
    let src = r#"
fn f(p: Plan) {
    let built = Plan { npc: String::new(), agenda: vec![], note: None, beats: 0, latest: None };
    let Plan { npc, .. } = p;
    match built { Plan { beats, .. } => drop(beats) }
    // lingara: literal — the comparison side of a test
    let kept = Plan { npc, agenda: vec![], note: None, beats: 0, latest: None };
    let id = Id("x".into());
}
"#;
    let found = scan(&models, "f.rs", src);
    assert_eq!(found.findings, vec!["f.rs:3: struct literal of generated Plan: use Plan::builder()".to_string()]);
    assert_eq!(found.marked, 1);
}

/// 18.12.26r AC5: a chain short of a required field (a required-nullable
/// `Option` included) fails; one setting every required field passes with
/// the optional `Option` (no `default` attribute) and the defaulted fields
/// unset.
#[test]
fn builder_chains_set_every_required_field() {
    let models = fixture_models();
    assert_eq!(models.required["Plan"], vec!["npc".to_string(), "latest".to_string()]);
    let src = r#"
fn f() {
    let ok: Plan = Plan::builder().npc("ma_ren").latest(None).try_into().unwrap();
    let short: Plan = models::Plan::builder()
        .npc("ma_ren")
        .try_into()
        .unwrap();
    let mut split = Plan::builder();
    split = split.npc("x").latest(None);
}
"#;
    let found = scan(&models, "f.rs", src);
    assert_eq!(
        found.findings,
        vec![
            "f.rs:4: Plan::builder() sets no value for required latest".to_string(),
            "f.rs:8: Plan::builder() sets no value for required npc, latest".to_string(),
        ]
    );
}
