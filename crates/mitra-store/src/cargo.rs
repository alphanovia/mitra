//! What `mitra generate` reads of a crate's Cargo files, to hold the
//! code written to `[dependencies]` of mitra.toml: each crate a
//! `Cargo.toml` depends on, and every package a `Cargo.lock` holds.

use toml::de::{DeTable, DeValue};

/// A dependency a `Cargo.toml` names: under its key, the crate it is
/// (`package = "…"` renames), the version asked, from a path or git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoDep {
    pub key: String,
    pub name: String,
    pub version: Option<String>,
    /// From a `path` or `git`, not the registry.
    pub local: bool,
    /// The table it is in: `dependencies`, `build-dependencies`, or a
    /// target's (`target.'cfg(unix)'.dependencies`).
    pub table: String,
}

const TABLES: &[&str] = &["dependencies", "build-dependencies", "dev-dependencies"];

/// The dependencies of a `Cargo.toml`, every table.
pub fn dependencies(text: &str) -> Result<Vec<CargoDep>, String> {
    let table = DeTable::parse(text).map_err(|e| format!("not TOML: {}", e.message().trim_end()))?;
    let mut out = vec![];
    for (name, section) in table.get_ref() {
        let name = name.get_ref().as_ref();
        if TABLES.contains(&name) {
            read(name, section.get_ref(), &mut out);
        }
        if let ("target", DeValue::Table(targets)) = (name, section.get_ref()) {
            for (target, inner) in targets {
                if let DeValue::Table(inner) = inner.get_ref() {
                    for (t, deps) in inner {
                        if TABLES.contains(&t.get_ref().as_ref()) {
                            read(&format!("target.{}.{}", target.get_ref(), t.get_ref()), deps.get_ref(), &mut out);
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

fn read(table: &str, deps: &DeValue, out: &mut Vec<CargoDep>) {
    let DeValue::Table(deps) = deps else { return };
    for (key, value) in deps {
        let key = key.get_ref().to_string();
        let mut d = CargoDep { key: key.clone(), name: key, version: None, local: false, table: table.to_string() };
        match value.get_ref() {
            DeValue::String(v) => d.version = Some(v.to_string()),
            DeValue::Table(t) => {
                for (k, v) in t {
                    match (k.get_ref().as_ref(), v.get_ref()) {
                        ("version", DeValue::String(w)) => d.version = Some(w.to_string()),
                        ("package", DeValue::String(w)) => d.name = w.to_string(),
                        ("path" | "git", _) => d.local = true,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        out.push(d);
    }
}

/// The packages of a `Cargo.lock`: each name.
pub fn locked(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .lines()
        .filter_map(|l| l.strip_prefix("name = \"").and_then(|r| r.strip_suffix('"')))
        .map(String::from)
        .collect();
    out.sort();
    out.dedup();
    out
}
