//! The Rust `mitra generate` writes, put to Verus (`[generate] prove =
//! true`): by generate, once the crate is written, and by explain, asks
//! and blame, each time, as they run the tests. No result is stored, so
//! none is out of date. What is stored, in `DIR/generate.lock`, is what
//! was asked: the hash of the code, and of what the model said of each
//! claim. A proof counts only while both are as they were.

use mitra_lang::catalogue::{G016, G017, R021};
use mitra_lang::emit::{Emitted, Proof};
use mitra_lang::evidence::Ruling;
use mitra_lang::explain::VERUS;
use mitra_lang::model::{Model, Path as At};
use mitra_lang::pin::{hash, Proofs};
use mitra_lang::store::{finding, ReaderFinding};
use mitra_store::settings::Toolchain;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{blocks_of, tasks};

/// What Verus says of one function.
enum Said {
    Proved,
    /// Proved, taking as given what these say, which are not proved.
    If(Vec<String>),
    /// Not proved: the errors Verus gives.
    Not(String),
}

/// The proofs of the crate in `dir` run: what is said of each, in their
/// order, or why the prover did not run to its end.
fn judged(dir: &Path, proofs: &[Proof], toolchain: &Toolchain) -> Result<Vec<Said>, String> {
    let command = toolchain.prove.join(" ");
    // Cargo skips a crate built already, and Verus then says nothing of it:
    // what it built of this one is removed first, in a folder of its own,
    // so that the tests are not built again.
    let built = dir.join("target/verus");
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    let name = manifest.lines().find_map(|l| l.strip_prefix("name = \"")).unwrap_or_default().trim_end_matches('"').to_string();
    // (`cargo verus` builds in a folder below, which cargo marks as its own.)
    for below in std::fs::read_dir(&built).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("CACHEDIR.TAG").exists()) {
        let clean = ["cargo", "clean", "--quiet", "--package", &name].map(String::from);
        let (cleaned, why) = tasks::command_in(dir, &clean, "", Some(&below))?;
        if !cleaned {
            return Err(format!("`{}` in {} failed\n\n{}", clean.join(" "), dir.display(), why.trim_end()));
        }
    }
    let ran = tasks::command_in(dir, &toolchain.prove, "", Some(&built));
    let (_, said) = ran.map_err(|why| format!("{why}: install Verus, or say its command in mitra.toml, `[toolchain.{}] prove`", toolchain.language))?;
    let report =
        report(&said).ok_or_else(|| format!("`{command}` in {} proved nothing, it stopped before\n\n{}", dir.display(), before_report(&said).trim_end()))?;
    let holds = |path: &str| proofs.iter().find(|p| p.path == path).is_some_and(|p| report.get(&p.rust) == Some(&true));
    let of = |p: &Proof| {
        if !holds(&p.path) {
            return Said::Not(said_of(dir, &p.path, &said));
        }
        // What it stands on: every function reached by its calls.
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        let mut next: Vec<&str> = p.calls.iter().map(|c| c.as_str()).collect();
        while let Some(c) = next.pop() {
            if reached.insert(c) {
                next.extend(proofs.iter().filter(|q| q.path == c).flat_map(|q| q.calls.iter().map(|c| c.as_str())));
            }
        }
        let under: Vec<String> = reached.iter().filter(|c| !holds(c)).map(|c| format!("`{c}`")).collect();
        match under.is_empty() {
            true => Said::Proved,
            false => Said::If(under),
        }
    };
    Ok(proofs.iter().map(of).collect())
}

/// The claims of `p`, named; of one with none, what is asked of it.
fn names(p: &Proof) -> String {
    match p.claims.is_empty() {
        true => "that it gives what its body gives".to_string(),
        false => p.claims.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", "),
    }
}

