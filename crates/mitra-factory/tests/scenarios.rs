//! End to end, with the script harness: each test makes a repository of
//! its own (real git, in the temporary folder) holding the toy model
//! `toys/counter`, and runs the real git, cargo and mitra on it. Only the
//! sessions are scripted.
//!
//! `mitra` is the one built at the repository's root (`cargo build
//! --release -p mitra-cli`), or the one FACTORY_MITRA names.

mod toy;

use mitra_factory::build::{checks, Cargo};
use mitra_factory::coder::{Harness, HarnessCoder, Said, Script};
use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::git::GitCli;
use mitra_factory::machine::Host;
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::{run, scratch};
use mitra_factory::vocabulary::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use toy::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=test", "-c", "user.email=test@localhost"];
    all.extend(args);
    let r = run(dir, "git", &all);
    assert!(r.ok, "git {args:?}: {}", r.err);
    r.out.trim().to_string()
}

fn put(dir: &Path, p: &str, text: &str) {
    let path = dir.join(p);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A repository with a README and nothing built: where the factory starts.
fn origin() -> (PathBuf, Revision) {
    let dir = scratch("origin");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "--quiet", "-b", "main"]);
    put(&dir, "README.md", "A counter.\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "start"]);
    let at = git(&dir, &["rev-parse", "HEAD"]);
    (dir, Revision(at))
}

/// The three roles, each a script of its own.
struct Roles {
    intuition: Script,
    search: Script,
    compress: Script,
}

fn roles() -> Roles {
    Roles { intuition: Script::new(), search: Script::new(), compress: Script::new() }
}

/// The real tools, as the settings make them.
fn real(folder: Folder, agents: Agents, budget: Budget) -> Factory {
    Factory {
        folder,
        agents,
        budget,
        git: Box::new(GitCli),
        mitra: Box::new(MitraCli { program: mitra() }),
        build: Box::new(Cargo { checks: checks() }),
        machine: Box::new(Host { mitra: mitra(), checks: checks() }),
    }
}

fn factory(repo: &Path, r: &Roles, budget: Budget) -> Factory {
    let agent = |s: &Script| Agent { coder: Rc::new(HarnessCoder { harness: Harness::Script(s.clone()) }), prompt: Prompt("You are careful.".into()) };
    real(
        Folder { path: scratch("work"), repository: repo.to_string_lossy().into_owned(), model_root: String::new(), build_root: String::new() },
        Agents { intuition: agent(&r.intuition), search: agent(&r.search), compress: agent(&r.compress) },
        budget,
    )
}

fn budget(cycles: i64, stall: i64) -> Budget {
    Budget { cycles, tokens: 1_000_000, seconds: 3600, stall }
}

fn request(m: Model, at: &Revision) -> Request {
    Request { model: m, ask: Prompt("Build it in Rust.".into()), at: at.clone(), output: Location("factory/counter".into()) }
}

fn said(text: &str) -> Result<Said, Log> {
    Ok(Said { text: text.into(), tokens: 100 })
}

fn build_counter(r: &Roles) {
    r.search.then(|dir, _| {
        put(dir, "Cargo.toml", CARGO);
        put(dir, "src/lib.rs", &lib());
        said("SUMMARY: the counter, tied and tested")
    });
}

#[test]
fn a_run_is_done_on_a_clean_tested_build_with_no_review() {
    let (repo, at) = origin();
    let r = roles();
    r.intuition.then(|_, _| said("Nothing is built.\nSUMMARY: read the model\nVERDICT: go on\nFOCUS: build the counter"));
    build_counter(&r);
    r.intuition.then(|_, _| said("SUMMARY: the counter is built and tested\nVERDICT: done\nFOCUS: none"));
    let d = factory(&repo, &r, budget(5, 2)).run(&request(counter(), &at)).unwrap_or_else(|r| panic!("no branch: {:?}\n{}", r.stop, r.log.text()));
    let rep = &d.report;
    assert_eq!(rep.stop, Stop::Done, "{}", rep.log.text());
    assert_eq!((rep.tests.run, rep.tests.failed, rep.tests.lint), (2, 0, 0), "{}", rep.tests.said.text());
    assert_eq!((rep.tally.contradicted, rep.tally.unmeasured), (0, 0), "{:?}", rep.tally);
    // Nobody reviewed anything: what Mitra asks to review is advice.
    assert!(rep.tally.assumed + rep.tally.unsupported > 0, "{:?}", rep.tally);
    assert!(rep.tally.said.text().contains("ask[X012]"), "every ask, from `mitra asks`");
    assert_eq!(rep.cycles, 2);
    assert!(rep.lost.is_empty());
    assert!(r.search.briefs()[0].0.contains("build the counter"), "Search works on Intuition's focus");
    assert!(r.search.briefs()[0].0.contains("what blocks done, what is advice"), "the asks guide");
    // One line per session, and each session that changed something is a commit.
    assert_eq!(rep.log.0.len(), 4, "{}", rep.log.text());
    let commits = git(&repo, &["log", "--oneline", "factory/counter"]);
    assert_eq!(commits.lines().count(), 3, "start, request, search:\n{commits}");
    assert_eq!(d.branch.from.0.len(), 40, "from, as a full hash");
}

