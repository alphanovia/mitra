//! Factory (src/factory.mitra), on fake tools (tests/fakes). Each test
//! here is seen by a review in evidence.mitra.
//! Each prints the rows it saw (tests/rows).

mod fakes;
mod rows;

use fakes::*;
use rows::row;
use mitra_factory::factory::{add, ended, failed, verdict, Factory};
use mitra_factory::model::*;

/// A run of `f` on `q`, its row printed.
fn run(f: &Factory, q: &Request) -> Result<Delivery, Report> {
    let r = f.run(q);
    row("Factory::run", &[f, q], &r);
    r
}

/// The roles of the sessions that ran, in order.
fn roles(w: &Shared) -> Vec<Role> {
    w.borrow().briefs.iter().map(|(k, _)| *k).collect()
}

#[test]
fn run_done_when_intuition_says_so_and_all_holds() {
    let (f, w) = factory(
        budget(5, 10_000, 3),
        vec![session(false, 0, 1, 0, false), session(true, 2, 0, 0, false)],
        vec![session(false, 2, 0, 0, true)],
        vec![session(false, 2, 0, 0, true)],
    );
    let d = run(&f, &request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2, "done in the second cycle's Intuition: that cycle started, so it counts");
    assert_eq!(roles(&w), [Role::Intuition, Role::Search, Role::Compress, Role::Intuition]);
    assert_eq!(w.borrow().events[..3], ["check", "probe 3", "start"]);
    assert_eq!(w.borrow().events.last().unwrap(), "branch");
    assert_eq!(d.branch, Branch { name: "out".into(), from: Revision { hash: "r0".into() }, tip: Revision { hash: "c2".into() } });
    assert_eq!(d.report.spent, Spent { tokens: 40, seconds: 4 });
}

#[test]
fn run_stops_before_any_session_on_refused_model_environment_or_git() {
    let cases: [(fn(&mut fakes::World), Failure); 3] = [
        (|w| w.refuse = true, Failure::ModelRefused),
        (|w| w.no_machine = true, Failure::Environment),
        (|w| w.fail_start = true, Failure::Git),
    ];
    for (set, want) in cases {
        let (f, w) = factory(budget(5, 10_000, 3), vec![], vec![], vec![]);
        set(&mut w.borrow_mut());
        let r = run(&f, &request()).expect_err("no branch");
        assert_eq!(r.stop, Stop::Failed(want));
        assert!(!r.log.lines.is_empty(), "the report says why");
        assert_eq!(r.cycles, 0);
        assert!(roles(&w).is_empty(), "no session ran");
        assert!(!w.borrow().events.contains(&"branch".to_string()));
    }
}

#[test]
fn branch_failure_is_a_git_failure() {
    let (f, w) = factory(budget(1, 10_000, 3), vec![], vec![], vec![]);
    w.borrow_mut().fail_branch = true;
    let (q, tip) = (request(), Revision { hash: "r1".into() });
    let r = f.cycles(&q, tip.clone());
    row("Factory::cycles", &[&f, &q, &tip], &r);
    let r = r.expect_err("no branch");
    assert_eq!(r.stop, Stop::Failed(Failure::Git));
    assert_eq!(r.log.lines.last().unwrap(), "cannot push");
    assert_eq!(r.cycles, 1);
}

#[test]
fn cycles_that_change_nothing_stall() {
    let (f, w) = factory(budget(10, 1_000_000, 2), vec![], vec![session(false, 1, 0, 0, true)], vec![]);
    let d = run(&f, &request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Stalled);
    assert_eq!(d.report.cycles, 3, "one cycle that changed something, then two that did not");
    assert_eq!(w.borrow().commits.len(), 1);
}

/// Each cycle a run went through: the state before and after.
/// Each is printed as a row of `Factory::cycle`.
fn cycles_seen() -> Vec<(Run, Run)> {
    let mut out = vec![];
    for (b, i, s) in [
        (budget(4, 1_000_000, 2), vec![], vec![session(false, 1, 0, 0, true)]),
        (budget(4, 25, 9), vec![], vec![session(false, 1, 0, 0, true)]),
        (budget(4, 1_000_000, 9), vec![session(false, 1, 0, 0, false), fault("down", 1, 1), fault("down", 1, 1)], vec![]),
        (budget(4, 1_000_000, 9), vec![session(true, 1, 0, 0, true)], vec![]),
    ] {
        let (f, _) = factory(b, i, s, vec![]);
        let q = request();
        let mut w = Run { model: q.model.clone(), tip: Revision { hash: "r1".into() }, ..Run::default() };
        while w.stop.is_none() {
            let next = f.cycle(&q, w.clone());
            row("Factory::cycle", &[&f, &q, &w], &next);
            out.push((w, next.clone()));
            w = next;
        }
    }
    out
}

