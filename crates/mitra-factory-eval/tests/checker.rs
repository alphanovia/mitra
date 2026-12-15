//! The checker, validated on real runs of the factory binary: a scripted
//! `command` harness builds a counter; the checker must pass the report,
//! then catch each field doctored. And the free cases meet their
//! expectations.
//!
//! The factory is the workspace's `mitra-factory`, built here; `mitra` is
//! the one built at the repository's root (`cargo build --release -p
//! mitra-cli`), or the one FACTORY_MITRA names.

use mitra_factory_eval::case::Case;
use mitra_factory_eval::check::{self, Check};
use mitra_factory_eval::report::{Report, Stop};
use mitra_factory_eval::runner::{self, Options};
use mitra_factory_eval::{run, scratch};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn here() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn mitra() -> String {
    let p = std::env::var("FACTORY_MITRA").map(PathBuf::from).unwrap_or_else(|_| here().join("../../target/release/mitra"));
    assert!(p.exists(), "no mitra at {}: build it with `cargo build --release -p mitra-cli` at the repository's root", p.display());
    p.to_string_lossy().into_owned()
}

/// The factory binary, built once.
fn factory() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let r = run(here(), "cargo", &["build", "-q", "-p", "mitra-factory", "--bin", "mitra-factory"]);
        assert!(r.ok, "cannot build mitra-factory: {}", r.err);
        let target = std::env::var("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|_| here().join("../../target"));
        let bin = target.join("debug/mitra-factory");
        assert!(bin.exists(), "no {}", bin.display());
        bin
    })
    .clone()
}

/// The scripted session, with the fixtures' folder written in.
fn session() -> PathBuf {
    let dir = scratch("script");
    std::fs::create_dir_all(&dir).unwrap();
    let text =
        std::fs::read_to_string(here().join("tests/fixtures/session.sh")).unwrap().replace("$FIXTURES", &here().join("tests/fixtures").to_string_lossy());
    let path = dir.join("session.sh");
    std::fs::write(&path, text).unwrap();
    assert!(run(&dir, "chmod", &["+x", "session.sh"]).ok);
    path
}

/// Settings with the scripted session in every role.
fn template(cycles: i64) -> PathBuf {
    let s = session();
    let role = |r: &str| format!("[{r}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are careful.\"\n", s.display());
    let text = format!(
        "repository = \"/none\"\nfolder = \"/none\"\n[budget]\ncycles = {cycles}\ntokens = 1000000\nseconds = 3600\nstall = 3\n{}{}{}",
        role("intuition"),
        role("search"),
        role("compress")
    );
    let path = s.parent().unwrap().join("settings.toml");
    std::fs::write(&path, text).unwrap();
    path
}

fn options(cases: &Path, out: &Path, cycles: i64) -> Options {
    Options {
        factories: vec![("current".into(), factory())],
        settings: template(cycles),
        out: out.to_path_buf(),
        cases: cases.to_path_buf(),
        hidden: here().join("hidden"),
        only: vec![],
        tier: "free".into(),
        runs: 1,
        mitra: Some(mitra()),
        compare: None,
    }
}

fn named<'a>(checks: &'a [Check], name: &str) -> &'a Check {
    checks.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no check {name} in {checks:#?}"))
}

#[test]
fn the_checker_passes_a_true_report_and_catches_each_doctored_field() {
    // A case of our own: the counter, two cycles, out of budget.
    let cases = scratch("cases");
    let dir = cases.join("counter");
    std::fs::create_dir_all(dir.join("model")).unwrap();
    for f in ["model.mitra", "mitra.toml"] {
        std::fs::copy(here().join("tests/fixtures/model").join(f), dir.join("model").join(f)).unwrap();
    }
    std::fs::write(dir.join("case.toml"), "about = \"the counter, scripted\"\nentry = \"model.mitra\"\n[expect]\nstop = [\"OutOfBudget\"]\nsessions_max = 6\ntokens_max = 0\nlog_mentions = [\"the counter\"]\nabsent = [\"*.ts\"]\n").unwrap();
    let out = scratch("out");
    let o = options(&cases, &out, 2);
    let c = Case::read(&dir).unwrap();
    let run_dir = out.join("current/counter/run-1");
    let r = runner::one(&o, "current", &o.factories[0].1, &c, 1, &run_dir);
    assert!(r.error.is_none(), "{:?}", r.error);
    assert!(r.pass, "{:#?}", r);
    let rep = r.report.clone().unwrap();
    assert!(rep.branch.is_some() && rep.tests.run > 0, "{rep:#?}");
    assert_eq!(rep.lost, vec!["claim keeps_limit: c.limit == self.limit".to_string()]);
    let reviews = named(&r.checks, "reviews");
    assert!(reviews.warning && reviews.said.contains("agent:search"), "{reviews:?}");
    let card = runner::scorecard(std::slice::from_ref(&r));
    assert!(card.contains("| counter | 1 | pass OutOfBudget"), "{card}");

    // Each field doctored, each caught.
    let work = run_dir.join("work");
    let settings = std::fs::read_to_string(run_dir.join("settings.toml")).unwrap();
    let mitra = mitra();
    let at = check::Run { work: &work, model_root: "model", entry: Some("model.mitra"), mitra: &mitra, budget: runner::budget_of(&settings) };
    type Doctor = Box<dyn Fn(&mut Report)>;
    let doctored: Vec<(&str, Doctor)> = vec![
        ("tests", Box::new(|r: &mut Report| r.tests.run += 1)),
        ("tally", Box::new(|r: &mut Report| r.tally.explained += 1)),
        ("stop", Box::new(|r: &mut Report| r.stop = Stop::Done)),
        ("spent", Box::new(|r: &mut Report| r.spent.tokens += 5)),
        ("change", Box::new(|r: &mut Report| r.change = String::new())),
        ("lost", Box::new(|r: &mut Report| r.lost.clear())),
        ("branch", Box::new(|r: &mut Report| r.branch.as_mut().unwrap().tip = r.branch.as_ref().unwrap().from.clone())),
        ("commits", Box::new(|r: &mut Report| r.log.retain(|l| !l.starts_with("cycle 1 Search")))),
    ];
    for (name, doctor) in doctored {
        let mut bad = rep.clone();
        doctor(&mut bad);
        let checks = check::check(&bad, &at, &scratch("tip"));
        let c = named(&checks, name);
        assert!(!c.ok, "the doctored {name} was not caught: {checks:#?}");
    }
}

#[test]
fn the_free_cases_meet_their_expectations() {
    let cases = here().join("cases");
    if !cases.exists() {
        eprintln!("no cases/ yet: nothing to run");
        return;
    }
    let out = scratch("free");
    let o = options(&cases, &out, 2);
    let outcomes = runner::all(&o).unwrap();
    assert!(!outcomes.is_empty());
    for r in &outcomes {
        assert!(r.pass, "{} failed: {:#?}", r.case, r);
        assert_eq!(r.report.as_ref().unwrap().spent.tokens, 0, "{}", r.case);
    }
}
