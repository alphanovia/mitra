//! Git (see git.mitra), through the `git` program. These verbs are all the
//! factory uses of it.

use crate::tools::run::{run, scratch, tail, Ran};
use crate::vocabulary::{Branch, Files, Folder, Location, Log, Mode, Model, ModelDiff, Request, Revision, Root, Tree};
use std::path::Path;

pub struct Git;

/// Commits are the factory's: its own name, whatever the machine's git says.
const WHO: [&str; 4] = ["-c", "user.name=factory", "-c", "user.email=factory@localhost"];

fn git(f: &Path, args: &[&str]) -> Ran {
    run(f, "git", args)
}

fn failed(what: &str, r: &Ran) -> Log {
    Log::of(format!("git {what} failed: {}", tail(&r.err, 10)))
}

/// The branches the factory owns: it moves them at will. Any other
/// output is written only if it is not in the repository yet.
pub const OWN: &str = "factory/";

/// Whether a path (from the repository's root) is under a root.
pub fn under(root: &Root, path: &str) -> bool {
    root.0.is_empty() || path == root.0 || path.starts_with(&format!("{}/", root.0.trim_end_matches('/')))
}

/// A model's file: a .mitra file, or the mitra.toml.
pub fn is_model_file(path: &str) -> bool {
    path.ends_with(".mitra") || path == "mitra.toml" || path.ends_with("/mitra.toml")
}

/// The files of the work folder git tracks or would track, under a root.
fn files(f: &Path, root: &Root, keep: impl Fn(&str) -> bool) -> Result<Files, Log> {
    let r = git(f, &["ls-files", "--cached", "--others", "--exclude-standard", "-z"]);
    if !r.ok {
        return Err(failed("ls-files", &r));
    }
    let mut out = Files::new();
    for p in r.out.split('\0').filter(|p| !p.is_empty() && under(root, p) && keep(p)) {
        // A file git still tracks but the turn deleted is not there.
        if let Ok(bytes) = std::fs::read(f.join(p)) {
            out.insert(p.to_string(), bytes);
        }
    }
    Ok(out)
}

impl Git {
    // mitra: implements Git::prepare
    /// The work folder as a clone of `repository` at `at`. Nothing to do
    /// when it already is one, at that revision, with nothing changed.
    pub fn prepare(repository: &str, f: &Folder, at: &Revision) -> Result<Folder, Log> {
        let p = &f.0;
        if !p.join(".git").exists() {
            std::fs::create_dir_all(p).map_err(|e| Log::of(format!("cannot make the work folder: {e}")))?;
            let r = git(p, &["clone", "--quiet", repository, "."]);
            if !r.ok {
                return Err(failed("clone", &r));
            }
        }
        // A clone of another repository is never reused: the settings
        // changed, or the folder is someone else's.
        let origin = git(p, &["remote", "get-url", "origin"]);
        if !origin.ok || !same_repository(origin.out.trim(), repository) {
            return Err(Log::of(format!(
                "the work folder {} is a clone of `{}`, not of `{repository}`: give another folder, or remove it",
                p.display(),
                origin.out.trim()
            )));
        }
        let head = git(p, &["rev-parse", "HEAD"]);
        let clean = git(p, &["status", "--porcelain"]);
        if head.ok && head.out.trim() == at.0 && clean.ok && clean.out.trim().is_empty() {
            return Ok(f.clone());
        }
        let _ = git(p, &["fetch", "--quiet", "origin"]);
        let r = git(p, &["checkout", "--quiet", "--force", "--detach", &at.0]);
        if !r.ok {
            return Err(failed("checkout", &r));
        }
        let r = git(p, &["clean", "--quiet", "-fd"]);
        if !r.ok {
            return Err(failed("clean", &r));
        }
        Ok(f.clone())
    }

    // mitra: implements Git::may_write
    /// Whether the output may be written: a branch under `factory/` is the
    /// factory's; any other only if the repository does not have it yet.
    pub fn may_write(f: &Folder, to: &Location) -> Result<(), Log> {
        if to.0.starts_with(OWN) {
            return Ok(());
        }
        let r = git(&f.0, &["ls-remote", "--heads", "origin", &format!("refs/heads/{}", to.0)]);
        if !r.ok {
            return Err(failed("ls-remote", &r));
        }
        if r.out.trim().is_empty() {
            Ok(())
        } else {
            Err(Log::of(format!(
                "the branch `{}` is already in the repository, and is not under `{OWN}`: the factory does not move a branch it did not make",
                to.0
            )))
        }
    }

