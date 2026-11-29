//! Running a program, for every environment module.

use std::path::Path;
use std::process::Command;

/// What a program said: whether it ended well, and its output.
pub struct Ran {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

/// Runs `program args` in `dir`. A program that cannot start is a failure
/// whose message says so.
pub fn run(dir: &Path, program: &str, args: &[&str]) -> Ran {
    run_with(dir, program, args, &[])
}

pub fn run_with(dir: &Path, program: &str, args: &[&str], env: &[(&str, &str)]) -> Ran {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir);
    for (k, v) in env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => Ran {
            ok: o.status.success(),
            out: String::from_utf8_lossy(&o.stdout).into_owned(),
            err: String::from_utf8_lossy(&o.stderr).into_owned(),
        },
        Err(e) => Ran {
            ok: false,
            out: String::new(),
            err: format!("cannot run `{program}`: {e}"),
        },
    }
}

/// The last `n` lines of a text: what a brief or a log keeps of a long output.
pub fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(n);
    lines[from..].join("\n")
}

/// A path of its own in the temporary folder, for one use: tests run in
/// threads of one process, so the process id alone would clash.
pub fn scratch(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!("factory-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
}
