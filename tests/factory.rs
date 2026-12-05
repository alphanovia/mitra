mod fakes;

use fakes::*;
use mitra_factory::factory::{ended, failed, faulted, verdict};
use mitra_factory::*;

// mitra: supports Factory::run
#[test]
fn run_done_when_intuition_says_so_and_all_holds() {
    let w = world();
    script(&w, Role::Intuition, vec![work(false, false), work(false, true)]);
    script(&w, Role::Search, vec![work(true, false)]);
    let r = factory(&w, budget()).run(&request());
    let d = r.expect("a branch");
    println!("saw: Factory::run (search changes, then done) -> {:?} after {} cycles, branch {:?}", d.report.stop, d.report.cycles, d.branch);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(d.branch, Branch { name: "out".into(), from: Revision("r0".into()), tip: Revision("r1".into()) });
    // Done stops the run right after Intuition: no search in cycle 2.
    let roles: Vec<Role> = w.borrow().briefs.iter().map(|b| b.0).collect();
    assert_eq!(roles, [Role::Intuition, Role::Search, Role::Compress, Role::Intuition]);
}

// mitra: supports Factory::run
#[test]
fn run_stops_before_any_session_on_refused_model_environment_or_git() {
    let cases: [(&str, fn(&mut fakes::World), Failure); 3] = [
        ("model refused", |w| w.check = Some(Log("promises nothing".into())), Failure::ModelRefused),
        ("machine not ready", |w| w.probe = Some(Log("no mitra".into())), Failure::Environment),
        ("git start fails", |w| w.start = Some(Log("not empty".into())), Failure::Git),
    ];
    for (name, set, want) in cases {
        let w = world();
        set(&mut w.borrow_mut());
        let r = factory(&w, budget()).run(&request());
        let p = r.expect_err("no branch");
        println!("saw: Factory::run ({name}) -> {:?}, {} sessions, log {:?}", p.stop, w.borrow().briefs.len(), p.log.0);
        assert_eq!(p.stop, Stop::Failed(want));
        assert!(w.borrow().briefs.is_empty());
        assert!(!p.log.0.is_empty());
        assert_eq!((p.cycles, p.output.clone()), (0, request().model));
    }
}

// mitra: supports Factory::cycles
#[test]
fn branch_failure_is_a_git_failure() {
    let w = world();
    script(&w, Role::Intuition, vec![work(false, true)]);
    w.borrow_mut().branch = Some(Log("push refused".into()));
    let p = factory(&w, budget()).run(&request()).expect_err("no branch");
    println!("saw: Factory::cycles (branch fails) -> {:?}, log ends {:?}", p.stop, p.log.0.lines().last());
    assert_eq!(p.stop, Stop::Failed(Failure::Git));
    assert!(p.log.0.ends_with("push refused"));
}

// mitra: supports Factory::cycle
#[test]
fn cycles_that_change_nothing_stall() {
    let w = world();
    let d = factory(&w, budget()).run(&request()).expect("a branch");
    println!("saw: Factory::run (nothing changes, stall 2) -> {:?} after {} cycles", d.report.stop, d.report.cycles);
    assert_eq!(d.report.stop, Stop::Stalled);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(d.branch.tip, Revision("r0".into()));
}

// mitra: supports Factory::cycle::counted
#[test]
fn cycle_counted() {
    for cycles in 0..4 {
        for change in [false, true] {
            let w = world();
            script(&w, Role::Search, vec![work(change, false)]);
            let f = factory(&w, Budget { cycles: 2, ..budget() });
            let before = Run { cycles, ..start() };
            let next = f.cycle(&request(), before.clone());
            println!("saw: Factory::cycle (cycles {cycles}, budget 2) -> cycles {}, {:?}", next.cycles, next.stop);
            assert!(next.cycles == before.cycles + 1 || (next.cycles == before.cycles && next.stop.is_some()));
            assert_eq!(next.cycles == before.cycles, cycles >= 2);
        }
    }
}

