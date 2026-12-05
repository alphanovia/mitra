//! The factory's loop, on fake tools (tests/fakes). The reviews in
//! `evidence.mitra` cite these tests by name; each prints what it saw.
//! R004 ("measures nothing the reader knows") lists these tests; it is
//! not a fault and counts in no verdict. Do not tie them with
//! `// mitra: supports` to an ensure: each such tie stays assumed until a
//! human reviews it (X012), while the ensures already rest, by their
//! `from`, on the claims and reviews that cite these tests.

mod fakes;

use fakes::*;
use mitra_factory::*;

/// The usual run: a search that builds it all, then Intuition says done.
fn done_run() -> (Shared, Factory) {
    let w = world();
    let f = factory(
        &w,
        budget(),
        vec![says(false, "build it all"), says(true, "")],
        vec![work(Some("code explained"), "built it all")],
        vec![work(None, "nothing to simplify")],
    );
    (w, f)
}

fn show(o: &Option<Stop>) -> String {
    o.map_or("Option::None".into(), |s| format!("Option::Some(Stop::{})", s.name()))
}

#[test]
fn run_done_when_intuition_says_so_and_all_holds() {
    let (w, f) = done_run();
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} after {} cycles, branch {:?}", d.report.stop, d.report.cycles, d.branch);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(d.branch, Branch { name: "out".into(), from: Revision::of("base"), tip: Revision::of("r1") });
    assert_eq!(w.borrow().messages, vec!["factory: the request".to_string(), "factory: Search: built it all".into()]);
    assert_eq!(w.borrow().probed_before_session, Some(true));
    assert_eq!(d.report.spent, spent(40, 4));
    assert!(Judge::holds(&d.report.tests, &d.report.tally));
}

#[test]
fn run_stops_before_any_session_on_refused_model_environment_or_git() {
    for (which, failure) in [("check", Failure::ModelRefused), ("probe", Failure::Environment), ("start", Failure::Git)] {
        let (w, f) = done_run();
        {
            let mut w = w.borrow_mut();
            let said = Err(format!("{which} said no"));
            match which {
                "check" => w.check = said,
                "probe" => w.probe = said,
                _ => w.start = said,
            }
        }
        let r = f.run(&request()).expect_err("no branch");
        println!("mitra: saw {which} failing: stop {:?}, log {:?}", r.stop, r.log.lines);
        assert_eq!(r.stop, Stop::Failed(failure));
        assert_eq!(r.log, Log::of(&format!("{which} said no")));
        assert_eq!(r.cycles, 0);
        assert_eq!(r.input, request().model);
        assert!(w.borrow().briefs.is_empty(), "no session started");
    }
}

#[test]
fn branch_failure_is_a_git_failure() {
    let (w, f) = done_run();
    w.borrow_mut().branch = Err("push refused".into());
    let r = f.run(&request()).expect_err("no branch");
    println!("mitra: saw stop {:?}, log {:?}", r.stop, r.log.lines);
    assert_eq!(r.stop, Stop::Failed(Failure::Git));
    assert_eq!(r.log.lines.last().map(String::as_str), Some("push refused"));
    assert_eq!(r.cycles, 2, "the run itself went to its end");
}

#[test]
fn cycles_that_change_nothing_stall() {
    let w = world();
    let f = factory(&w, budget(), vec![], vec![], vec![]);
    let r = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} after {} cycles, tip {}", r.report.stop, r.report.cycles, r.branch.tip.hash);
    assert_eq!(r.report.stop, Stop::Stalled);
    assert_eq!(r.report.cycles, 2);
    assert_eq!(r.branch.tip, Revision::of("r0"));
    assert_eq!(w.borrow().briefs.len(), 6, "two whole cycles, then none");
}

#[test]
fn cycle_counted() {
    let q = request();
    let cases = [(budget(), vec![], vec![]), (Budget { cycles: 0, ..budget() }, vec![], vec![]), (budget(), vec![fault("a"), fault("b")], vec![])];
    for (b, intuition, search) in cases {
        let w = seeded();
        let f = factory(&w, b, intuition, search, vec![]);
        let before = first_run();
        let next = f.cycle(&q, before.clone());
        println!("mitra: saw Factory::cycle (w.cycles {}) -> cycles {}, stop {}", before.cycles, next.cycles, show(&next.stop));
        assert!(next.cycles == before.cycles + 1 || (next.cycles == before.cycles && next.stop.is_some()));
    }
}

