//! The factory rebuilt from its own model, for the evaluation `Rebuilds`
//! of src/rebuilds.mitra: each folder of rebuilds/ holds a run's output
//! branch (rebuild.bundle) and its report.json. This test replays each
//! branch in a fresh folder, reads what came before the request, then
//! checks the tip again with the factory's own build (cargo test, fmt,
//! clippy) and Mitra. `mitra explain` takes the entries it prints as
//! what the system gave, and runs the evaluation's tests on them.
//!
//! `mitra` is the one built at the repository's root (`cargo build
//! --release -p mitra-cli`), or the one FACTORY_MITRA names.

mod toy;

use mitra_factory::build::{checks, Cargo};
use mitra_factory::git::{is_model_file, model, tree};
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::scratch;
use mitra_factory::vocabulary as v;
use mitra_factory::world::{Build, Mitra};
use std::path::Path;
use toy::{git, mitra};

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
enum Stop {
    Done,
    OutOfBudget,
    Stalled,
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
enum Failure {
    Harness,
    Environment,
    Git,
    ModelRefused,
}

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Spent {
    tokens: i64,
    seconds: i64,
}

// mitra: implements Rebuilds
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Rebuilds {
    name: String,
    seed_code: i64,
    asked_code: i64,
    stop: Stop,
    cycles: i64,
    spent: Spent,
    run: i64,
    failed: i64,
    lint: i64,
    contradicted: i64,
    unmeasured: i64,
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

/// A file that is code: not the model, and not a README or git's own.
fn is_code(path: &str) -> bool {
    !is_model_file(path) && !path.ends_with(".md") && !path.ends_with(".gitignore")
}

fn lines(s: &str) -> Vec<String> {
    s.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect()
}

/// One rebuild: its branch replayed, its report read, its tip checked.
fn rebuilt(d: &Path) -> Rebuilds {
    let bundle = std::fs::canonicalize(d.join("rebuild.bundle")).unwrap();
    let bundle = bundle.to_string_lossy();
    let dir = scratch("rebuild");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "--quiet", "-b", "replay"]);
    let head = git(&dir, &["bundle", "list-heads", &bundle]);
    let reference = head.split_whitespace().nth(1).unwrap_or_else(|| panic!("{}: the bundle names no branch", d.display())).to_string();
    git(&dir, &["fetch", "--quiet", &bundle, &reference]);
    git(&dir, &["checkout", "--quiet", "-B", "replay", "FETCH_HEAD"]);

    let request = lines(&git(&dir, &["log", "--format=%H %s"]))
        .into_iter()
        .find_map(|l| l.split_once(' ').filter(|(_, s)| *s == "factory: the request").map(|(h, _)| h.to_string()))
        .unwrap_or_else(|| panic!("{}: no commit `factory: the request`", d.display()));
    let seed = format!("{request}^");
    let seed_code = lines(&git(&dir, &["ls-tree", "-r", "--name-only", &seed])).iter().filter(|p| is_code(p)).count() as i64;
    let asked_code = lines(&git(&dir, &["diff-tree", "--no-commit-id", "--name-only", "-r", &request])).iter().filter(|p| is_code(p)).count() as i64;

    let text = std::fs::read_to_string(d.join("report.json")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&text).unwrap();
    let int = |path: &[&str]| path.iter().try_fold(&r, |v, k| v.get(k)).and_then(serde_json::Value::as_i64).unwrap_or_else(|| panic!("{}: no {path:?}", d.display()));

    let f = v::Folder { path: dir.clone(), repository: String::new(), model_root: String::new(), build_root: String::new() };
    let t = tree(&f);
    let tests = Cargo { checks: checks() }.run(&f, &t);
    let tally = MitraCli { program: mitra() }.explain(&f, &model(&f, "src/factory.mitra"), &t, &tests);
    for l in tally.said.0.iter().filter(|l| l.starts_with("contradicted") || mitra_factory::mitra::UNMEASURED.iter().any(|u| l.starts_with(u))) {
        println!("{}: {l}", d.display());
    }
    for l in &tests.said.0 {
        println!("{}: {l}", d.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
    Rebuilds {
        name: d.file_name().unwrap().to_string_lossy().into_owned(),
        seed_code,
        asked_code,
        stop: stop(r["stop"].as_str().unwrap()),
        cycles: int(&["cycles"]),
        spent: Spent { tokens: int(&["spent", "tokens"]), seconds: int(&["spent", "seconds"]) },
        run: tests.run,
        failed: tests.failed,
        lint: tests.lint,
        contradicted: tally.contradicted,
        unmeasured: tally.unmeasured,
    }
}

/// Every rebuild of the folder, in name order.
// mitra: implements Rebuilds::from
fn run_rebuilds(place: &str) -> Vec<Rebuilds> {
    let mut dirs: Vec<_> = std::fs::read_dir(place).unwrap().flatten().map(|e| e.path()).filter(|p| p.join("rebuild.bundle").exists()).collect();
    dirs.sort();
    dirs.iter().map(|d| rebuilt(d)).collect()
}

#[test]
fn rebuilds_read() {
    assert!(Path::new("rebuilds").is_dir(), "the tests run from the crate's folder");
    let all = run_rebuilds("rebuilds");
    assert!(!all.is_empty(), "no rebuild in rebuilds/");
    for r in &all {
        println!("{r:?}");
    }
    mitra::row("run_rebuilds", &mitra::Inputs::inputs(&("rebuilds",)), &all);
}