// mitra: supports Factory::cycle::stall_counted
#[test]
fn cycle_stall_counted() {
    let steps = [
        (vec![], vec![], vec![]),
        (vec![work(true, false)], vec![], vec![]),
        (vec![], vec![work(true, false)], vec![]),
        (vec![], vec![], vec![work(true, false)]),
        (vec![], vec![Step::Fail { tokens: 1 }, Step::Fail { tokens: 1 }], vec![]),
    ];
    for (i, s, c) in steps {
        for stall in 0..3 {
            let w = world();
            script(&w, Role::Intuition, i.clone());
            script(&w, Role::Search, s.clone());
            script(&w, Role::Compress, c.clone());
            let f = factory(&w, Budget { stall: 2, ..budget() });
            let before = Run { stall, ..start() };
            let next = f.cycle(&request(), before.clone());
            println!(
                "saw: Factory::cycle (tip {}, stall {stall}) -> tip {}, stall {}, {:?}",
                before.tip.0, next.tip.0, next.stall, next.stop
            );
            assert!(next.tip != before.tip || next.stall == before.stall + 1 || next.stop.is_some());
            if next.tip != before.tip {
                assert_eq!(next.stall, 0);
            }
        }
    }
}

// mitra: supports Factory::session
#[test]
fn harness_failing_twice_stops_the_run_and_both_are_paid() {
    let w = world();
    script(&w, Role::Search, vec![Step::Fail { tokens: 7 }, Step::Fail { tokens: 5 }]);
    let d = factory(&w, budget()).run(&request()).expect("a branch on the last commit");
    println!("saw: Factory::run (search fails twice) -> {:?}, spent {:?}", d.report.stop, d.report.spent);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    // Intuition's 10 tokens and both failures.
    assert_eq!(d.report.spent, Spent { tokens: 22, seconds: 3 });
    assert_eq!(d.report.log.0.matches("Search harness failed").count(), 2);
}

// mitra: supports Factory::session
#[test]
fn harness_failing_once_is_tried_again() {
    let w = world();
    script(&w, Role::Intuition, vec![Step::Fail { tokens: 4 }, work(false, true)]);
    let d = factory(&w, budget()).run(&request()).expect("a branch");
    println!("saw: Factory::run (intuition fails once) -> {:?}, spent {:?}", d.report.stop, d.report.spent);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.spent, Spent { tokens: 14, seconds: 2 });
    assert_eq!(w.borrow().briefs.len(), 2);
}

// mitra: supports Factory::session
#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    let w = world();
    let s = Step::Work { change: true, done: false, focus: "", tokens: 30 };
    for k in [Role::Intuition, Role::Search, Role::Compress] {
        script(&w, k, vec![s.clone(); 5]);
    }
    let b = Budget { tokens: 100, ..budget() };
    let d = factory(&w, b).run(&request()).expect("a branch");
    println!("saw: Factory::run (tokens 100, 30 a session) -> {:?}, spent {:?}", d.report.stop, d.report.spent);
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(d.report.spent.tokens, 120);
    assert!(d.report.spent.tokens < b.tokens + 30);
    assert_eq!(w.borrow().briefs.len(), 4);
}

// mitra: supports Factory::faulted::paid
#[test]
fn faulted_paid() {
    for (a, b) in [(0, 0), (5, 3), (100, 0)] {
        let w = Run { spent: Spent { tokens: a, seconds: a }, ..start() };
        let e = Fault { said: Log("lost".into()), spent: Spent { tokens: b, seconds: 1 } };
        let next = faulted(w.clone(), &e);
        println!("saw: Factory::faulted ({:?}, {:?}) -> {:?}", w.spent, e.spent, next.spent);
        assert_eq!(next.spent, Spent { tokens: a + b, seconds: a + 1 });
        assert!(next.log.0.ends_with("lost"));
    }
}

