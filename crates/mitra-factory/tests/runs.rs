//! The factory's own runs (runs/, a folder a run, each with the
//! report.json the run wrote), read for the evaluation `Runs` of
//! src/runs.mitra: `mitra explain` takes the entries this test prints as
//! what the system read, and runs the evaluation's tests on them.

use std::path::Path;

/// How a run stopped, as the report writes it.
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

// mitra: implements Line
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Line {
    cycle: i64,
    spent: Spent,
}

// mitra: implements Runs
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Runs {
    name: String,
    stop: Stop,
    cycles: i64,
    spent: Spent,
    run: i64,
    failed: i64,
    lint: Option<i64>,
    contradicted: i64,
    unmeasured: Option<i64>,
    sessions: Vec<Line>,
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

/// `cycle N Role: T tokens, S s; …`: the cycle and the cost.
fn line(l: &str) -> Option<Line> {
    let rest = l.strip_prefix("cycle ")?;
    let (cycle, rest) = rest.split_once(' ')?;
    let (_, rest) = rest.split_once(": ")?;
    let (tokens, rest) = rest.split_once(" tokens, ")?;
    let (seconds, _) = rest.split_once(" s")?;
    Some(Line { cycle: cycle.parse().ok()?, spent: Spent { tokens: tokens.trim().parse().ok()?, seconds: seconds.trim().parse().ok()? } })
}

fn int(v: &serde_json::Value, path: &[&str]) -> Option<i64> {
    path.iter().try_fold(v, |v, k| v.get(k)).and_then(serde_json::Value::as_i64)
}

/// The runs of a folder: each folder in it holding a report.json, in
/// name order. A field the report has not is `None` where the entry
/// says it may be missing, and a failure of the test elsewhere.
// mitra: implements Runs::from
fn read(place: &str) -> Vec<Runs> {
    let mut dirs: Vec<_> = std::fs::read_dir(place).unwrap().flatten().map(|e| e.path()).filter(|p| p.join("report.json").exists()).collect();
    dirs.sort();
    dirs.iter()
        .map(|d| {
            let text = std::fs::read_to_string(d.join("report.json")).unwrap();
            let r: serde_json::Value = serde_json::from_str(&text).unwrap();
            let need = |path: &[&str]| int(&r, path).unwrap_or_else(|| panic!("{}: no {path:?}", d.display()));
            Runs {
                name: d.file_name().unwrap().to_string_lossy().into_owned(),
                stop: stop(r["stop"].as_str().unwrap()),
                cycles: need(&["cycles"]),
                spent: Spent { tokens: need(&["spent", "tokens"]), seconds: need(&["spent", "seconds"]) },
                run: need(&["tests", "run"]),
                failed: need(&["tests", "failed"]),
                lint: int(&r, &["tests", "lint"]),
                contradicted: need(&["tally", "contradicted"]),
                unmeasured: int(&r, &["tally", "unmeasured"]),
                sessions: r["log"].as_array().unwrap().iter().filter_map(|l| l.as_str().and_then(line)).collect(),
            }
        })
        .collect()
}

#[test]
fn runs_read() {
    assert!(Path::new("runs").is_dir(), "the tests run from the crate's folder");
    let runs = read("runs");
    assert!(!runs.is_empty(), "no run in runs/");
    mitra::check_eq!(read("runs"), runs);
}
