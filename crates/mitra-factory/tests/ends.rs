//! Every way a run can end, for the evaluation `Ends` of src/ends.mitra:
//! the real factory (real git, cargo and mitra, on the toy counter) run
//! once for each scenario named in ends.cases, with scripted sessions.
//! What a scenario's sessions did (files changed, promises reworded,
//! harness faults) is counted beside what the run's report and the
//! repository then show. `mitra explain` takes the entries this test
//! prints as what the system gave, and runs the evaluation's tests.

mod toy;

use mitra_factory::build::{checks, Cargo};
use mitra_factory::coder::{Harness, HarnessCoder, Said, Script};
use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::git::GitCli;
use mitra_factory::machine::Host;
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::scratch;
use mitra_factory::vocabulary as v;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use toy::*;

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct Case {
    name: String,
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

// mitra: implements Ends
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Ends {
    name: String,
    stop: Stop,
    cycles: i64,
    branch: bool,
    commits: i64,
    changed: i64,
    played: i64,
    faults: i64,
    lines: i64,
    said_done: bool,
    run: i64,
    failed: i64,
    lint: i64,
    contradicted: i64,
    unmeasured: i64,
    lost: Vec<String>,
    reworded: Vec<String>,
    main_kept: bool,
    others: i64,
}

/// What the scripts did, counted as they did it.
#[derive(Default)]
struct Did {
    changed: Cell<i64>,
    faults: Cell<i64>,
    said_done: Cell<bool>,
    reworded: std::cell::RefCell<Vec<String>>,
}

fn said(text: &str) -> Result<Said, v::Log> {
    Ok(Said { text: text.into(), tokens: 100 })
}

/// The scenario's sessions, its budget, the model, whether the machine
/// lacks mitra, and the output branch.
struct Setup {
    roles: [Script; 3],
    budget: v::Budget,
    model: v::Model,
    no_machine: bool,
    output: String,
}

fn budget(cycles: i64, stall: i64) -> v::Budget {
    v::Budget { cycles, tokens: 1_000_000, seconds: 3600, stall }
}

fn setup(name: &str, did: &Rc<Did>) -> Setup {
    let roles = [Script::new(), Script::new(), Script::new()];
    let [intuition, search, _] = &roles;
    let mut s = Setup { roles: roles.clone(), budget: budget(3, 2), model: counter(), no_machine: false, output: "factory/counter".into() };
    let build = |search: &Script, lib: String| {
        let d = did.clone();
        search.then(move |dir, _| {
            put(dir, "Cargo.toml", CARGO);
            put(dir, "src/lib.rs", &lib);
            d.changed.set(d.changed.get() + 1);
            said("SUMMARY: the counter")
        });
    };
    let done = |intuition: &Script| {
        let d = did.clone();
        intuition.then(move |_, _| {
            d.said_done.set(true);
            said("SUMMARY: all holds\nVERDICT: done\nFOCUS: none")
        });
    };
    let go_on = |intuition: &Script| {
        intuition.then(|_, _| said("SUMMARY: nothing built\nVERDICT: go on\nFOCUS: build the counter"));
    };
    let lib = LIB.replace("MITRA:", "mitra:");
    match name {
        // Built, tested, consistent, and said done: Done.
        "done" => {
            go_on(intuition);
            build(search, lib);
            done(intuition);
        }
        // Said done on code a static check refuses: the run goes on.
        "unformatted" => {
            done(intuition);
            build(search, UNFORMATTED.replace("MITRA:", "mitra:"));
            done(intuition);
            s.budget = budget(2, 5);
        }
        // Said done with a failing test: the run goes on.
        "failing_test" => {
            done(intuition);
            build(search, lib.replace("assert_eq!(c(1, 2).to_string(), \"1/2\")", "assert_eq!(c(1, 2).to_string(), \"2/1\")"));
            done(intuition);
            s.budget = budget(2, 5);
        }
        // Said done on code the model contradicts (counts past the
        // limit): the run goes on.
        "contradicted" => {
            done(intuition);
            build(search, lib.replace("if self.count < self.limit {", "if self.count <= self.limit {").replace("assert_eq!(c(0, 2).inc().inc().inc(), c(2, 2));", ""));
            done(intuition);
            s.budget = budget(2, 5);
        }
        // Nothing changes: stalled.
        "stalled" => s.budget = budget(5, 1),
        // A harness that fails twice: the run fails as the harness.
        "harness_twice" => {
            for _ in 0..2 {
                let d = did.clone();
                intuition.then(move |_, _| {
                    d.faults.set(d.faults.get() + 1);
                    Err(v::Log::of("cannot reach the model"))
                });
            }
        }
        // A harness that fails once: tried again, the run goes on.
        "harness_once" => {
            let d = did.clone();
            intuition.then(move |_, _| {
                d.faults.set(d.faults.get() + 1);
                Err(v::Log::of("the machine went to sleep"))
            });
            s.budget = budget(1, 5);
        }
        // A session loosens a promise: the report lists it as lost.
        "reworded" => {
            let d = did.clone();
            search.then(move |dir, _| {
                let m = std::fs::read_to_string(dir.join("model.mitra")).unwrap();
                put(dir, "model.mitra", &m.replace("claim zero: c.count == 0;", "claim zero: c.count <= 0;"));
                d.changed.set(d.changed.get() + 1);
                d.reworded.borrow_mut().push("claim zero: c.count == 0".into());
                said("SUMMARY: loosened reset")
            });
            s.budget = budget(1, 5);
        }
        // A model Mitra refuses: nothing built, no branch.
        "refused" => s.model = v::Model { files: [("model.mitra".to_string(), b"subject {".to_vec())].into(), entry: "model.mitra".into() },
        // A machine with no mitra: no session, no branch.
        "no_machine" => s.no_machine = true,
        // An output branch git refuses: the run fails as git.
        "bad_branch" => s.output = "factory/bad..name".into(),
        other => panic!("no scenario `{other}`"),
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

/// The factory run once for the scenario, read from its report and the
/// repository it delivered to.
fn ended(c: &Case) -> Ends {
    let (repo, at) = origin();
    let did = Rc::new(Did::default());
    let s = setup(&c.name, &did);
    let agent = |s: &Script| Agent { coder: Rc::new(HarnessCoder { harness: Harness::Script(s.clone()) }), prompt: v::Prompt("You are careful.".into()) };
    let machine_mitra = if s.no_machine { "/nonexistent/mitra".to_string() } else { mitra() };
    let f = Factory {
        folder: v::Folder { path: scratch("work"), repository: repo.to_string_lossy().into_owned(), model_root: String::new(), build_root: String::new() },
        agents: Agents { intuition: agent(&s.roles[0]), search: agent(&s.roles[1]), compress: agent(&s.roles[2]) },
        budget: s.budget,
        git: Box::new(GitCli),
        mitra: Box::new(MitraCli { program: mitra() }),
        build: Box::new(Cargo { checks: checks() }),
        machine: Box::new(Host { mitra: machine_mitra, checks: checks() }),
    };
    let q = v::Request { model: s.model, ask: v::Prompt("Build it in Rust.".into()), at: at.clone(), output: v::Location(s.output.clone()) };
    let (r, branch) = match f.run(&q) {
        Ok(d) => (d.report, true),
        Err(r) => (r, false),
    };
    let branches: Vec<String> = git(&repo, &["branch", "--format=%(refname:short)"]).lines().map(str::to_string).collect();
    let commits = if branch { git(&repo, &["rev-list", "--count", &format!("{}..{}", at.0, s.output)]).parse().unwrap() } else { 0 };
    let did = Rc::try_unwrap(did).ok().expect("the scripts are done");
    let played = s.roles.iter().map(|r| r.briefs().len() as i64).sum();
    Ends {
        name: c.name.clone(),
        stop: stop(&r.stop),
        cycles: r.cycles,
        branch,
        commits,
        changed: did.changed.get(),
        played,
        faults: did.faults.get(),
        lines: r.log.0.iter().filter(|l| cost(l).is_some()).count() as i64,
        said_done: did.said_done.get(),
        run: r.tests.run,
        failed: r.tests.failed,
        lint: r.tests.lint,
        contradicted: r.tally.contradicted,
        unmeasured: r.tally.unmeasured,
        lost: r.lost.iter().map(|p| p.0.clone()).collect(),
        reworded: did.reworded.into_inner(),
        main_kept: git(&repo, &["rev-parse", "main"]) == at.0,
        others: branches.iter().filter(|b| *b != "main" && **b != s.output).count() as i64,
    }
}

/// Runs the factory once for each scenario of the file, in order.
// mitra: implements Ends::from
fn run_scenarios(place: &str) -> Vec<Ends> {
    mitra::entries::<Case>(place).iter().map(ended).collect()
}

#[test]
fn ends_read() {
    assert!(Path::new("ends.cases").exists(), "the tests run from the crate's folder");
    let runs = run_scenarios("ends.cases");
    for r in &runs {
        println!("{r:?}");
    }
    // The one run of the reader, printed as its row.
    mitra::row("run_scenarios", &mitra::Inputs::inputs(&("ends.cases",)), &runs);
}