// mitra: supports Factory::judged
#[test]
fn commit_failure_stops_the_run_as_git() {
    let w = world();
    w.borrow_mut().commit = Some(Log("disk full".into()));
    let d = factory(&w, budget()).run(&request()).expect("a branch on the request's commit");
    println!("saw: Factory::run (commit fails) -> {:?}, tip {}", d.report.stop, d.branch.tip.0);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Git));
    assert_eq!(d.branch.tip, Revision("r0".into()));
    assert!(d.report.log.0.ends_with("disk full"));
}

// mitra: supports Factory::verdict
#[test]
fn done_said_on_failing_tests_goes_on() {
    let w = world();
    w.borrow_mut().tests.failed = 1;
    script(&w, Role::Intuition, vec![work(false, true); 4]);
    let d = factory(&w, budget()).run(&request()).expect("a branch");
    println!("saw: Factory::run (done said, a test fails) -> {:?} after {} cycles", d.report.stop, d.report.cycles);
    assert_eq!(d.report.stop, Stop::Stalled);
    assert!(w.borrow().briefs.iter().any(|b| b.0 == Role::Search));
}

// mitra: supports Factory::verdict::done_only_held
#[test]
fn verdict_done_only_held() {
    let tallies = [Tally::default(), Tally { unsupported: 1, ..Tally::default() }];
    let tests = [Tests { run: 2, ..Tests::default() }, Tests { run: 2, failed: 1, ..Tests::default() }, Tests::default()];
    for t in &tests {
        for y in &tallies {
            for stop in [None, Some(Stop::Stalled)] {
                for done in [false, true] {
                    let w = Run { tests: t.clone(), tally: y.clone(), stop, ..start() };
                    let next = verdict(w.clone(), done);
                    let h = judge::holds(t, y);
                    println!("saw: Factory::verdict (stop {stop:?}, holds {h}, {done}) -> {:?}", next.stop);
                    assert!(next.stop == w.stop || (done && h));
                    assert_eq!(next.stop == Some(Stop::Done), done && h);
                }
            }
        }
    }
}

// mitra: supports Factory::ended::told
#[test]
fn ended_told() {
    for s in [Stop::Done, Stop::OutOfBudget, Stop::Stalled, Stop::Failed(Failure::Harness)] {
        let w = Run { tip: Revision("r7".into()), ..start() };
        let next = ended(w.clone(), s);
        println!("saw: Factory::ended (tip {}, {s:?}) -> {:?}, tip {}", w.tip.0, next.stop, next.tip.0);
        assert_eq!(next.stop, Some(s));
        assert_eq!(next.tip, w.tip);
    }
}

// mitra: supports Factory::brief
#[test]
fn search_is_told_intuitions_focus() {
    let w = world();
    script(&w, Role::Intuition, vec![Step::Work { change: false, done: false, focus: "the parser", tokens: 1 }]);
    script(&w, Role::Search, vec![work(true, false)]);
    let f = factory(&w, Budget { cycles: 1, ..budget() });
    f.run(&request()).expect("a branch");
    let briefs = w.borrow().briefs.clone();
    for (k, b) in &briefs {
        let own = b.contains(&format!("You are the {k:?}.")) && b.contains("Build it in Rust.") && b.contains(&format!("Your role: {k:?}"));
        println!("saw: Factory::brief ({k:?}) -> its role, prompt and ask: {own}");
        assert!(own);
        assert!(b.contains("SUMMARY:"));
    }
    let (_, i) = &briefs[0];
    for part in ["Tests: 3 run, 0 failed", "5 explained", "3 passed", "VERDICT: done", "FOCUS:"] {
        println!("saw: Factory::brief (Intuition, {part:?}) -> told {}", i.contains(part));
        assert!(i.contains(part));
    }
    let (_, s) = &briefs[1];
    println!("saw: Factory::brief (Search, focus \"the parser\") -> told {}", s.contains("the parser"));
    assert!(s.contains("## Your focus\nthe parser"));
    let (_, c) = &briefs[2];
    println!("saw: Factory::brief (Compress, search went r0..r1) -> told {}", c.contains("r0..r1"));
    assert!(c.contains("r0..r1"));
}

