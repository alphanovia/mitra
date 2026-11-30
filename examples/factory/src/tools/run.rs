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
    run_in(dir, program, args, Call { env, ..Call::default() })
}

/// What else a call needs: variables to set or to take away, and what is
/// written on its standard input (none: it reads nothing).
#[derive(Default)]
pub struct Call<'a> {
    pub env: &'a [(&'a str, &'a str)],
    pub unset: &'a [&'a str],
    pub input: Option<&'a str>,
}

pub fn run_in(dir: &Path, program: &str, args: &[&str], call: Call) -> Ran {
    use std::io::Write;
    use std::process::Stdio;
    let mut c = Command::new(program);
    c.args(args).current_dir(dir);
    for (k, v) in call.env {
        c.env(k, v);
    }
    for k in call.unset {
        c.env_remove(k);
    }
    c.stdin(if call.input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = c.spawn().and_then(|mut child| {
        if let (Some(text), Some(mut stdin)) = (call.input, child.stdin.take()) {
            // Written whole, then closed: the program reads to the end.
            stdin.write_all(text.as_bytes())?;
        }
        child.wait_with_output()
    });
    match child {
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
