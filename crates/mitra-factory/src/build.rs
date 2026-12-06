//! The build (see world.mitra): `cargo test` in the build's folder.

use crate::run::{run, tail};
use crate::vocabulary::{Folder, Log, Model, Tests, Tree};

/// The build through cargo: `cargo test`, then the static checks, each a
/// shell command run in the build's folder (settings: by default the
/// format and clippy with every warning denied, the compiler's among
/// them).
#[derive(Clone, Debug)]
pub struct Cargo {
    pub checks: Vec<String>,
}

/// The static checks when the settings give none.
pub fn checks() -> Vec<String> {
    vec!["cargo fmt --check".into(), "cargo clippy --all-targets --quiet -- -D warnings".into()]
}

impl crate::world::Build for Cargo {
    /// The build and every test, in the work folder, then the static
    /// checks: each that fails counts one in `lint`. No Cargo.toml: no
    /// build, one failure.
    fn run(&self, f: &Folder, _t: &Tree) -> Tests {
        let dir = f.path.join(&f.build_root);
        if !dir.join("Cargo.toml").exists() {
            return Tests { failed: 1, said: Log::of("there is no Cargo.toml to build"), ..Tests::default() };
        }
        // One stream, in the order cargo wrote it: `mitra explain --report`
        // reads each `Running` header (stderr) before its tests' results
        // (stdout). Kept apart, every header came after every result, and
        // Mitra could not tell whose tests they were (R009, found by the
        // first run in the cloud, 2026-12-05).
        let r = run(&dir, "sh", &["-c", "exec cargo test --no-fail-fast -- --show-output 2>&1"]);
        let mut t = read(r.ok, &r.out, &r.out);
        t.output = r.out;
        for c in &self.checks {
            let r = run(&dir, "sh", &["-c", &format!("{c} 2>&1")]);
            if !r.ok {
                t.lint += 1;
                t.said.0.push(format!("`{c}` failed:\n{}", tail(&r.out, 40)));
            }
        }
        t
    }
}

/// Lines of the model and the code, blank lines and `//` comments aside.
pub fn size(m: &Model, t: &Tree) -> i64 {
    m.files
        .values()
        .chain(t.files.values())
        .map(|bytes| String::from_utf8_lossy(bytes).lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//")).count() as i64)
        .sum()
}

/// The counts of `cargo test`'s output. A build that fails, or a run that
/// fails with no failing test to show for it, counts as one failure.
pub fn read(ok: bool, out: &str, err: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for l in out.lines().filter(|l| l.starts_with("test result:")) {
        let n = |word: &str| -> i64 {
            l.split(';').find(|p| p.trim_end().ends_with(word)).and_then(|p| p.split_whitespace().rev().nth(1).and_then(|n| n.parse().ok())).unwrap_or(0)
        };
        run += n("passed") + n("failed");
        failed += n("failed");
    }
    if !ok && failed == 0 {
        failed = 1;
    }
    let said = if failed > 0 {
        let failures: Vec<&str> = out.lines().filter(|l| l.contains("FAILED") || l.contains("panicked")).collect();
        Log(vec![failures.join("\n"), tail(err, 30)])
    } else {
        Log::default()
    };
    Tests { run, failed, said, ..Tests::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports Build::tested
    #[test]
    fn a_failed_check_counts_as_lint() {
        let dir = crate::run::scratch("lint");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"lint\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "#[test]\nfn one() {}\n").unwrap();
        let f = Folder { path: dir.clone(), repository: String::new(), model_root: String::new(), build_root: String::new() };
        let b = Cargo { checks: vec!["true".into(), "echo too long; false".into()] };
        let t = crate::world::Build::run(&b, &f, &Tree::default());
        assert_eq!((t.run, t.failed, t.lint), (1, 0, 1));
        assert!(t.said.text().contains("`echo too long; false` failed:\ntoo long"), "{}", t.said.text());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // mitra: supports Build::tested
    #[test]
    fn tests_are_counted_and_a_broken_build_fails() {
        let out = "running 2 tests\ntest a ... ok\ntest b ... FAILED\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n\nrunning 1 test\ntest result: ok. 1 passed; 0 failed; 0 ignored\n";
        let t = read(false, out, "");
        assert_eq!((t.run, t.failed), (3, 1));
        assert!(t.said.text().contains("test b ... FAILED"));
        let t = read(false, "", "error[E0425]: cannot find value `x`");
        assert_eq!((t.run, t.failed), (0, 1));
        assert!(t.said.text().contains("E0425"));
        assert_eq!(read(true, "test result: ok. 4 passed; 0 failed; 0 ignored\n", "").failed, 0);
    }

    #[test]
    fn size_counts_lines_of_model_and_code() {
        let m = Model { files: [("m.mitra".to_string(), b"// c\nsubject A {\n\n}\n".to_vec())].into(), entry: "m.mitra".into() };
        let t = Tree { files: [("src/lib.rs".to_string(), b"pub fn f() {}\n".to_vec())].into() };
        assert_eq!(size(&m, &t), 3);
    }
}
