//! The budget at its limits, for the evaluation `Limits` of
//! src/limits.mitra: the real factory (real git, cargo and mitra, on the
//! toy counter) run once for each case of limits.cases, with scripted
//! sessions that each cost 100 tokens and change nothing. `mitra
//! explain` takes the entries this test prints as what the system gave,
//! and runs the evaluation's tests on them.
//!
//! `mitra` is the one built at the repository's root (`cargo build
//! --release -p mitra-cli`), or the one FACTORY_MITRA names.

use mitra_factory::build::{checks, Cargo};
use mitra_factory::coder::{Harness, HarnessCoder, Said, Script};
use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::git::GitCli;
use mitra_factory::machine::Host;
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::{run, scratch};
use mitra_factory::vocabulary as v;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A budget, as the cases write it and the entries print it.
#[derive(Clone, Debug, PartialEq, mitra::Observe, mitra::Parse)]
struct Budget {
    cycles: i64,
    tokens: i64,
    seconds: i64,
    stall: i64,
}

/// One case of limits.cases.
#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct Case {
    name: String,
    budget: Budget,
}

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

#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Line {
    cycle: i64,
    spent: Spent,
}

// mitra: implements Limits
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Limits {
    case: String,
    budget: Budget,
    stop: Stop,
    cycles: i64,
    spent: Spent,
    sessions: Vec<Line>,
}

fn mitra() -> String {
    let p = std::env::var("FACTORY_MITRA").map(PathBuf::from).unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/mitra"));
    assert!(p.exists(), "no mitra at {}: build it with `cargo build --release -p mitra-cli` at the repository's root", p.display());
    p.to_string_lossy().into_owned()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=test", "-c", "user.email=test@localhost"];
    all.extend(args);
    let r = run(dir, "git", &all);
    assert!(r.ok, "git {args:?}: {}", r.err);
    r.out.trim().to_string()
}

/// A repository with a README and nothing built: where the factory starts.
fn origin() -> (PathBuf, v::Revision) {
    let dir = scratch("origin");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "--quiet", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "A counter.\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "start"]);
    let at = git(&dir, &["rev-parse", "HEAD"]);
    (dir, v::Revision(at))
}

fn counter() -> v::Model {
    let toy = Path::new(env!("CARGO_MANIFEST_DIR")).join("toys/counter");
    let read = |f: &str| std::fs::read(toy.join(f)).unwrap();
    v::Model { files: [("model.mitra".to_string(), read("model.mitra")), ("mitra.toml".to_string(), read("mitra.toml"))].into(), entry: "model.mitra".into() }
}

/// A role's script: sessions that change nothing, never say done, and
/// each cost 100 tokens (and just over a second, when `slow`).
fn script(slow: bool) -> Script {
    let s = Script::new();
    for _ in 0..40 {
        s.then(move |_, _| {
            if slow {
                std::thread::sleep(std::time::Duration::from_millis(1100));
            }
            Ok(Said { text: "SUMMARY: nothing\nVERDICT: go on\nFOCUS: the counter".into(), tokens: 100 })
        });
    }
    s
}

fn stop(s: &v::Stop) -> Stop {
    match s {
        v::Stop::Done => Stop::Done,
        v::Stop::OutOfBudget => Stop::OutOfBudget,
        v::Stop::Stalled => Stop::Stalled,
        v::Stop::Failed(f) => Stop::Failed(match f {
            v::Failure::Harness => Failure::Harness,
            v::Failure::Environment => Failure::Environment,
            v::Failure::Git => Failure::Git,
            v::Failure::ModelRefused => Failure::ModelRefused,
        }),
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

/// The factory run once on the counter with the case's budget, read
/// from its report.
fn ran(c: &Case) -> Limits {
    let (repo, at) = origin();
    let b = &c.budget;
    let slow = b.seconds < 60;
    let agent = |s: Script| Agent { coder: Rc::new(HarnessCoder { harness: Harness::Script(s) }), prompt: v::Prompt("You are careful.".into()) };
    let f = Factory {
        folder: v::Folder { path: scratch("work"), repository: repo.to_string_lossy().into_owned(), model_root: String::new(), build_root: String::new() },
        agents: Agents { intuition: agent(script(slow)), search: agent(script(slow)), compress: agent(script(slow)) },
        budget: v::Budget { cycles: b.cycles, tokens: b.tokens, seconds: b.seconds, stall: b.stall },
        git: Box::new(GitCli),
        mitra: Box::new(MitraCli { program: mitra() }),
        build: Box::new(Cargo { checks: checks() }),
        machine: Box::new(Host { mitra: mitra(), checks: checks() }),
    };
    let q = v::Request { model: counter(), ask: v::Prompt("Build it in Rust.".into()), at, output: v::Location("factory/limits".into()) };
    let r = match f.run(&q) {
        Ok(d) => d.report,
        Err(r) => r,
    };
    Limits {
        case: c.name.clone(),
        budget: b.clone(),
        stop: stop(&r.stop),
        cycles: r.cycles,
        spent: Spent { tokens: r.spent.tokens, seconds: r.spent.seconds },
        sessions: r.log.0.iter().filter_map(|l| line(l)).collect(),
    }
}

/// Runs the factory once for each case of the file, in order.
// mitra: implements Limits::from
fn run_cases(place: &str) -> Vec<Limits> {
    mitra::entries::<Case>(place).iter().map(ran).collect()
}

#[test]
fn limits_read() {
    let runs = run_cases("limits.cases");
    assert!(!runs.is_empty(), "no case in limits.cases");
    for r in &runs {
        println!("{}: {:?}, {} cycles, {:?}, {} sessions", r.case, r.stop, r.cycles, r.spent, r.sessions.len());
    }
    // The row of the one run of the reader (no second run, as
    // `check_eq!` would make: each case is a run of the factory).
    mitra::row("run_cases", &mitra::Inputs::inputs(&("limits.cases",)), &runs);
}
