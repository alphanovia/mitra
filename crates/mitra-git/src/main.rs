//! `mitra git REV MODEL [explain's options]`: explains the model as it was
//! at the git revision REV and as it is in the working folder, and says
//! what differs (`mitra diff`). A plugin: `mitra git` runs this program,
//! `mitra-git`, which runs `mitra explain` twice. Mitra knows nothing of
//! it, nor of git.
//!
//! REV is checked out in a folder of its own (`git worktree`), deleted at
//! the end: the working folder is never touched.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: mitra git REV MODEL [--code DIR]... [--no-test] [--store FILE]...

  REV    a git revision to compare with: a branch, a tag, a commit
  MODEL  the model, and options of `mitra explain`, run at REV and on the
         working folder, from this same folder of the project";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (rev, explain) = match args {
        [rev, rest @ ..] if !rev.starts_with('-') && rest.iter().any(|a| !a.starts_with('-')) => (rev, rest),
        _ => return Err(USAGE.to_string()),
    };
    // Each is read once, or written here.
    if let Some(own) = explain.iter().find(|a| ["--json", "--report"].contains(&a.as_str())) {
        return Err(format!("`{own}` is of one run, and `mitra git` makes two\n\n{USAGE}"));
    }
    let here = std::env::current_dir().map_err(|e| format!("cannot tell the folder: {e}"))?;
    // The folder within the repository: the same one is used at REV.
    let within = git(&here, &["rev-parse", "--show-prefix"])?;
    let commit = git(&here, &["rev-parse", "--verify", "--end-of-options", &format!("{rev}^{{commit}}")])
        .map_err(|_| format!("`{rev}` is no git revision of this repository"))?;
    let work = Work::new(&here)?;
    let then = work.folder.join("tree");
    git(&here, &["worktree", "add", "--quiet", "--detach", &then.to_string_lossy(), &commit])?;
    let (before, after) = (work.folder.join("before.json"), work.folder.join("after.json"));
    said(&then.join(&within), explain, &before).map_err(|e| format!("at {rev}: {e}"))?;
    said(&here, explain, &after).map_err(|e| format!("in the working folder: {e}"))?;
    let status = mitra().arg("diff").args([&before, &after]).status().map_err(|e| format!("cannot run mitra: {e}"))?;
    match status.success() {
        true => Ok(()),
        false => Err("`mitra diff` failed".to_string()),
    }
}

/// `mitra explain` in `folder`, what it says written to `json`. Its exit
/// code says what it found, so only the file tells whether it read.
fn said(folder: &Path, explain: &[String], json: &Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("the folder is not there".to_string());
    }
    let out = mitra().current_dir(folder).arg("explain").args(explain).arg("--json").arg(json).output().map_err(|e| format!("cannot run mitra: {e}"))?;
    match json.is_file() {
        true => Ok(()),
        false => Err(format!("`mitra explain` did not read the model\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))),
    }
}

/// The `mitra` that runs this plugin, or the one on `PATH`.
fn mitra() -> Command {
    Command::new(std::env::var_os("MITRA").unwrap_or_else(|| "mitra".into()))
}

fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").current_dir(folder).args(args).output().map_err(|e| format!("cannot run git: {e}"))?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string()),
        false => Err(format!("git {}: {}", args[0], String::from_utf8_lossy(&out.stderr).trim_end())),
    }
}

/// A folder of this run's own, and the checkout in it, both removed at
/// its end, however it ends.
struct Work {
    folder: PathBuf,
    repository: PathBuf,
}

impl Work {
    fn new(repository: &Path) -> Result<Work, String> {
        let folder = std::env::temp_dir().join(format!("mitra-git-{}", std::process::id()));
        // Not one that is there: it would be deleted.
        std::fs::create_dir(&folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
        Ok(Work { folder, repository: repository.to_path_buf() })
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let tree = self.folder.join("tree");
        if tree.exists() {
            let _ = git(&self.repository, &["worktree", "remove", "--force", &tree.to_string_lossy()]);
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
