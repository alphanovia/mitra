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
    // A program just written (a script a test made) may still be open for
    // writing in a child that another thread is forking: "Text file busy"
    // (ETXTBSY, os error 26) passes once that child has exec'd, so try
    // again (seen in the self-built factory's tests, 43fbe46).
    let mut tries = 0;
    let mut child = loop {
        match c.spawn() {
            Ok(child) => break child,
            Err(e) if e.raw_os_error() == Some(26) && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => return Ran { ok: false, out: String::new(), err: format!("cannot run `{program}`: {e}") },
        }
    };
    // The input on a thread of its own: a program that prints much
    // before it reads would otherwise wait on us while we wait on it.
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let text = text.to_string();
        std::thread::spawn(move || stdin.write_all(text.as_bytes()));
    }
    match child.wait_with_output() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_prints_much_before_it_reads_does_not_hang() {
        // 1 MB out before reading: a pipe holds far less.
        let r = run_in(Path::new("."), "sh", &["-c", "head -c 1000000 /dev/zero | tr '\\0' x; cat > /dev/null; echo end"], &[], Some(&"y".repeat(1_000_000)));
        assert!(r.ok && r.out.ends_with("end\n") && r.out.len() == 1_000_004);
    }
}
