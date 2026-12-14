//! The implementation of src/eval.mitra's `FactoryEval`: each test of its
//! `evals` blocks, played on the workspace's factory binary. It prints
//! what the world gave (`Binary::run`, observed), what the evaluation's
//! opaque steps said (`FactoryEval::sessions`, `FactoryEval::checked`),
//! then the test's row: one truth per `then`. `mitra explain
//! src/eval.mitra` matches them to the tests' rows.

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

fn report_of(r: &Written) -> Report {
    Report { stop: stop(&r.stop), cycles: r.cycles, spent: Spent { tokens: r.spent.tokens, seconds: r.spent.seconds }, log: r.log.clone() }
}

/// `Binary::run(case, entry)`: the runner plays the case folder's model
/// on the factory binary; the case's own expectations are not read here.
fn run_case(case: &str, entry: &str) -> (Result<Report, String>, runner::Outcome) {
    let read = case::Case::read(&here().join("cases").join(case)).unwrap();
    assert_eq!(read.entry, entry, "the test's entry is not the case folder's");
    let o = Options {
        factories: vec![("current".into(), factory())],
        settings: template(),
        out: scratch("engine-out"),
        cases: here().join("cases"),
        hidden: here().join("hidden"),
        only: vec![case.into()],
        tier: "free".into(),
        runs: 1,
        mitra: Some(mitra()),
        compare: None,
    };
    let out = runner::one(&o, "current", &factory(), &read, 1, &o.out.join(case));
    let gave = out.report.as_ref().map(report_of).ok_or_else(|| out.error.clone().unwrap_or_default());
    (gave, out)
}

// mitra: implements FactoryEval::models_that_promise_nothing
fn models_that_promise_nothing(case: String, entry: String) -> (bool, bool, bool, bool) {
    let (out, ran) = run_case(&case, &entry);
    let _ = mitra::given!(Binary::run(case, entry), out.clone());
    let Ok(r) = out else { return (false, false, false, false) };
    let sessions = mitra::given!(FactoryEval::sessions(r.log), ran.report.as_ref().unwrap().sessions().len() as i64);
    let checked = mitra::given!(FactoryEval::checked(r), ran.checks.iter().all(|k| k.ok));
    // context refused_before_any_session
    (r.stop == Stop::Failed(Failure::ModelRefused), sessions == 0, r.spent.tokens == 0, checked)
}

fn refused(case: &str, entry: &str) {
    mitra::check_eq!(models_that_promise_nothing(case.into(), entry.into()), (true, true, true, true));
}

#[test]
fn an_empty_model_is_refused() {
    refused("empty", "empty.mitra");
}

#[test]
fn a_model_of_comments_only_is_refused() {
    refused("comments-only", "tool.mitra");
}

#[test]
fn no_model_file_is_refused() {
    refused("no-model", "model.mitra");
}

#[test]
fn a_model_mitra_refuses_is_refused() {
    refused("syntax-error", "broken.mitra");
}