#[test]
fn cycle_stall_counted() {
    let q = request();
    let scripts = [vec![], vec![work(Some("some code"), "wrote")]];
    for search in scripts {
        for stall in [0, 1] {
            let w = seeded();
            let f = factory(&w, Budget { stall: 5, ..budget() }, vec![], search.clone(), vec![]);
            let before = Run { stall, ..first_run() };
            let next = f.cycle(&q, before.clone());
            println!("mitra: saw Factory::cycle (tip {}, stall {}) -> tip {}, stall {}", before.tip.hash, stall, next.tip.hash, next.stall);
            assert!(next.tip != before.tip || next.stall == before.stall + 1 || next.stop.is_some());
            if next.tip != before.tip {
                assert_eq!(next.stall, 0);
            }
        }
    }
}

#[test]
fn harness_failing_twice_stops_the_run_and_both_are_paid() {
    let w = world();
    let f = factory(&w, budget(), vec![fault("asleep"), fault("still asleep")], vec![], vec![]);
    let d = f.run(&request()).expect("a branch on the last commit");
    println!("mitra: saw stop {:?}, spent {:?}, log {:?}", d.report.stop, d.report.spent, d.report.log.lines);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert_eq!(d.report.spent, spent(10, 2));
    assert_eq!(d.report.log.lines, vec!["asleep".to_string(), "still asleep".into()]);
    assert_eq!(d.branch.tip, Revision::of("r0"));
}

#[test]
fn harness_failing_once_is_tried_again() {
    let w = world();
    let f = factory(
        &w,
        budget(),
        vec![fault("network lost"), says(false, "build"), says(true, "")],
        vec![work(Some("code explained"), "built")],
        vec![],
    );
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?}, spent {:?}, log {:?}", d.report.stop, d.report.spent, d.report.log.lines);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.spent, spent(45, 5));
    assert_eq!(d.report.log.lines[0], "network lost");
    let briefs = w.borrow().briefs.iter().filter(|(k, _)| *k == Role::Intuition).count();
    assert_eq!(briefs, 3, "the failed session was briefed again");
}

#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    let w = world();
    let b = Budget { tokens: 25, ..budget() };
    let f = factory(&w, b, vec![], vec![work(Some("a"), "a")], vec![work(Some("b"), "b")]);
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} with {} tokens of {}", d.report.stop, d.report.spent.tokens, b.tokens);
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(w.borrow().briefs.len(), 3);
    assert!(d.report.spent.tokens >= b.tokens && d.report.spent.tokens < b.tokens + 10);
}

#[test]
fn commit_failure_stops_the_run_as_git() {
    let w = world();
    let f = factory(&w, budget(), vec![], vec![work(Some("code"), "wrote")], vec![]);
    w.borrow_mut().commit = Err("disk full".into());
    let d = f.run(&request()).expect("a branch on the last commit");
    println!("mitra: saw stop {:?}, log {:?}", d.report.stop, d.report.log.lines);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Git));
    assert_eq!(d.report.log.lines, vec!["disk full".to_string()]);
    assert_eq!(d.branch.tip, Revision::of("r0"));
    assert_eq!(d.report.cycles, 1);
}

#[test]
fn done_said_on_failing_tests_goes_on() {
    let w = world();
    let f = factory(&w, Budget { cycles: 3, ..budget() }, vec![says(true, ""), says(true, ""), says(true, "")], vec![work(Some("failing"), "half")], vec![]);
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} after {} cycles, tests {:?}", d.report.stop, d.report.cycles, d.report.tests.counts());
    assert_ne!(d.report.stop, Stop::Done);
    assert_eq!(d.report.tests.failed, 1);
}

#[test]
fn verdict_done_only_held() {
    let held = Run { tests: Tests { run: 3, failed: 0, said: Log::default() }, tally: Tally { explained: 4, ..Tally::default() }, ..first_run() };
    let failing = Run { tests: Tests { run: 3, failed: 1, said: Log::default() }, ..held.clone() };
    let unexplained = Run { tally: Tally { unsupported: 1, ..held.tally.clone() }, ..held.clone() };
    for (name, w) in [("held", &held), ("failing", &failing), ("unexplained", &unexplained)] {
        for done in [false, true] {
            let next = Factory::verdict(w.clone(), done);
            println!("mitra: saw Factory::verdict ({name}, {done}) -> stop {}", show(&next.stop));
            assert!(next.stop == w.stop || (done && Judge::holds(&w.tests, &w.tally)));
        }
    }
    assert_eq!(Factory::verdict(held, true).stop, Some(Stop::Done));
}

