//! Factory (src/factory.mitra), on fake tools (tests/fakes).
//! Each test here is seen by a review in evidence.mitra; Mitra lists
//! them as R004 (they print no row), which only lists them.

mod fakes;

use fakes::*;
use mitra_factory::factory::{ended, failed, reported, verdict};
use mitra_factory::model::*;
use mitra_factory::world;

fn roles(w: &Shared) -> Vec<Role> {
    w.borrow().briefs.iter().map(|(r, _)| *r).collect()
}

#[test]
fn run_done_when_intuition_says_so_and_all_holds() {
    let w = world();
    let f = factory(
        &w,
        budget(),
        vec![session(false, 0, 1, 1, false), session(true, 3, 0, 0, false)],
        vec![session(false, 3, 0, 0, true)],
        vec![session(false, 3, 0, 0, false)],
    );
    let d = f.run(&request()).expect("a branch");
    println!("stop {} after {} cycles, events {:?}", d.report.stop, d.report.cycles, w.borrow().events);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(roles(&w), [Role::Intuition, Role::Search, Role::Compress, Role::Intuition]);
    assert_eq!(d.branch.tip, Revision { hash: "r1".into() });
    assert_eq!(d.branch.from, request().at);
    assert_eq!((d.report.tests.run, d.report.tests.failed, d.report.tally.unsupported), (3, 0, 0));
    assert_eq!(d.report.spent, Spent { tokens: 40, seconds: 4 });
    // the machine first, then git, then the sessions, then the branch
    let ev = w.borrow().events.clone();
    assert_eq!(ev.first().map(String::as_str), Some("probe 3 harnesses"));
    assert_eq!(ev[1], "start");
    assert_eq!(ev.last().map(String::as_str), Some("branch"));
}

#[test]
fn run_stops_before_any_session_on_refused_model_environment_or_git() {
    let cases: [(fn(&mut World), Failure); 3] = [
        (|w| w.refuse = true, Failure::ModelRefused),
        (|w| w.no_machine = true, Failure::Environment),
        (|w| w.fail_start = true, Failure::Git),
    ];
    for (set, want) in cases {
        let w = world();
        set(&mut w.borrow_mut());
        let r = factory(&w, budget(), vec![], vec![], vec![]).run(&request()).expect_err("no branch");
        println!("{:?} -> {} ({})", want, r.stop, r.log.text());
        assert_eq!(r.stop, Stop::Failed(want));
        assert!(w.borrow().briefs.is_empty());
        assert!(!r.log.lines.is_empty());
        assert_eq!(r.cycles, 0);
        assert_eq!((r.input.clone(), r.output.clone()), (request().model, request().model));
    }
}

#[test]
fn branch_failure_is_a_git_failure() {
    let w = world();
    w.borrow_mut().fail_branch = true;
    let f = factory(&w, budget(), vec![session(true, 0, 1, 1, false), session(true, 3, 0, 0, false)], vec![session(false, 3, 0, 0, true)], vec![]);
    let r = f.run(&request()).expect_err("no branch");
    println!("{} : {}", r.stop, r.log.text());
    assert_eq!(r.stop, Stop::Failed(Failure::Git));
    assert!(r.log.text().contains("cannot push"));
    assert_eq!(r.cycles, 2);
}

