//! The factory's evaluation (see README.md): test models run against a
//! factory binary, judged from the outside only: its `report.json`, its
//! output branch, and hidden checks the sessions never see.

pub mod case;
pub mod check;
pub mod compare;
pub mod promises;
pub mod report;
pub mod runner;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What a program said: whether it ended well, and its output.
pub struct Ran {
    pub ok: bool,
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// Runs `program args` in `dir`, with `input` on its standard input and
/// the variables `unset` taken away.
pub fn run_with(dir: &Path, program: &str, args: &[&str], unset: &[&str], input: Option<&str>) -> Ran {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir);
    for k in unset {
        c.env_remove(k);
    }
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = c.spawn().and_then(|mut child| {
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin.write_all(text.as_bytes())?;
        }
        child.wait_with_output()
    });
    match child {
        Ok(o) => Ran {
            ok: o.status.success(),
            code: o.status.code(),
            out: String::from_utf8_lossy(&o.stdout).into_owned(),
            err: String::from_utf8_lossy(&o.stderr).into_owned(),
        },
        Err(e) => Ran { ok: false, code: None, out: String::new(), err: format!("cannot run `{program}`: {e}") },
    }
}

pub fn run(dir: &Path, program: &str, args: &[&str]) -> Ran {
    run_with(dir, program, args, &[], None)
}

/// git, under the evaluation's own name, with none of the user's
/// variables that would point it at another repository.
pub fn git(dir: &Path, args: &[&str]) -> Ran {
    let mut all = vec!["-c", "user.name=mitra-factory-eval", "-c", "user.email=eval@localhost"];
    all.extend(args);
    run_with(dir, "git", &all, &["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"], None)
}

/// The last `n` lines of a text.
pub fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// A fresh path in the temporary folder.
pub fn scratch(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!("mitra-factory-eval-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
}

/// Every file under a folder, by path from it, `.git` and `target` aside.
pub fn walk(root: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&rel)) else { continue };
        for e in entries.flatten() {
            let r = rel.join(e.file_name());
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                if name != ".git" && name != "target" {
                    stack.push(r);
                }
            } else {
                out.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

/// A name against a glob of `*` wildcards (`*.ts`, `foo*`).
pub fn glob(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !name.starts_with(first) || name.len() < first.len() + last.len() || !name.ends_with(last) {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}