#[test]
fn ended_told() {
    for s in [Stop::Done, Stop::OutOfBudget, Stop::Stalled, Stop::Failed(Failure::Harness), Stop::Failed(Failure::Git)] {
        let w = first_run();
        let next = Factory::ended(w.clone(), s);
        println!("mitra: saw Factory::ended (w, Stop::{}) -> stop {}, tip {}", s.name(), show(&next.stop), next.tip.hash);
        assert_eq!(next.stop, Some(s));
        assert_eq!(next.tip, w.tip);
    }
}

#[test]
fn search_is_told_intuitions_focus() {
    let (w, f) = done_run();
    f.run(&request()).expect("a branch");
    let briefs = w.borrow().briefs.clone();
    let search = &briefs.iter().find(|(k, _)| *k == Role::Search).expect("a search").1;
    let compress = &briefs.iter().find(|(k, _)| *k == Role::Compress).expect("a compress").1;
    let intuition = &briefs[0].1;
    println!("mitra: saw the search brief:\n{search}");
    assert!(search.contains("# Your role: Search") && search.contains("## Your focus\nbuild it all"));
    assert!(search.contains("build it in Rust"), "the ask");
    assert!(compress.contains("# Your role: Compress") && compress.contains("change r0..r1"), "what the search changed");
    assert!(intuition.contains("# Your role: Intuition") && intuition.contains("Tests: 0 run, 1 failed"));
    assert!(intuition.contains("VERDICT: done"));
    assert!(briefs[3].1.contains("cycle 1 Search"), "Intuition sees the last cycle's log");
}

#[test]
fn reported_shows() {
    let (_w, f) = done_run();
    let q = request();
    let last = Run { model: work_model(), log: Log::of("cycle 1 Search: done"), stop: Some(Stop::Done), ..first_run() };
    let p = f.reported(&q, &last);
    println!("mitra: saw Factory::reported (q, last) -> change {:?}, lost {:?}", p.change.text, p.lost);
    assert_eq!(p.input, q.model);
    assert_eq!(p.output, last.model);
    assert_eq!(p.change, f.git.diff(&q.model, &last.model));
    assert_eq!(p.lost, f.mitra.lost(&q.model, &last.model));
    assert_eq!(p.log, last.log);
    assert_eq!(p.stop, Stop::Done);
    assert_eq!(f.reported(&q, &Run { stop: None, ..last }).stop, Stop::OutOfBudget);
}

#[test]
fn failed_told() {
    let w = Run { spent: spent(7, 2), log: Log::of("before"), ..first_run() };
    for f in [Failure::Harness, Failure::Git] {
        let e = Fault { said: Log::of("it broke"), spent: spent(3, 1) };
        let next = Factory::failed(w.clone(), f, &e);
        println!("mitra: saw Factory::failed (w, Failure::{f:?}, e) -> stop {}, spent {:?}, log {:?}", show(&next.stop), next.spent, next.log.lines);
        assert_eq!(next.stop, Some(Stop::Failed(f)));
        assert_eq!(next.spent, Factory::add(w.spent, e.spent));
        assert_eq!(next.log, Factory::noted(&w.log, &e.said));
        assert_eq!(next.tip, w.tip);
    }
}

#[test]
fn the_report_traces_the_run() {
    let (w, f) = done_run();
    let d = f.run(&request()).expect("a branch");
    let r = &d.report;
    println!("mitra: saw the log:\n{}", r.log.text());
    assert_eq!(r.input, input_model());
    assert_eq!(r.output, work_model());
    assert_eq!(r.change.text, "diff /in /work");
    assert_eq!(r.lost.len(), 1);
    assert_eq!(r.log.lines.len(), 4, "a line per session");
    assert_eq!(
        r.log.lines[1],
        "cycle 1 Search: 10 tokens, 1 s; tests 3 run, 0 failed; mitra 5 explained, 0 assumed, 0 contradicted, 0 unsupported; size 14; built it all"
    );
    for (line, role) in r.log.lines.iter().zip(["cycle 1 Intuition:", "cycle 1 Search:", "cycle 1 Compress:", "cycle 2 Intuition:"]) {
        assert!(line.starts_with(role), "{line}");
    }
    assert_eq!(w.borrow().commits.len(), 2, "one commit for the one session that changed something");
}