#[test]
fn cycle_counted() {
    for (w, next) in cycles_seen() {
        assert!(next.cycles == w.cycles + 1 || (next.cycles == w.cycles && next.stop.is_some()));
    }
}

#[test]
fn cycle_stall_counted() {
    for (w, next) in cycles_seen() {
        assert!(next.tip != w.tip || next.stall == w.stall + 1 || next.stop.is_some());
    }
}

#[test]
fn harness_failing_twice_stops_the_run_and_both_are_paid() {
    let (f, w) = factory(budget(5, 10_000, 3), vec![fault("asleep", 3, 7), fault("still asleep", 4, 8)], vec![], vec![]);
    let d = run(&f, &request()).expect("a branch on the last commit");
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert_eq!(d.report.spent, Spent { tokens: 7, seconds: 15 });
    assert_eq!(d.report.log.lines, ["asleep", "still asleep"]);
    assert_eq!(d.branch.tip, Revision { hash: "r1".into() });
    assert_eq!(roles(&w), [Role::Intuition, Role::Intuition]);
}

#[test]
fn harness_failing_once_is_tried_again() {
    let (f, w) = factory(budget(5, 10_000, 3), vec![fault("asleep", 3, 7), session(true, 1, 0, 0, false)], vec![], vec![]);
    let d = run(&f, &request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.spent, Spent { tokens: 13, seconds: 8 });
    assert_eq!(d.report.log.lines[0], "asleep");
    assert!(d.report.log.lines[1].starts_with("cycle 1 Intuition: 10 tokens, 1 s;"));
    assert_eq!(roles(&w), [Role::Intuition, Role::Intuition]);
}

#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    // Each session spends 10 tokens: past 25 after the third, none starts.
    let (f, w) = factory(budget(10, 25, 9), vec![], vec![], vec![]);
    let d = run(&f, &request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(roles(&w).len(), 3);
    assert_eq!(d.report.spent.tokens, 30);
    assert!(d.report.spent.tokens < 25 + 10);
}

#[test]
fn commit_failure_stops_the_run_as_git() {
    let (f, w) = factory(budget(5, 10_000, 3), vec![session(false, 1, 0, 0, true)], vec![], vec![]);
    w.borrow_mut().fail_commit = true;
    let d = run(&f, &request()).expect("a branch on the request's commit");
    assert_eq!(d.report.stop, Stop::Failed(Failure::Git));
    assert_eq!(d.report.log.lines, ["cannot commit"]);
    assert_eq!(d.branch.tip, Revision { hash: "r1".into() });
    assert_eq!(roles(&w), [Role::Intuition]);
}

#[test]
fn done_said_on_failing_tests_goes_on() {
    let (f, w) = factory(
        budget(2, 10_000, 9),
        vec![session(true, 2, 1, 0, false), session(true, 2, 0, 3, false)],
        vec![],
        vec![],
    );
    let d = run(&f, &request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::OutOfBudget, "done said, but tests failed then Mitra left items unsupported");
    assert_eq!(roles(&w).len(), 6);
    assert!(d.report.log.lines[0].contains("says done"));
}

#[test]
fn verdict_done_only_held() {
    for (run, failed, unsupported) in [(0, 0, 0), (2, 0, 0), (2, 1, 0), (2, 0, 1)] {
        for done in [false, true] {
            let w = Run {
                tests: Tests { run, failed, said: Log::default() },
                tally: Tally { explained: 1, unsupported, ..Tally::default() },
                ..Run::default()
            };
            let next = verdict(w.clone(), done);
            row("Factory::verdict", &[&w, &done], &next);
            let held = mitra_factory::judge::holds(&w.tests, &w.tally);
            assert!(next.stop == w.stop || (done && held));
            assert_eq!(next.stop == Some(Stop::Done), done && held);
        }
    }
}

#[test]
fn ended_told() {
    for s in [Stop::Done, Stop::OutOfBudget, Stop::Stalled, Stop::Failed(Failure::Harness), Stop::Failed(Failure::Git)] {
        let w = Run { tip: Revision { hash: "t".into() }, ..Run::default() };
        let next = ended(w.clone(), s);
        row("Factory::ended", &[&w, &s], &next);
        assert!(next.stop == Some(s) && next.tip == w.tip);
    }
}