/// Generate's: the crate in `dir` put to the prover, and what it says of
/// each claim it was given. `false` when it did not run to its end.
pub fn prove(dir: &Path, work: &Path, model: &Model, emitted: &Emitted, toolchain: &Toolchain) -> Result<bool, String> {
    // The claims it is not asked, each with why.
    let doc = work.join("proofs.md");
    let left: String = emitted.unproved.iter().map(|(path, claim, why)| format!("- `{path}`, claim `{claim}`: {why}\n")).collect();
    let text = format!("# Claims Verus is not asked to prove\n\nWritten by `mitra generate`. Each is tested, as every claim is.\n\n{left}");
    std::fs::write(&doc, text).map_err(|e| format!("cannot write {}: {e}", doc.display()))?;
    let left = match emitted.unproved.len() {
        0 => String::new(),
        n => format!("; {n} are not asked, each with why: {}", doc.display()),
    };
    if emitted.proofs.is_empty() {
        out!("proved  no claim is one Verus can be asked{left}");
        return Ok(true);
    }
    keep(dir, model, &emitted.proofs)?;
    let judged = match judged(dir, &emitted.proofs, toolchain) {
        Ok(judged) => judged,
        Err(why) => {
            out!("\nerror[{G017}]: {why}");
            return Ok(false);
        }
    };
    let (mut proved, mut open) = (0, 0);
    for (p, said) in emitted.proofs.iter().zip(judged) {
        let names = names(p);
        match said {
            Said::Proved => proved += p.claims.len(),
            _ => open += p.claims.len(),
        }
        match said {
            Said::Proved | Said::If(_) if p.claims.is_empty() => {}
            Said::Proved => out!("proved  {}: {names}, for every input", p.path),
            Said::If(under) => out!("warning[{G016}]: {names} of `{}` would be proved if {} were, which it calls: still only tested", p.path, under.join(", ")),
            Said::Not(why) => {
                out!("\nwarning[{G016}]: Verus does not prove `{}`: {names}. The code may be wrong, or Verus may lack a hint: still only tested\n{why}", p.path)
            }
        }
    }
    out!("proved  {proved} claims on the Rust written, {open} not proved{left}");
    Ok(true)
}

/// The lines of `DIR/generate.lock` this module writes.
const HEAD: &str = "# What Verus is asked: the hash of src/lib.rs; each function, its name in Rust and those it calls; each claim, with the hash of what the model says of it.";

/// Keeps in `DIR/generate.lock` what Verus is asked of the crate.
fn keep(dir: &Path, model: &Model, proofs: &[Proof]) -> Result<(), String> {
    let pins = Proofs::of(model);
    let mut text = format!("{HEAD}\nproved-code {:016x}\n", hash(&code(dir)));
    for p in proofs {
        text.push_str(&format!("proof {}\n", [&[p.path.clone(), p.rust.clone()], &p.calls[..]].concat().join(" ")));
        for c in &p.claims {
            if let Some(pin) = pins.pin(&claim(&p.path, c)) {
                text.push_str(&format!("proved-claim {} {c} {pin}\n", p.path));
            }
        }
    }
    let file = dir.join("generate.lock");
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::write(&file, format!("{old}{text}")).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

pub fn code(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("src/lib.rs")).unwrap_or_default()
}

fn claim(function: &str, name: &str) -> At {
    let mut names: Vec<&str> = function.split("::").collect();
    names.push(name);
    At::to(&names)
}

/// What `DIR/generate.lock` says Verus is asked.
struct Asked {
    code: String,
    proofs: Vec<Proof>,
    /// The hash of what the model said of each claim, by its path.
    pins: BTreeMap<String, String>,
}

fn asked(dir: &Path) -> Option<Asked> {
    let mut out: Option<Asked> = None;
    for words in tasks::lines_of(&dir.join("generate.lock")) {
        match (&words[..], &mut out) {
            ([word, code], _) if word == "proved-code" => out = Some(Asked { code: code.clone(), proofs: vec![], pins: BTreeMap::new() }),
            ([word, path, rust, calls @ ..], Some(o)) if word == "proof" => {
                o.proofs.push(Proof { path: path.clone(), rust: rust.clone(), claims: vec![], calls: calls.to_vec() })
            }
            ([word, path, name, pin], Some(o)) if word == "proved-claim" => {
                o.pins.insert(claim(path, name).to_string(), pin.clone());
                o.proofs.iter_mut().filter(|p| p.path == *path).for_each(|p| p.claims.push(name.clone()));
            }
            _ => {}
        }
    }
    out
}

/// What the proofs of the crates written say of the system.
#[derive(Default)]
pub struct Read {
    pub lines: Vec<String>,
    pub rulings: Vec<Ruling>,
    pub findings: Vec<ReaderFinding>,
    /// How many functions are not proved, none when a prover did not run.
    pub unproved: Option<usize>,
}