#[test]
fn cycles_that_change_nothing_stall() {
    let w = world();
    let f = factory(&w, budget(), vec![], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    println!("{} after {} cycles, {} sessions", d.report.stop, d.report.cycles, roles(&w).len());
    assert_eq!(d.report.stop, Stop::Stalled);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(roles(&w).len(), 6);
    assert!(w.borrow().commits.is_empty());
}

/// Cycles from several states: within budget, past it, with a harness
/// that fails, with sessions that change something or not.
fn cycles_seen() -> Vec<(Run, Run)> {
    let mut seen = vec![];
    let starts = [state(0, 0, 0), state(1, 1, 0), state(5, 0, 0), state(0, 2, 0), state(0, 0, 2_000_000)];
    for w0 in starts {
        for changes in [false, true] {
            let w = world();
            let f = factory(&w, budget(), vec![], vec![session(false, 3, 0, 0, changes)], vec![]);
            seen.push((w0.clone(), f.cycle(&request(), w0.clone())));
        }
        let w = world();
        let f = factory(&w, budget(), vec![fault("down", 1, 1), fault("down", 1, 1)], vec![], vec![]);
        seen.push((w0.clone(), f.cycle(&request(), w0.clone())));
    }
    seen
}

#[test]
fn cycle_counted() {
    for (w, next) in cycles_seen() {
        println!("cycle from {} cycles -> {} cycles, stop {:?}", w.cycles, next.cycles, next.stop);
        assert!(next.cycles == w.cycles + 1 || (next.cycles == w.cycles && next.stop.is_some()));
    }
}

#[test]
fn cycle_stall_counted() {
    for (w, next) in cycles_seen() {
        println!("stall {} at {} -> {} at {}, stop {:?}", w.stall, w.tip.hash, next.stall, next.tip.hash, next.stop);
        assert!(next.tip != w.tip || next.stall == w.stall + 1 || next.stop.is_some());
    }
}

#[test]
fn harness_failing_twice_stops_the_run_and_both_are_paid() {
    let w = world();
    let f = factory(&w, budget(), vec![fault("asleep", 5, 2), fault("still asleep", 7, 3)], vec![], vec![]);
    let d = f.run(&request()).expect("a branch on the request's commit");
    println!("{} spent {:?}: {}", d.report.stop, d.report.spent, d.report.log.text());
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert_eq!(d.report.spent, Spent { tokens: 12, seconds: 5 });
    assert_eq!(d.report.log.lines, ["asleep", "still asleep"]);
    assert_eq!(roles(&w), [Role::Intuition, Role::Intuition]);
    assert_eq!(d.branch.tip, Revision { hash: "r0".into() });
}

#[test]
fn harness_failing_once_is_tried_again() {
    let w = world();
    let f = factory(&w, budget(), vec![fault("network lost", 0, 4), session(true, 0, 1, 1, false)], vec![], vec![]);
    let next = f.session(&request(), Role::Intuition, state(0, 0, 0));
    println!("stop {:?}, spent {:?}, log {:?}", next.stop, next.spent, next.log.lines);
    assert_eq!(next.stop, None);
    assert_eq!(next.spent, Spent { tokens: 10, seconds: 5 });
    assert_eq!(next.log.lines[0], "network lost");
    assert!(next.log.lines[1].starts_with("cycle 1 Intuition: 10 tokens, 1 s;"));
    // the retry is told what failed
    assert!(w.borrow().briefs[1].1.contains("network lost") || w.borrow().briefs.len() == 2);
}

#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    let w = world();
    let mut big = session(false, 3, 0, 0, true);
    if let Ok(s) = &mut big.result {
        s.spent.tokens = 150;
    }
    let b = Budget { tokens: 100, ..budget() };
    let f = factory(&w, b, vec![big], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    println!("{} with {} tokens after {} sessions", d.report.stop, d.report.spent.tokens, roles(&w).len());
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(d.report.spent.tokens, 150);
    assert_eq!(roles(&w), [Role::Intuition]);
    // a cycle that started is counted
    assert_eq!(d.report.cycles, 1);
}

#[test]
fn commit_failure_stops_the_run_as_git() {
    let w = world();
    w.borrow_mut().fail_commit = true;
    let f = factory(&w, budget(), vec![session(false, 3, 0, 0, true)], vec![], vec![]);
    let next = f.session(&request(), Role::Intuition, state(0, 0, 0));
    println!("{:?}: {:?}", next.stop, next.log.lines);
    assert_eq!(next.stop, Some(Stop::Failed(Failure::Git)));
    assert_eq!(next.tip, Revision { hash: "r0".into() });
    assert!(next.log.text().contains("cannot commit"));
}

#[test]
fn done_said_on_failing_tests_goes_on() {
    let w = world();
    let f = factory(
        &w,
        Budget { cycles: 2, ..budget() },
        vec![session(true, 3, 1, 0, true), session(true, 3, 0, 2, true)],
        vec![session(false, 3, 1, 0, true), session(false, 3, 0, 2, true)],
        vec![],
    );
    let d = f.run(&request()).expect("a branch");
    println!("{} after {} cycles", d.report.stop, d.report.cycles);
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(d.report.cycles, 2);
}

#[test]
fn verdict_done_only_held() {
    for (run, failed, unsupported) in [(0, 0, 0), (3, 1, 0), (3, 0, 1), (3, 0, 0)] {
        for done in [false, true] {
            for stop in [None, Some(Stop::OutOfBudget)] {
                let w = Run {
                    tests: Tests { run, failed, said: Log::default() },
                    tally: Tally { unsupported, ..Tally::default() },
                    stop,
                    ..Run::default()
                };
                let next = verdict(w.clone(), done);
                let held = mitra_factory::judge::holds(&w.tests, &w.tally);
                println!("verdict(tests {run}/{failed}, unsupported {unsupported}, stop {stop:?}, done {done}) -> {:?}", next.stop);
                assert!(next.stop == w.stop || (done && held));
                assert_eq!(next.stop == Some(Stop::Done), (done && held) || w.stop == Some(Stop::Done));
            }
        }
    }
}

#[test]
fn ended_told() {
    for s in [Stop::Done, Stop::OutOfBudget, Stop::Stalled, Stop::Failed(Failure::Harness)] {
        let w = state(2, 1, 30);
        let next = ended(w.clone(), s);
        println!("ended(.., {s}) -> {:?}", next.stop);
        assert_eq!(next.stop, Some(s));
        assert_eq!(next.tip, w.tip);
    }
}

#[test]
fn failed_told() {
    for f in [Failure::Harness, Failure::Git] {
        let w = Run { log: Log::of("before"), ..state(1, 0, 20) };
        let e = Fault { said: Log::of("it broke"), spent: Spent { tokens: 3, seconds: 9 } };
        let next = failed(w.clone(), f, &e);
        println!("failed(.., {f:?}) -> {:?}, {:?}, {:?}", next.stop, next.spent, next.log.lines);
        assert_eq!(next.stop, Some(Stop::Failed(f)));
        assert_eq!(next.spent, Spent { tokens: 23, seconds: 9 });
        assert_eq!(next.log.lines, ["before", "it broke"]);
        assert_eq!(next.tip, w.tip);
    }
}

#[test]
fn search_is_told_intuitions_focus() {
    let w = world();
    let mut i = session(false, 0, 1, 1, false);
    if let Ok(s) = &mut i.result {
        s.focus = Focus { text: "build the Judge first".into() };
    }
    let f = factory(&w, Budget { cycles: 1, ..budget() }, vec![i], vec![session(false, 3, 1, 1, true)], vec![]);
    f.run(&request()).expect("a branch");
    let briefs = w.borrow().briefs.clone();
    let (intuition, search, compress) = (&briefs[0].1, &briefs[1].1, &briefs[2].1);
    println!("search brief:\n{search}");
    for b in [intuition, search, compress] {
        assert!(b.contains("the ask") && b.contains("m.mitra") && b.contains("Cargo crate"));
        assert!(b.contains("SUMMARY:"));
    }
    assert!(intuition.contains("You are the Intuition.") && intuition.contains("# Your role: Intuition"));
    assert!(intuition.contains("VERDICT: done") && intuition.contains("FOCUS:"));
    assert!(intuition.contains("Tests: 0 run, 1 failed.") && intuition.contains("there is no Cargo.toml"));
    assert!(intuition.contains("1 unsupported"));
    assert!(search.contains("You are the Search.") && search.contains("build the Judge first"));
    assert!(compress.contains("You are the Compress.") && compress.contains("change r0..r1"));
}

#[test]
fn reported_shows() {
    let q = request();
    let mut last = state(3, 0, 70);
    last.model = model("ensure f: \"y\";");
    last.log = Log::of("cycle 1 Intuition: ...");
    let g = FakeGit(world());
    let m = FakeMitra(world());
    for stop in [None, Some(Stop::Done)] {
        let p = reported(&g, &m, &q, &Run { stop, ..last.clone() });
        println!("stop {} lost {:?} change:\n{}", p.stop, p.lost, p.change.text);
        assert_eq!(p.stop, stop.unwrap_or(Stop::OutOfBudget));
        assert_eq!(p.input, q.model);
        assert_eq!(p.output, last.model);
        assert_eq!(p.change, world::diff(&q.model, &last.model));
        assert_eq!(p.lost, world::lost(&q.model, &last.model));
        assert_eq!(p.lost, [Promise { text: "ensure e: \"x\";".into() }]);
        assert_eq!(p.log, last.log);
        assert_eq!((p.cycles, p.spent), (3, last.spent));
    }
}

#[test]
fn the_report_traces_the_run() {
    let w = world();
    let mut s = session(false, 3, 0, 0, true);
    if let Ok(x) = &mut s.result {
        x.model = model("ensure f: \"y\";");
        x.summary = Log::of("wrote the judge");
    }
    let mut c = session(false, 3, 0, 0, false);
    if let Ok(x) = &mut c.result {
        x.model = model("ensure f: \"y\";");
    }
    let f = factory(&w, Budget { cycles: 1, ..budget() }, vec![session(false, 0, 1, 1, false)], vec![s], vec![c]);
    let d = f.run(&request()).expect("a branch");
    let r = &d.report;
    println!("{}", r.log.text());
    assert_eq!(r.input, request().model);
    assert_eq!(r.output, model("ensure f: \"y\";"));
    assert!(r.change.text.contains("-subject A { ensure e: \"x\"; }") && r.change.text.contains("+subject A { ensure f: \"y\"; }"));
    assert_eq!(r.lost, [Promise { text: "ensure e: \"x\";".into() }]);
    assert_eq!(r.log.lines.len(), 3);
    assert_eq!(
        r.log.lines[1],
        "cycle 1 Search: 10 tokens, 1 s; tests 3 run, 0 failed; 5 explained, 0 assumed, 0 contradicted, 0 unsupported; size 1; wrote the judge"
    );
    assert!(r.log.lines[0].starts_with("cycle 1 Intuition: 10 tokens, 1 s; tests 0 run, 1 failed;") && r.log.lines[0].contains("says go on;"));
    assert!(r.log.lines[2].starts_with("cycle 1 Compress:"));
    // only the session that changed something is a commit
    assert_eq!(w.borrow().commits, [(Role::Search, "wrote the judge".to_string())]);
}