#[test]
fn failed_told() {
    let w = Run { tip: Revision { hash: "t".into() }, spent: Spent { tokens: 5, seconds: 6 }, log: Log::of("before"), ..Run::default() };
    for f in [Failure::Harness, Failure::Git] {
        let e = Fault { said: Log::of("it broke"), spent: Spent { tokens: 1, seconds: 2 } };
        let next = failed(w.clone(), f, &e);
        row("Factory::failed", &[&w, &f, &e], &next);
        row("Factory::add", &[&w.spent, &e.spent], &add(w.spent, e.spent));
        assert_eq!(next.stop, Some(Stop::Failed(f)));
        assert_eq!(next.spent, Spent { tokens: 6, seconds: 8 });
        assert_eq!(next.log.lines, ["before", "it broke"]);
        assert_eq!(next.tip, w.tip);
    }
}

#[test]
fn search_is_told_intuitions_focus() {
    let mut i = session(false, 0, 1, 2, false);
    if let Ok(x) = &mut i.result {
        x.focus = Focus { text: "build the Judge".into() };
    }
    let (f, w) = factory(budget(1, 10_000, 3), vec![i], vec![session(false, 1, 0, 0, true)], vec![]);
    run(&f, &request()).expect("a branch");
    let briefs = w.borrow().briefs.clone();
    let [(_, intuition), (_, search), (_, compress)] = &briefs[..] else { panic!("three sessions: {briefs:?}") };
    for (b, role) in [(intuition, "Intuition"), (search, "Search"), (compress, "Compress")] {
        assert!(b.contains(&format!("# Your role: {role}")) && b.contains(&format!("You are the {role}.")) && b.contains("the ask"));
        assert!(b.contains("m.mitra") && b.contains("evidence.mitra"));
    }
    assert!(intuition.contains("Tests: ") && intuition.contains("Mitra: ") && intuition.contains("VERDICT: done"));
    assert!(search.contains("## Your focus\nbuild the Judge"));
    assert!(search.contains("Tests: 0 run, 1 failed.") && search.contains("2 unsupported"));
    assert!(compress.contains("## What the last search changed") && compress.contains("r1..c1"));
}

#[test]
fn reported_shows() {
    let (f, _) = factory(budget(1, 10, 1), vec![], vec![], vec![]);
    let q = request();
    for stop in [None, Some(Stop::Done), Some(Stop::Stalled)] {
        let last = Run { model: model("ensure other: \"y\";"), cycles: 2, log: Log::of("a\nb"), stop, ..Run::default() };
        let p = f.reported(&q, &last);
        row("Factory::reported", &[&q, &last], &p);
        assert_eq!(p.input, q.model);
        assert_eq!(p.output, last.model);
        assert_eq!(p.change, mitra_factory::world::diff(&q.model, &last.model));
        assert_eq!(p.lost, mitra_factory::world::lost(&q.model, &last.model));
        assert_eq!(p.log, last.log);
        assert_eq!(p.stop, stop.unwrap_or(Stop::OutOfBudget));
        assert_eq!(p.lost.len(), 1);
        assert!(p.change.text.contains("-subject A { ensure e: \"x\"; }"));
    }
}

#[test]
fn the_report_traces_the_run() {
    let (f, w) = factory(
        budget(3, 10_000, 3),
        vec![session(false, 0, 1, 0, false), session(true, 3, 0, 0, false)],
        vec![session(false, 3, 0, 0, true)],
        vec![session(false, 3, 0, 0, false)],
    );
    let d = run(&f, &request()).expect("a branch");
    let lines = &d.report.log.lines;
    assert_eq!(lines.len(), 4, "a line per session: {lines:?}");
    for (l, role) in lines.iter().zip(["Intuition", "Search", "Compress", "Intuition"]) {
        assert!(l.starts_with("cycle ") && l.contains(&format!(" {role}: 10 tokens, 1 s;")), "{l}");
        assert!(l.contains("tests ") && l.contains("explained") && l.contains("size "), "{l}");
    }
    assert!(lines[1].starts_with("cycle 1 Search") && lines[1].ends_with("changed things"));
    assert!(lines[3].starts_with("cycle 2 Intuition") && lines[3].contains("says done"));
    assert_eq!(d.report.input, request().model);
    assert_eq!(w.borrow().commits, [(Role::Search, "changed things".to_string())], "only the session that changed something is a commit");
}
