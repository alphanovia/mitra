//! Git (see world.mitra), through the `git` program.

use crate::run::{join, run, scratch, tail, write, Ran};
use crate::vocabulary::{Branch, Diff, Files, Folder, Location, Log, Model, Request, Revision, Tree};
use std::path::Path;

/// Git, through the `git` program.
pub struct GitCli;

/// Commits are the factory's: its own name, whatever the machine's git says.
const WHO: [&str; 4] = ["-c", "user.name=mitra-factory", "-c", "user.email=factory@localhost"];

/// The branches the factory owns: it moves them at will. Any other output
/// is only made, never moved.
pub const OWN: &str = "factory/";

fn git(dir: &Path, args: &[&str]) -> Ran {
    let mut all: Vec<&str> = WHO.to_vec();
    all.extend(args);
    run(dir, "git", &all)
}

fn failed(what: &str, r: &Ran) -> Log {
    Log::of(format!("git {what} failed: {}", tail(&r.err, 10)))
}

/// Whether a path is under a root ("" holds everything).
pub fn under(root: &str, path: &str) -> bool {
    let root = root.trim_end_matches('/');
    root.is_empty() || path == root || path.starts_with(&format!("{root}/"))
}

/// A model's file: a .mitra file (its store among them) or mitra.toml.
pub fn is_model_file(path: &str) -> bool {
    path.ends_with(".mitra") || path == "mitra.toml" || path.ends_with("/mitra.toml")
}

/// A build's source, by its path from the build's root: what a build from
/// scratch clears. The README, the ignore rules and the rest are kept.
pub fn is_source(path: &str) -> bool {
    ["Cargo.toml", "Cargo.lock", "build.rs"].contains(&path) || ["src/", "tests/", "benches/", "examples/"].iter().any(|d| path.starts_with(d))
}

/// The files git tracks or would track under a root, by path from it.
fn files(f: &Folder, root: &str, keep: impl Fn(&str) -> bool) -> Files {
    let r = git(&f.path, &["ls-files", "--cached", "--others", "--exclude-standard", "-z"]);
    let mut out = Files::new();
    for p in r.out.split('\0').filter(|p| !p.is_empty() && under(root, p)) {
        let rel = p[root.trim_end_matches('/').len()..].trim_start_matches('/');
        if !keep(rel) {
            continue;
        }
        // A file git still tracks but the session deleted is not there.
        if let Ok(bytes) = std::fs::read(f.path.join(p)) {
            out.insert(rel.to_string(), bytes);
        }
    }
    out
}

impl crate::world::Git for GitCli {
    /// A fresh clone at the revision (the work folder must not hold
    /// anything yet), the build's sources cleared, the model written, one
    /// commit. The build's output (`target/`) is left out of git.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log> {
        let p = &f.path;
        if p.exists() && std::fs::read_dir(p).map(|mut d| d.next().is_some()).unwrap_or(true) {
            return Err(Log::of(format!("the work folder {} is not empty: give another, or remove it", p.display())));
        }
        std::fs::create_dir_all(p).map_err(|e| Log::of(format!("cannot make the work folder: {e}")))?;
        let r = git(p, &["clone", "--quiet", &f.repository, "."]);
        if !r.ok {
            return Err(failed("clone", &r));
        }
        let r = git(p, &["checkout", "--quiet", "--detach", &q.at.0]);
        if !r.ok {
            return Err(failed("checkout", &r));
        }
        std::fs::write(p.join(".git/info/exclude"), "target/\n").map_err(|e| Log::of(format!("cannot write git's exclude: {e}")))?;
        for rel in files(f, &f.build_root, |rel| is_source(rel) && !is_model_file(rel)).keys() {
            let _ = std::fs::remove_file(p.join(join(&f.build_root, rel)));
        }
        for rel in files(f, &f.model_root, is_model_file).keys() {
            let _ = std::fs::remove_file(p.join(join(&f.model_root, rel)));
        }
        write(&p.join(&f.model_root), &q.model.files).map_err(|e| Log::of(format!("cannot write the model: {e}")))?;
        let r = git(p, &["add", "-A"]);
        if !r.ok {
            return Err(failed("add", &r));
        }
        let r = git(p, &["commit", "--quiet", "--allow-empty", "-m", "factory: the request"]);
        if !r.ok {
            return Err(failed("commit", &r));
        }
        head(f)
    }

    /// A commit of all the folder holds, on `tip` (its HEAD). Nothing
    /// changed: no commit, `tip` again.
    fn commit(&self, f: &Folder, tip: &Revision, message: &Log) -> Result<Revision, Log> {
        let r = git(&f.path, &["add", "-A"]);
        if !r.ok {
            return Err(failed("add", &r));
        }
        if git(&f.path, &["diff", "--cached", "--quiet"]).ok {
            return Ok(tip.clone());
        }
        let r = git(&f.path, &["commit", "--quiet", "-m", &message.text()]);
        if !r.ok {
            return Err(failed("commit", &r));
        }
        head(f)
    }

    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff(git(&f.path, &["diff", "--no-color", &from.0, &to.0]).out)
    }

    /// git's diff of two models, each written to a folder of its own.
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        let base = scratch("diff");
        if write(&base.join("old"), &old.files).is_err() || write(&base.join("new"), &new.files).is_err() {
            return Diff("the models could not be written to be compared".into());
        }
        let r = run(&base, "git", &["diff", "--no-index", "--no-color", "old", "new"]);
        let _ = std::fs::remove_dir_all(&base);
        Diff(r.out)
    }

    /// The output branch at the tip, pushed to the repository: moved if it
    /// is the factory's (under `factory/`), else only made.
    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let force = if to.0.starts_with(OWN) { "+" } else { "" };
        let r = git(&f.path, &["push", "--quiet", "origin", &format!("{force}{}:refs/heads/{}", tip.0, to.0)]);
        if !r.ok {
            return Err(failed("push", &r));
        }
        // `from` as a full hash, whatever name the request gave it.
        let full = git(&f.path, &["rev-parse", &format!("{}^{{commit}}", from.0)]);
        let from = if full.ok { Revision(full.out.trim().to_string()) } else { from.clone() };
        Ok(Branch { name: to.0.clone(), from, tip: tip.clone() })
    }
}

fn head(f: &Folder) -> Result<Revision, Log> {
    let r = git(&f.path, &["rev-parse", "HEAD"]);
    if r.ok {
        Ok(Revision(r.out.trim().to_string()))
    } else {
        Err(failed("rev-parse", &r))
    }
}

/// The model in the folder, as a session left it.
pub fn model(f: &Folder, entry: &str) -> Model {
    Model { files: files(f, &f.model_root, is_model_file), entry: entry.to_string() }
}

/// The code in the folder, as a session left it.
pub fn tree(f: &Folder) -> Tree {
    Tree { files: files(f, &f.build_root, |p| !is_model_file(p)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_files_and_sources_are_told_apart() {
        assert!(is_model_file("src/factory.mitra") && is_model_file("mitra.toml") && is_model_file("evidence.mitra"));
        assert!(!is_model_file("src/lib.rs"));
        assert!(is_source("Cargo.toml") && is_source("src/lib.rs") && is_source("tests/t.rs"));
        assert!(!is_source("README.md") && !is_source(".gitignore"));
        assert!(under("src", "src/a.rs") && !under("src", "srcx/a.rs") && under("", "a"));
    }
}
