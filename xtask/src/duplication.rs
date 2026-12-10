//! Copy-paste detection across crates: the same type name declared in two
//! crates, or the same function body (normalised tokens, at least
//! `MIN_TOKENS` long) in two crates. Existing cases are listed in
//! `xtask/known-duplication.txt`; new ones fail, and listed ones that have
//! been fixed must be removed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use quote::ToTokens;
use sha2::{Digest, Sha256};
use syn::visit::Visit;

use crate::Findings;
use crate::source::{is_test_path, members, owner, rel, rust_files};

const BASELINE: &str = "xtask/known-duplication.txt";
const MIN_TOKENS: usize = 80;

#[derive(Default)]
struct Collector {
    types: Vec<(String, usize)>,
    bodies: Vec<(String, String, usize)>,
    in_test: usize,
}

fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| a.path().is_ident("cfg") && a.to_token_stream().to_string().contains("test"))
        || attrs.iter().any(|a| a.path().is_ident("test"))
}

impl Collector {
    fn body(&mut self, name: &syn::Ident, block: &syn::Block) {
        if self.in_test > 0 {
            return;
        }
        let tokens: Vec<String> = block
            .to_token_stream()
            .into_iter()
            .map(|t| t.to_string())
            .collect();
        if tokens.len() < MIN_TOKENS {
            return;
        }
        let digest = Sha256::digest(tokens.join(" ").as_bytes());
        let hash = format!("{digest:x}");
        let hash = hash[..16].to_owned();
        self.bodies
            .push((hash, name.to_string(), name.span().start().line));
    }
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        let test = is_cfg_test(&m.attrs);
        self.in_test += usize::from(test);
        syn::visit::visit_item_mod(self, m);
        self.in_test -= usize::from(test);
    }
    fn visit_item_struct(&mut self, s: &'ast syn::ItemStruct) {
        if self.in_test == 0 && matches!(s.vis, syn::Visibility::Public(_)) {
            self.types
                .push((s.ident.to_string(), s.ident.span().start().line));
        }
    }
    fn visit_item_enum(&mut self, e: &'ast syn::ItemEnum) {
        if self.in_test == 0 && matches!(e.vis, syn::Visibility::Public(_)) {
            self.types
                .push((e.ident.to_string(), e.ident.span().start().line));
        }
    }
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !is_cfg_test(&f.attrs) {
            self.body(&f.sig.ident, &f.block);
        }
    }
    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if !is_cfg_test(&f.attrs) {
            self.body(&f.sig.ident, &f.block);
        }
    }
}

/// `type:Name` and `body:hash` keys, each with every `crate path:line fn` site.
fn scan(root: &Path) -> Result<BTreeMap<String, BTreeMap<String, Vec<String>>>, String> {
    let members = members(root)?;
    let mut seen: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    for path in rust_files(root) {
        if is_test_path(&path) || path.starts_with(root.join("xtask")) {
            continue;
        }
        let Some(member) = owner(&members, &path) else {
            continue;
        };
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let file = syn::parse_file(&text).map_err(|e| format!("{}: {e}", rel(root, &path)))?;
        let mut c = Collector::default();
        c.visit_file(&file);
        let at = |line: usize| format!("{}:{line}", rel(root, &path));
        for (name, line) in c.types {
            seen.entry(format!("type:{name}"))
                .or_default()
                .entry(member.name.clone())
                .or_default()
                .push(at(line));
        }
        for (hash, name, line) in c.bodies {
            seen.entry(format!("body:{hash}"))
                .or_default()
                .entry(member.name.clone())
                .or_default()
                .push(format!("{} fn {name}", at(line)));
        }
    }
    seen.retain(|_, crates| crates.len() > 1);
    Ok(seen)
}

fn baseline(root: &Path) -> BTreeSet<String> {
    fs::read_to_string(root.join(BASELINE))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split_whitespace().next().unwrap_or_default().to_string())
        .collect()
}

pub fn check(root: &Path) -> Result<Findings, String> {
    let known = baseline(root);
    let found = scan(root)?;
    let mut findings = Vec::new();
    for (key, crates) in &found {
        if !known.contains(key) {
            let sites: Vec<String> = crates.values().flatten().cloned().collect();
            findings.push(format!(
                "{key} repeated across crates: {}",
                sites.join(", ")
            ));
        }
    }
    for key in &known {
        if !found.contains_key(key) {
            findings.push(format!(
                "{BASELINE}: `{key}` is no longer duplicated; remove it"
            ));
        }
    }
    Ok(findings)
}

pub fn write_baseline(root: &Path) -> Result<(), String> {
    let mut text = String::from(
        "# Known cross-crate duplication. Each line: key, then the crates involved.\n\
         # New duplication fails `cargo xtask check-duplication`; fix rather than add.\n",
    );
    for (key, crates) in scan(root)? {
        let names: Vec<&str> = crates.keys().map(String::as_str).collect();
        let _ = writeln!(text, "{key} {}", names.join(" "));
    }
    fs::write(root.join(BASELINE), text).map_err(|e| e.to_string())
}
