//! What Mitra compiled from the bodies of the model, as evidence of its
//! ties: `mitra generate` keeps in `DIR/generate.lock` which functions it
//! compiled, the hash of the code it wrote and of what the model said of
//! each; explain, asks and blame read it. The compiler's word counts only
//! while both are as they were: code someone edited, or whose body
//! changed, is no longer what it wrote.

use mitra_lang::catalogue::R021;
use mitra_lang::emit::Emitted;
use mitra_lang::model::{Model, Tie};
use mitra_lang::pin::{hash, Proofs};
use mitra_lang::store::{finding, ReaderFinding};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::{proofs, tasks};

/// The lines of `DIR/generate.lock` this module writes.
const HEAD: &str = "# What Mitra compiled, by its version, with the hash of src/lib.rs; each function, with the hash of what the model says of it.";

/// Keeps in `DIR/generate.lock` what was compiled of the crate, from the
/// bodies `model` gives.
pub fn keep(dir: &Path, model: &Model, emitted: &Emitted) -> Result<(), String> {
    let pins = Proofs::of(model);
    // A body an agent wrote for a function the model leaves open is
    // compiled too, and is the agent's word, not the model's.
    let says_body = |path: &str| {
        let own = path.rsplit_once("::").and_then(|(part, name)| model.parts.iter().find(|p| p.name == part)?.functions.iter().find(|f| f.name == name));
        own.or_else(|| model.generics.written(path)).is_some_and(|f| f.body.is_some())
    };
    let paths: BTreeSet<String> = emitted.compiled.iter().map(|(path, ..)| generic(path)).filter(|p| says_body(p)).collect();
    let functions: Vec<(String, String)> = paths.into_iter().filter_map(|p| pins.function(&p).map(|pin| (p, pin))).collect();
    if functions.is_empty() {
        return Ok(());
    }
    let mut text = format!("{HEAD}\ncompiled-by {} {:016x}\n", env!("CARGO_PKG_VERSION"), hash(&proofs::code(dir)));
    for (path, pin) in functions {
        text.push_str(&format!("compiled {path} {pin}\n"));
    }
    let file = dir.join("generate.lock");
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::write(&file, format!("{old}{text}")).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// The function of the model `path` was made of: itself, or its generic.
fn generic(path: &str) -> String {
    match path.find('<') {
        Some(k) if path.ends_with('>') => path[..k].to_string(),
        _ => path.to_string(),
    }
}

/// What Mitra's compiler says of the system.
#[derive(Default)]
pub struct Read {
    pub lines: Vec<String>,
    /// The ties to code it compiled, as it wrote it.
    pub ties: Vec<Tie>,
    pub findings: Vec<ReaderFinding>,
}

/// Explain's: of `ties`, those to code Mitra compiled in `crates`.
/// `shown` places a file as the ties do.
pub fn read(crates: &[PathBuf], model: &Model, ties: &[Tie], shown: &dyn Fn(&Path) -> String) -> Read {
    let mut out = Read::default();
    let pins = Proofs::of(model);
    for dir in crates {
        let lines = tasks::lines_of(&dir.join("generate.lock"));
        let Some((version, code)) = lines.iter().find_map(|l| match &l[..] {
            [word, version, code] if word == "compiled-by" => Some((version, code)),
            _ => None,
        }) else {
            continue;
        };
        let functions: Vec<(&String, &String)> = lines
            .iter()
            .filter_map(|l| match &l[..] {
                [word, path, pin] if word == "compiled" => Some((path, pin)),
                _ => None,
            })
            .collect();
        let place = shown(&dir.join("src/lib.rs"));
        let written = proofs::code(dir);
        if format!("{:016x}", hash(&written)) != *code {
            let message = format!("the code changed since Mitra compiled it: that its {} compiled functions do what their bodies do is no longer Mitra's word, only what tests and reviews say. Run `mitra generate` again, or `--override` the one to write by hand", functions.len());
            out.findings.push(finding(R021, &place, 1, message));
            continue;
        }
        let mut counted = 0;
        for (path, pin) in functions {
            let line = 1 + written.lines().position(|l| l.trim_start().strip_prefix("// mitra: implements ") == Some(path)).unwrap_or(0);
            let now = pins.function(path);
            if now.as_ref() != Some(pin) {
                let message = match now {
                    Some(_) => format!("Mitra compiled `{path}` as the model was then, and it says something else now of it, or of what it reads: that code is not its word until `mitra generate` runs again"),
                    None => format!("Mitra compiled `{path}`, a function the model no longer has: run `mitra generate` again"),
                };
                out.findings.push(finding(R021, &place, line, message));
                continue;
            }
            let own = ties.iter().filter(|t| t.item.to_string() == *path && t.at.path.join("/").starts_with(&format!("{place}/")));
            let before = out.ties.len();
            out.ties.extend(own.cloned());
            counted += usize::from(out.ties.len() > before);
        }
        out.lines.push(format!("compiled by Mitra {version} in {}: {counted} functions, their code as it wrote it", shown(dir)));
    }
    out
}
