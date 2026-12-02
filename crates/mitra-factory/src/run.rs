//! Running a program, for every environment module.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What a program said: whether it ended well, and its output.
pub struct Ran {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

/// Runs `program args` in `dir`. A program that cannot start is a failure
/// whose message says so.
pub fn run(dir: &Path, program: &str, args: &[&str]) -> Ran {
    run_in(dir, program, args, &[], None)
}

/// The same, with variables taken away and text written on its input.
pub fn run_in(dir: &Path, program: &str, args: &[&str], unset: &[&str], input: Option<&str>) -> Ran {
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
        Ok(o) => Ran { ok: o.status.success(), out: String::from_utf8_lossy(&o.stdout).into_owned(), err: String::from_utf8_lossy(&o.stderr).into_owned() },
        Err(e) => Ran { ok: false, out: String::new(), err: format!("cannot run `{program}`: {e}") },
    }
}

/// The last `n` lines of a text.
pub fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// A path of its own in the temporary folder, for one use.
pub fn scratch(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!("mitra-factory-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
}

/// Joins a root ("" for none) and a path.
pub fn join(root: &str, path: &str) -> String {
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        path.to_string()
    } else {
        format!("{root}/{path}")
    }
}

/// Writes files under a folder.
pub fn write(dir: &Path, fs: &crate::vocabulary::Files) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (p, bytes) in fs {
        let path = dir.join(p);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    Ok(())
}