/// Explain's: each crate of `crates` that `mitra generate` wrote for
/// Verus put to it, and each claim proved. `run` is false for
/// `--no-test`, which says so; `shown` places a file for a finding.
pub fn read(crates: &[PathBuf], model: &Model, toolchain: &Toolchain, run: bool, shown: &dyn Fn(&Path) -> String) -> Read {
    let mut out = Read { unproved: Some(0), ..Read::default() };
    let pins = Proofs::of(model);
    let mut proved: BTreeSet<String> = BTreeSet::new();
    for dir in crates {
        let Some(asked) = asked(dir) else { continue };
        let place = shown(&dir.join("src/lib.rs"));
        if !run {
            out.lines.push(format!("`--no-test`: the proofs of {} are not run, and count for nothing", shown(dir)));
            continue;
        }
        let code = code(dir);
        let line = |path: &str| 1 + code.lines().position(|l| l.trim_start().strip_prefix("// mitra: implements ") == Some(path)).unwrap_or(0);
        let mut say = |code, line, message: String| out.findings.push(finding(code, &place, line, message));
        if format!("{:016x}", hash(&code)) != asked.code {
            say(R021, 1, "the code changed since `mitra generate` wrote it for Verus, so none of its proofs counts: run `mitra generate` again".to_string());
            continue;
        }
        let judged = match judged(dir, &asked.proofs, toolchain) {
            Ok(judged) => judged,
            Err(why) => {
                say(G017, 1, format!("no proof counts: {why}"));
                out.unproved = None;
                continue;
            }
        };
        let (mut counted, mut open) = (0, 0);
        for (p, said) in asked.proofs.iter().zip(judged) {
            let names = names(p);
            match said {
                Said::Proved => {
                    for c in &p.claims {
                        let at = claim(&p.path, c);
                        // The claim as it was asked is the claim as it is.
                        match pins.pin(&at) {
                            Some(now) if asked.pins.get(&at.to_string()) == Some(&now) => {
                                counted += 1;
                                if proved.insert(at.to_string()) {
                                    out.rulings.push(Ruling { prop: at, by: VERUS.to_string(), passed: true });
                                }
                            }
                            Some(_) => say(R021, line(&p.path), format!("Verus proves `{at}` as it was when the code was written, and the model says something else now of it, or of what it reads: the proof does not count until `mitra generate` runs again")),
                            None => say(R021, line(&p.path), format!("Verus proves `{at}`, a claim the model no longer has: run `mitra generate` again")),
                        }
                    }
                }
                Said::If(under) => {
                    open += p.claims.len();
                    if !p.claims.is_empty() {
                        say(G016, line(&p.path), format!("{names} of `{}` would be proved if {} were, which it calls: not counted", p.path, under.join(", ")));
                    }
                }
                Said::Not(why) => {
                    open += p.claims.len();
                    out.unproved = out.unproved.map(|n| n + 1);
                    say(
                        G016,
                        line(&p.path),
                        format!(
                            "Verus does not prove `{}`: {names}. The code may be wrong, or Verus may lack a hint: it counts neither for nor against\n{}",
                            p.path,
                            why.trim_end()
                        ),
                    );
                }
            }
        }
        out.lines.push(format!("ran `{}` in {}: {counted} claims proved on the code, {open} not proved", toolchain.prove.join(" "), shown(dir)));
    }
    out
}

/// How Verus's report begins, with `--output-json`.
const REPORT: &str = "{\n  \"func-details\"";

/// What Verus's report, a JSON object in `said`, says of each function of
/// the crate, by its name in Rust: whether it is proved. `None` when it
/// has none, or stopped before proving.
fn report(said: &str) -> Option<BTreeMap<String, bool>> {
    let at = said.find(REPORT)?;
    let report: serde_json::Value = serde_json::Deserializer::from_str(&said[at..]).into_iter().next()?.ok()?;
    let results = &report["verification-results"];
    let ran = results["verified"].as_u64()? + results["errors"].as_u64()?;
    if ran == 0 || results["encountered-vir-error"].as_bool()? {
        return None;
    }
    let mut out = BTreeMap::new();
    for module in report["times-ms"]["smt"]["smt-run-module-times"].as_array()? {
        for f in module["function-breakdown"].as_array().into_iter().flatten() {
            if let (Some(name), Some(ok)) = (f["def-path"].as_str(), f["success"].as_bool()) {
                // Proved when each part of its proof is.
                *out.entry(name.to_string()).or_insert(true) &= ok;
            }
        }
    }
    Some(out)
}

/// What the prover prints before its report.
fn before_report(said: &str) -> &str {
    &said[..said.find(REPORT).unwrap_or(said.len())]
}

/// The errors of `said` in the function at `path` of the model, in the
/// library in `dir`: all of them when none is found in it.
fn said_of(dir: &Path, path: &str, said: &str) -> String {
    let lib = code(dir);
    let errors: Vec<String> = blocks_of(before_report(said)).into_iter().filter(|b| b.starts_with("error") && b.contains("--> src/lib.rs:")).collect();
    let lines: Vec<&str> = lib.lines().collect();
    let of = |b: &&String| {
        let at = b.find("--> src/lib.rs:").map_or(0, |k| k + "--> src/lib.rs:".len());
        let line: usize = b[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        // An `ensures` is above its function: the tie above both is of it.
        let tie = lines[..line.min(lines.len())].iter().rev().find_map(|l| l.trim_start().strip_prefix("// mitra: implements "));
        tie == Some(path)
    };
    let own: Vec<&String> = errors.iter().filter(of).collect();
    let shown = if own.is_empty() { errors.iter().collect() } else { own };
    shown.iter().map(|b| format!("\n{b}\n")).collect()
}
