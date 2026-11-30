//! The tests (see tests.mitra): `cargo test` for Rust unit tests.

use crate::tools::run::{run, scratch, tail};
use crate::vocabulary::{Capability, Diagnostics, Folder, Language, Root, TestReport};
use mitra::Observe;
use std::path::PathBuf;

// mitra: implements TestKit
#[derive(Clone, Debug, PartialEq, Eq, Observe)]
pub struct TestKit {
    pub language: Language,
    pub capabilities: Vec<Capability>,
}

/// A run's whole output, kept for `mitra explain --report`, so Mitra
/// judges the very run the factory counted.
pub struct Output {
    pub report: TestReport,
    pub file: PathBuf,
}

impl TestKit {
    // mitra: implements TestKit::run
    pub fn run(&self, f: &Folder, build: &Root) -> Output {
        let dir = f.0.join(&build.0);
        let file = scratch("tests");
        if !dir.join("Cargo.toml").exists() {
            let _ = std::fs::write(&file, "");
            return Output { report: TestReport { run: 0, failed: 1, said: Diagnostics("there is no Cargo.toml to build".into()) }, file };
        }
        // Only Rust unit tests for now: one `cargo test` runs them all.
        let r = run(&dir, "cargo", &["test", "--no-fail-fast", "--", "--show-output"]);
        let _ = std::fs::write(&file, &r.out);
        Output { report: TestKit::read(r.ok, &r.out, &r.err), file }
    }

    /// What a build leaves that is not code: for Rust, `target/`.
    pub fn output(&self) -> Vec<&'static str> {
        match self.language {
            Language::Rust => vec!["target/"],
        }
    }

    /// Whether a file is one of the build's sources, by its path from the
    /// build's root: what a build from scratch clears. For Rust, the
    /// manifest, the lock, the build script and the source folders; the
    /// README, the ignore rules, the CI and the rest are kept.
    pub fn is_source(&self, path: &str) -> bool {
        match self.language {
            Language::Rust => {
                ["Cargo.toml", "Cargo.lock", "build.rs"].contains(&path)
                    || ["src/", "tests/", "benches/", "examples/"].iter().any(|d| path.starts_with(d))
            }
        }
    }

    /// The counts of `cargo test`'s output. A build that fails, or a run
    /// that fails with no failing test to show for it, counts as one.
    pub fn read(ok: bool, out: &str, err: &str) -> TestReport {
        let (mut run, mut failed, mut results) = (0, 0, 0);
        for l in out.lines().filter(|l| l.starts_with("test result:")) {
            results += 1;
            let n = |word: &str| -> i64 {
                l.split(';')
                    .find(|p| p.trim_end().ends_with(word))
                    .and_then(|p| p.split_whitespace().rev().nth(1).and_then(|n| n.parse().ok()))
                    .unwrap_or(0)
            };
            run += n("passed") + n("failed");
            failed += n("failed");
        }
        if !ok && failed == 0 {
            failed = 1;
        }
        let said = if failed > 0 {
            let failures: Vec<&str> = out.lines().filter(|l| l.contains("FAILED") || l.contains("panicked")).collect();
            format!("{}\n{}", failures.join("\n"), tail(err, if results == 0 { 40 } else { 5 }))
        } else {
            String::new()
        };
        TestReport { run, failed, said: Diagnostics(said) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports TestKit::runs_all
    #[test]
    fn cargo_tests_are_counted_and_a_broken_build_fails() {
        let out = "running 2 tests\ntest a ... ok\ntest b ... FAILED\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n\nrunning 1 test\ntest result: ok. 1 passed; 0 failed; 0 ignored\n";
        let r = TestKit::read(false, out, "");
        assert_eq!((r.run, r.failed), (3, 1));
        assert!(r.said.0.contains("test b ... FAILED"));
        let r = TestKit::read(false, "", "error[E0425]: cannot find value `x`");
        assert_eq!((r.run, r.failed), (0, 1));
        assert!(r.said.0.contains("E0425"));
        let r = TestKit::read(true, "test result: ok. 4 passed; 0 failed; 0 ignored\n", "");
        assert_eq!((r.run, r.failed), (4, 0));
    }

    #[test]
    fn a_build_from_scratch_clears_only_the_sources() {
        let k = TestKit { language: Language::Rust, capabilities: vec![Capability::RustUnit] };
        assert!(k.is_source("Cargo.toml") && k.is_source("src/lib.rs") && k.is_source("tests/t.rs"));
        assert!(!k.is_source("README.md") && !k.is_source(".gitignore") && !k.is_source(".github/workflows/ci.yml"));
    }
}
