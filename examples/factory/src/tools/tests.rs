//! The tests (see tests.mitra): `cargo test` for Rust unit tests.

use crate::tools::run::{run, scratch, tail};
use crate::vocabulary::{Capability, Diagnostics, Folder, Language, Root, TestName, TestReport};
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
            return Output { report: TestReport { run: 0, failed: 1, passed: vec![], said: Diagnostics("there is no Cargo.toml to build".into()) }, file };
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
        TestReport { run, failed, passed: TestKit::passed(out, err), said: Diagnostics(said) }
    }

    /// The names of the tests that passed. cargo says which binary runs
    /// on its error output (`Running tests/x.rs (…)`, `Doc-tests crate`)
    /// and the tests on its output (`running 3 tests`): the n-th of each
    /// go together. A doc test's line is left out of its name, so that
    /// moving code does not rename it.
    pub fn passed(out: &str, err: &str) -> Vec<TestName> {
        let binaries: Vec<String> = err
            .lines()
            .map(str::trim)
            .filter_map(|l| {
                if let Some(r) = l.strip_prefix("Running ") {
                    let r = r.strip_prefix("unittests ").unwrap_or(r);
                    Some(r.split(" (").next().unwrap_or(r).to_string())
                } else {
                    l.strip_prefix("Doc-tests ").map(|c| format!("doc:{c}"))
                }
            })
            .collect();
        let mut names = vec![];
        let mut block: Option<usize> = None;
        let mut blocks = 0;
        for l in out.lines() {
            if l.starts_with("running ") && (l.ends_with(" tests") || l.ends_with(" test")) {
                block = Some(blocks);
                blocks += 1;
                continue;
            }
            let Some(rest) = l.strip_prefix("test ") else { continue };
            let Some(name) = rest.strip_suffix(" ... ok") else { continue };
            let name = match name.rfind(" (line ") {
                Some(i) if name.ends_with(')') => &name[..i],
                _ => name,
            };
            let bin = block.and_then(|b| binaries.get(b).cloned()).unwrap_or_else(|| format!("#{}", block.unwrap_or(0)));
            names.push(TestName(format!("{bin}::{name}")));
        }
        names.sort();
        names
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

    // mitra: supports TestKit::runs_all
    #[test]
    fn each_test_that_passed_is_named_by_its_binary() {
        let out = "\nrunning 2 tests\ntest judge::tests::a ... ok\ntest judge::tests::b ... FAILED\n\ntest result: FAILED.\n\nrunning 1 test\ntest a ... ok\n\nrunning 1 test\ntest src/lib.rs - f (line 12) ... ok\n";
        let err = "   Compiling x v0.0.0\n     Running unittests src/lib.rs (target/debug/deps/x-1)\n     Running tests/s.rs (target/debug/deps/s-2)\n   Doc-tests x\n";
        let names: Vec<String> = TestKit::passed(out, err).into_iter().map(|n| n.0).collect();
        assert_eq!(names, vec!["doc:x::src/lib.rs - f", "src/lib.rs::judge::tests::a", "tests/s.rs::a"]);
    }

    #[test]
    fn a_build_from_scratch_clears_only_the_sources() {
        let k = TestKit { language: Language::Rust, capabilities: vec![Capability::RustUnit] };
        assert!(k.is_source("Cargo.toml") && k.is_source("src/lib.rs") && k.is_source("tests/t.rs"));
        assert!(!k.is_source("README.md") && !k.is_source(".gitignore") && !k.is_source(".github/workflows/ci.yml"));
    }
}