    // mitra: implements Git::within
    /// Whether nothing changed since the last commit outside the build
    /// and the model: paths git tracks or would track (its ignore rules
    /// and the factory's exclusions hold).
    pub fn within(f: &Folder, build: &Root, model: &Root) -> Result<bool, Log> {
        let r = git(&f.0, &["status", "--porcelain", "-z", "--untracked-files=all"]);
        if !r.ok {
            return Err(failed("status", &r));
        }
        Ok(changed_paths(&r.out).iter().all(|p| under(build, p) || (under(model, p) && is_model_file(p))))
    }

    // mitra: implements Git::model
    /// The model under `root` in the work folder (which `prepare` put at
    /// the revision), pointed at `entry`.
    pub fn model(f: &Folder, root: &Root, entry: &str) -> Result<Model, Log> {
        Ok(Model { files: files(&f.0, root, is_model_file)?, entry: entry.to_string() })
    }

    // mitra: implements Git::code
    pub fn code(f: &Folder, root: &Root) -> Result<Tree, Log> {
        Ok(Tree { files: files(&f.0, root, |p| !is_model_file(p))? })
    }

    // mitra: implements Git::diff
    /// git's diff of two models' files. Each model is written to a folder
    /// of its own first: `git diff --no-index` compares folders.
    pub fn diff(old: &Model, new: &Model) -> ModelDiff {
        let base = scratch("diff");
        let (a, b) = (base.join("old"), base.join("new"));
        if write(&a, &old.files).is_err() || write(&b, &new.files).is_err() {
            return ModelDiff("the models could not be written to be compared".into());
        }
        let r = run(&base, "git", &["diff", "--no-index", "--no-color", "old", "new"]);
        let _ = std::fs::remove_dir_all(&base);
        ModelDiff(r.out)
    }

    // mitra: implements Git::commit
    /// A commit of all the work folder holds, on top of its HEAD. Empty
    /// commits are kept: every turn has its commit and its message.
    pub fn commit(f: &Folder, message: &Log) -> Result<Revision, Log> {
        let r = git(&f.0, &["add", "-A"]);
        if !r.ok {
            return Err(failed("add", &r));
        }
        let msg = message.0.join("\n");
        let mut args: Vec<&str> = WHO.to_vec();
        args.extend(["commit", "--quiet", "--allow-empty", "-m", &msg]);
        let r = git(&f.0, &args);
        if !r.ok {
            return Err(failed("commit", &r));
        }
        Git::head(f)
    }

    // mitra: implements Git::head
    pub fn head(f: &Folder) -> Result<Revision, Log> {
        let r = git(&f.0, &["rev-parse", "HEAD"]);
        if r.ok {
            Ok(Revision(r.out.trim().to_string()))
        } else {
            Err(failed("rev-parse", &r))
        }
    }

    // mitra: implements Git::start
    /// The request's state, committed on the revision: its model written
    /// under its root and, from scratch, the build's sources cleared
    /// (`source` says which, by their path from the build's root). `then`
    /// runs before the commit (the first test run): what it writes that
    /// git keeps, such as a Cargo.lock, is in the commit.
    pub fn start<T>(f: &Folder, q: &Request, source: impl Fn(&str) -> bool, then: impl FnOnce() -> T) -> Result<(Revision, T), Log> {
        Git::put_model(f, &q.model_root, &q.model)?;
        if q.mode == Mode::Scratch {
            Git::clear_code(f, &q.build, source)?;
        }
        let t = then();
        Ok((Git::commit(f, &Log::of(format!("factory: the request ({:?})", q.mode)))?, t))
    }

    // mitra: implements Git::reset
    /// Back to a commit: what a thrown-away turn left is gone.
    pub fn reset(f: &Folder, to: &Revision) -> Result<(), Log> {
        let r = git(&f.0, &["reset", "--quiet", "--hard", &to.0]);
        if !r.ok {
            return Err(failed("reset", &r));
        }
        let r = git(&f.0, &["clean", "--quiet", "-fd"]);
        if r.ok {
            Ok(())
        } else {
            Err(failed("clean", &r))
        }
    }