#[test]
fn a_done_said_on_unformatted_code_goes_on() {
    let (repo, at) = origin();
    let r = roles();
    r.intuition.then(|_, _| said("SUMMARY: looks fine\nVERDICT: done\nFOCUS: nothing"));
    r.search.then(|dir, _| {
        put(dir, "Cargo.toml", CARGO);
        put(dir, "src/lib.rs", &unformatted());
        said("SUMMARY: the counter, not formatted")
    });
    r.intuition.then(|_, _| said("SUMMARY: still fine\nVERDICT: done\nFOCUS: nothing"));
    let d = factory(&repo, &r, budget(2, 5)).run(&request(counter(), &at)).unwrap();
    assert_eq!(d.report.stop, Stop::OutOfBudget, "{}", d.report.log.text());
    assert!(d.report.log.text().contains("says done"));
    assert_eq!((d.report.tests.failed, d.report.tests.lint), (0, 1), "{}", d.report.tests.said.text());
    assert!(d.report.tests.said.text().contains("cargo fmt --check"));
}

#[test]
fn cycles_that_change_nothing_stall_the_run() {
    let (repo, at) = origin();
    let d = factory(&repo, &roles(), budget(10, 1)).run(&request(counter(), &at)).unwrap();
    assert_eq!(d.report.stop, Stop::Stalled);
    // Only a cycle that started is counted (Factory::cycle::counted).
    assert_eq!(d.report.cycles, 1);
    assert_eq!(d.report.log.0.len(), 3, "one line per session of the first cycle: {}", d.report.log.text());
}

#[test]
fn a_harness_that_fails_stops_the_run_as_its_failure() {
    let (repo, at) = origin();
    let r = roles();
    r.intuition.then(|_, _| Err(Log::of("cannot reach the model")));
    r.intuition.then(|_, _| Err(Log::of("still cannot reach it")));
    let d = factory(&repo, &r, budget(5, 2)).run(&request(counter(), &at)).unwrap();
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert!(d.report.log.text().contains("cannot reach the model"));
    assert!(d.report.log.text().contains("still cannot reach it"));
}

#[test]
fn a_harness_that_fails_once_is_tried_again() {
    let (repo, at) = origin();
    let r = roles();
    r.intuition.then(|_, _| Err(Log::of("Your computer went to sleep mid-response")));
    let d = factory(&repo, &r, budget(1, 5)).run(&request(counter(), &at)).unwrap();
    assert_eq!(d.report.stop, Stop::OutOfBudget, "{}", d.report.log.text());
    assert!(d.report.log.text().contains("went to sleep"));
    assert_eq!(d.report.cycles, 1);
}

#[test]
fn a_model_mitra_refuses_builds_nothing() {
    let (repo, at) = origin();
    let broken = Model { files: [("model.mitra".to_string(), b"subject {".to_vec())].into(), entry: "model.mitra".into() };
    let f = factory(&repo, &roles(), budget(5, 2));
    let rep = f.run(&request(broken, &at)).expect_err("no branch");
    assert_eq!(rep.stop, Stop::Failed(Failure::ModelRefused));
    assert!(!f.folder.path.exists(), "nothing was cloned");
}

#[test]
fn the_report_lists_a_promise_a_session_reworded() {
    let (repo, at) = origin();
    let r = roles();
    r.search.then(|dir, _| {
        let m = std::fs::read_to_string(dir.join("model.mitra")).unwrap();
        put(dir, "model.mitra", &m.replace("claim zero: c.count == 0;", "claim zero: c.count <= 0;"));
        said("SUMMARY: loosened reset")
    });
    let d = factory(&repo, &r, budget(1, 5)).run(&request(counter(), &at)).unwrap();
    assert_eq!(d.report.lost, vec![Promise("claim zero: c.count == 0".into())]);
    assert!(d.report.change.0.contains("c.count <= 0"));
}

/// Real Claude Code on the counter: costs money and time, run by hand
/// (`cargo test -p mitra-factory -- --ignored --nocapture`).
#[test]
#[ignore]
fn claude_code_builds_the_counter() {
    let (repo, at) = origin();
    let claude = || Agent {
        coder: Rc::new(HarnessCoder { harness: Harness::Claude { program: "claude".into(), model: std::env::var("FACTORY_CLAUDE_MODEL").ok() } }),
        prompt: Prompt("You are careful and brief.".into()),
    };
    let f = real(
        Folder { path: scratch("work"), repository: repo.to_string_lossy().into_owned(), model_root: String::new(), build_root: String::new() },
        Agents { intuition: claude(), search: claude(), compress: claude() },
        Budget { cycles: 4, tokens: 2_000_000, seconds: 3600, stall: 2 },
    );
    let d = f.run(&request(counter(), &at)).unwrap_or_else(|r| panic!("no branch: {:?}\n{}", r.stop, r.log.text()));
    println!("{:?}, {} cycles, {:?}\n{}", d.report.stop, d.report.cycles, d.report.spent, d.report.log.text());
    assert_eq!(d.report.stop, Stop::Done);
}