// mitra: supports Factory::reported::shows
#[test]
fn reported_shows() {
    let w = world();
    let f = factory(&w, budget());
    let q = request();
    for (name, stop) in [("m0", None), ("m3", Some(Stop::Done)), ("m4", Some(Stop::Failed(Failure::Git)))] {
        let last = Run { model: model(name), stop, cycles: 3, log: Log("cycle 1 Intuition: ...".into()), ..start() };
        let p = f.reported(&q, &last);
        println!("saw: Factory::reported (model {name}, {stop:?}) -> change {:?}, lost {:?}, stop {:?}", p.change.0, p.lost, p.stop);
        assert_eq!(p.input, q.model);
        assert_eq!(p.output, last.model);
        assert_eq!(p.change, f.git.diff(&q.model, &last.model));
        assert_eq!(p.lost, f.mitra.lost(&q.model, &last.model));
        assert_eq!(p.log, last.log);
        assert_eq!(p.stop, stop.unwrap_or(Stop::OutOfBudget));
    }
}

// mitra: supports Factory::failed::told
#[test]
fn failed_told() {
    for f in [Failure::Harness, Failure::Git] {
        let w = Run { tip: Revision("r2".into()), spent: Spent { tokens: 10, seconds: 4 }, log: Log("before".into()), ..start() };
        let e = Fault { said: Log("it broke".into()), spent: Spent { tokens: 3, seconds: 2 } };
        let next = failed(w.clone(), f, &e);
        println!("saw: Factory::failed (tip {}, {f:?}, {:?}) -> {:?}, tip {}, {:?}", w.tip.0, e.spent, next.stop, next.tip.0, next.spent);
        assert_eq!(next.stop, Some(Stop::Failed(f)));
        assert_eq!(next.spent, factory::add(w.spent, e.spent));
        assert_eq!(next.log, factory::noted(&w.log, &e.said));
        assert_eq!(next.tip, w.tip);
    }
}

// mitra: supports Factory::traced
#[test]
fn the_report_traces_the_run() {
    let w = world();
    script(&w, Role::Intuition, vec![work(false, false), work(false, true)]);
    script(&w, Role::Search, vec![work(true, false)]);
    script(&w, Role::Compress, vec![work(true, false)]);
    let d = factory(&w, budget()).run(&request()).expect("a branch");
    let r = &d.report;
    println!("saw: Factory::run (search and compress change the model) -> input {:?}, output {:?}, change {:?}, lost {:?}", r.input.root, r.output.root, r.change.0, r.lost);
    assert_eq!(r.input, model("m0"));
    assert_eq!(r.output, model("m2"));
    assert_eq!(r.change, Diff("m0 -> m2".into()));
    assert_eq!(r.lost.len(), 1);
    let lines: Vec<&str> = r.log.0.lines().collect();
    for l in &lines {
        println!("saw: Factory::line -> {l}");
    }
    let starts = ["cycle 1 Intuition: 10 tokens, 1 s;", "cycle 1 Search: 10 tokens, 1 s;", "cycle 1 Compress: 10 tokens, 1 s;", "cycle 2 Intuition: 10 tokens, 1 s;"];
    assert_eq!(lines.len(), starts.len());
    for (l, s) in lines.iter().zip(starts) {
        assert!(l.starts_with(s), "{l}");
        assert!(l.contains("tests 3 run, 0 failed; 5 explained, 0 assumed, 0 contradicted, 0 unsupported; size 10;"), "{l}");
        assert!(l.ends_with("did its part"), "{l}");
    }
    // A commit for each session that changed something: Search and Compress.
    assert_eq!(d.branch.tip, Revision("r2".into()));
}
