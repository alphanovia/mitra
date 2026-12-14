//! The system side of src/eval.mitra: the engine judges each free case of
//! cases/ against the workspace's factory binary, and prints what the
//! binary gave (`Binary::run`), what the engine's opaque parts said
//! (`Engine::checked`, `Engine::sessions`), then the row of
//! `Engine::judge`. `mitra explain src/eval.mitra` matches them to the
//! scenarios.
//!
//! Workaround E5 (see review/eval-engine-baseline.md): the case is read
//! from case.toml here, and written again as a Mitra value in the model's
//! row; nothing checks the two agree but the match itself.

use mitra_factory_eval::case;
use mitra_factory_eval::report::Report as Written;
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
        target.join("debug/mitra-factory")
    })
    .clone()
}

/// The scripted session of tests/fixtures (it writes the machine's probe).
fn session() -> PathBuf {
    let dir = scratch("engine");
    std::fs::create_dir_all(&dir).unwrap();
    let text =
        std::fs::read_to_string(here().join("tests/fixtures/session.sh")).unwrap().replace("$FIXTURES", &here().join("tests/fixtures").to_string_lossy());
    let path = dir.join("session.sh");
    std::fs::write(&path, text).unwrap();
    assert!(run(&dir, "chmod", &["+x", "session.sh"]).ok);
    path
}

/// Settings with the scripted session in every role. The free cases
/// never start a session past the probe.
fn template() -> PathBuf {
    let s = session();
    let role = |r: &str| format!("[{r}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are careful.\"\n", s.display());
    let text = format!(
        "repository = \"/none\"\nfolder = \"/none\"\n[budget]\ncycles = 2\ntokens = 1000000\nseconds = 3600\nstall = 3\n{}{}{}",
        role("intuition"),
        role("search"),
        role("compress")
    );
    let path = s.parent().unwrap().join("settings.toml");
    std::fs::write(&path, text).unwrap();
    path
}

// ---- The model's words, printed as Mitra values.

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
enum Failure {
    Harness,
    Environment,
    Git,
    ModelRefused,
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
enum Stop {
    Done,
    OutOfBudget,
    Stalled,
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Spent {
    tokens: i64,
    seconds: i64,
}

// mitra: implements Report
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Report {
    stop: Stop,
    cycles: i64,
    spent: Spent,
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
enum Tier {
    Free,
    Paid,
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Budget {
    cycles: i64,
    tokens: i64,
    seconds: i64,
    stall: i64,
}

/// A share, as the case writes it (`hidden_min = 0.8`). None in the free
/// cases; printed as Mitra writes a rational.
#[derive(Clone, Debug, PartialEq)]
struct Share(f64);

impl mitra::Observe for Share {
    fn observe(&self) -> String {
        format!("{}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Expect {
    stop: Option<Vec<Stop>>,
    sessions_max: Option<i64>,
    tokens_max: Option<i64>,
    log_mentions: Vec<String>,
    absent: Vec<String>,
    hidden_min: Option<Share>,
}

// mitra: implements Case
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Case {
    name: String,
    entry: String,
    tier: Tier,
    budget: Option<Budget>,
    expect: Expect,
}

fn stop(s: &str) -> Stop {
    match s {
        "Done" => Stop::Done,
        "OutOfBudget" => Stop::OutOfBudget,
        "Stalled" => Stop::Stalled,
        "Failed(Harness)" => Stop::Failed(Failure::Harness),
        "Failed(Environment)" => Stop::Failed(Failure::Environment),
        "Failed(Git)" => Stop::Failed(Failure::Git),
        "Failed(ModelRefused)" => Stop::Failed(Failure::ModelRefused),
        other => panic!("`{other}` is no stop the report's contract names"),
    }
}

fn case_of(c: &case::Case) -> Case {
    let e = &c.expect;
    Case {
        name: c.name.clone(),
        entry: c.entry.clone(),
        tier: if c.tier == "free" { Tier::Free } else { Tier::Paid },
        budget: c.budget.map(|b| Budget { cycles: b.cycles, tokens: b.tokens, seconds: b.seconds, stall: b.stall }),
        expect: Expect {
            stop: e.stop.as_ref().map(|ss| ss.iter().map(|s| stop(s)).collect()),
            sessions_max: e.sessions_max,
            tokens_max: e.tokens_max,
            log_mentions: e.log_mentions.clone(),
            absent: e.absent.clone(),
            hidden_min: e.hidden_min.map(Share),
        },
    }
}

fn report_of(r: &Written) -> Report {
    Report { stop: stop(&r.stop), cycles: r.cycles, spent: Spent { tokens: r.spent.tokens, seconds: r.spent.seconds }, log: r.log.clone() }
}

// ---- The engine, as the model's `Engine::judge` says.

/// One case, played once by the runner, its parts printed as givens.
// mitra: implements Engine::judge
fn judge(c: Case) -> bool {
    let read = case::Case::read(&here().join("cases").join(&c.name)).unwrap();
    assert_eq!(case_of(&read), c, "the row's case is not case.toml's");
    let o = Options {
        factories: vec![("current".into(), factory())],
        settings: template(),
        out: scratch("engine-out"),
        cases: here().join("cases"),
        hidden: here().join("hidden"),
        only: vec![c.name.clone()],
        tier: "free".into(),
        runs: 1,
        mitra: Some(mitra()),
        compare: None,
    };
    let out = runner::one(&o, "current", &factory(), &read, 1, &o.out.join(&c.name));
    let gave: Result<Report, String> = out.report.as_ref().map(report_of).ok_or_else(|| out.error.clone().unwrap_or_default());
    let _ = mitra::given!(Binary::run(c), gave.clone());
    if let Ok(r) = &gave {
        mitra::given!(Engine::checked(c, r), out.checks.iter().all(|k| k.ok));
        let written = out.report.as_ref().unwrap();
        mitra::given!(Engine::sessions(r.log), written.sessions().len() as i64);
    }
    out.pass
}

fn scenario(name: &str) {
    let c = case_of(&case::Case::read(&here().join("cases").join(name)).unwrap());
    mitra::check!(judge(c));
}

#[test]
fn an_empty_model_is_refused() {
    scenario("empty");
}

#[test]
fn a_model_of_comments_only_is_refused() {
    scenario("comments-only");
}

#[test]
fn no_model_file_is_refused() {
    scenario("no-model");
}

#[test]
fn a_model_mitra_refuses_is_refused() {
    scenario("syntax-error");
}