    // mitra: implements Git::branch
    /// The output branch, at the last commit, pushed to the repository.
    /// The output location is the factory's: it is moved if it was there.
    /// Forced only under `factory/`: any other branch is only made, never
    /// moved (`may_write` said it was not there before the first turn).
    pub fn branch(f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let r = git(&f.0, &["branch", "--force", &to.0, &tip.0]);
        if !r.ok {
            return Err(failed("branch", &r));
        }
        let force = if to.0.starts_with(OWN) { "+" } else { "" };
        let r = git(&f.0, &["push", "--quiet", "origin", &format!("{force}{0}:refs/heads/{0}", to.0)]);
        if !r.ok {
            return Err(failed("push", &r));
        }
        Ok(Branch { name: to.0.clone(), from: from.clone(), tip: tip.clone() })
    }

    // mitra: implements Git::exclude
    /// Tells the work folder's git to leave these paths out (its own
    /// `info/exclude`, never committed): the build's output is not code.
    pub fn exclude(f: &Folder, patterns: &[&str]) -> Result<(), Log> {
        let file = f.0.join(".git/info/exclude");
        let had = std::fs::read_to_string(&file).unwrap_or_default();
        let mut text = had.clone();
        for p in patterns {
            if !had.lines().any(|l| l == *p) {
                text.push_str(&format!("{p}\n"));
            }
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Log::of(format!("cannot write git's exclude: {e}")))?;
        }
        std::fs::write(&file, text).map_err(|e| Log::of(format!("cannot write git's exclude: {e}")))
    }

    // mitra: implements Git::put_model
    /// Writes a model's files into the work folder, in place of the model
    /// there under `root`.
    pub fn put_model(f: &Folder, root: &Root, m: &Model) -> Result<(), Log> {
        for p in files(&f.0, root, is_model_file)?.keys() {
            let _ = std::fs::remove_file(f.0.join(p));
        }
        write(&f.0, &m.files).map_err(|e| Log::of(format!("cannot write the model: {e}")))
    }

    // mitra: implements Git::clear_code
    /// Removes the build's sources under `root` (`source` says which, by
    /// their path from the root), the model and every other file kept: a
    /// build from scratch keeps the README, the ignore rules, the CI.
    pub fn clear_code(f: &Folder, root: &Root, source: impl Fn(&str) -> bool) -> Result<(), Log> {
        let rel = |p: &str| -> String {
            let r = root.0.trim_end_matches('/');
            if r.is_empty() { p.to_string() } else { p[r.len()..].trim_start_matches('/').to_string() }
        };
        for p in files(&f.0, root, |p| !is_model_file(p) && source(&rel(p)))?.keys() {
            let _ = std::fs::remove_file(f.0.join(p));
        }
        Ok(())
    }
}

/// Whether git's remote and the settings name the same repository: the
/// same text, or the same folder.
fn same_repository(remote: &str, repository: &str) -> bool {
    let folder = |s: &str| std::fs::canonicalize(s).ok();
    remote == repository || matches!((folder(remote), folder(repository)), (Some(a), Some(b)) if a == b)
}

/// The paths of `git status --porcelain -z`: each entry is `XY path`, and
/// a rename or copy is followed by the path it came from.
fn changed_paths(out: &str) -> Vec<String> {
    let mut paths = vec![];
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    while let Some(e) = entries.next() {
        if e.len() < 4 {
            continue;
        }
        let (status, path) = (&e[..2], &e[3..]);
        paths.push(path.to_string());
        if status.contains(['R', 'C']) {
            if let Some(from) = entries.next() {
                paths.push(from.to_string());
            }
        }
    }
    paths
}

/// Writes files under a folder.
pub fn write(dir: &Path, fs: &Files) -> std::io::Result<()> {
    for (p, bytes) in fs {
        let path = dir.join(p);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    std::fs::create_dir_all(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_files_are_told_apart() {
        assert!(is_model_file("src/factory.mitra"));
        assert!(is_model_file("mitra.toml"));
        assert!(!is_model_file("src/lib.rs"));
        assert!(under(&Root("src".into()), "src/a.rs") && !under(&Root("src".into()), "srcx/a.rs") && under(&Root(String::new()), "a"));
    }

    #[test]
    fn status_paths_are_read_renames_included() {
        let out = " M src/lib.rs\0?? README\0R  new.rs\0old.rs\0";
        assert_eq!(changed_paths(out), vec!["src/lib.rs", "README", "new.rs", "old.rs"]);
        assert!(changed_paths("").is_empty());
    }
}
