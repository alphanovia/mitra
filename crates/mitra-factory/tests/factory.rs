//! The factory's loop (factory.mitra), on fake tools (tests/fakes): exact
//! values, in milliseconds. The real tools run end to end in
//! tests/scenarios.rs.

mod fakes;

use fakes::*;
use mitra_factory::factory::{counted, verdict};
use mitra_factory::vocabulary::*;

/// The roles of the sessions that ran, in order.
fn roles(w: &Shared) -> Vec<Role> {
    w.borrow().briefs.iter().map(|(k, _)| *k).collect()
}

fn state(tip: &str) -> Run {
    Run {
        model: request().model,
        tree: Tree::default(),
        tip: Revision(tip.into()),
        tests: Tests::default(),
        tally: Tally::default(),
        size: 0,
        cycles: 0,
        stall: 0,
        spent: Spent::default(),
        focus: Focus::default(),
        last: Diff::default(),
        stop: None,
        log: Log::default(),
    }
}

// mitra: supports Factory::only_checked
// mitra: supports Factory::traced
#[test]
fn done_when_intuition_says_so_and_all_holds() {
    let (f, w) = factory(
        budget(5, 10_000, 3),
        vec![session(false, Says { failed: 1, ..Says::default() }, false), session(true, passing(), false)],
        vec![session(false, passing(), true)],
        vec![session(false, passing(), true)],
    );
    let d = f.run(&request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2, "done in the second cycle's Intuition: that cycle started, so it counts");
    assert_eq!(roles(&w), [Role::Intuition, Role::Search, Role::Compress, Role::Intuition]);
    assert_eq!(w.borrow().events[..3], ["probe 3", "check", "start"], "the machine before the model: mitra missing is the machine's fault");
    assert_eq!(w.borrow().events.last().unwrap(), "branch");
    assert_eq!(d.branch, Branch { name: "out".into(), from: Revision("r0".into()), tip: Revision("c2".into()) });
    assert_eq!(d.report.spent, Spent { tokens: 40, seconds: 4 });
}

// mitra: supports Factory::only_checked
#[test]
fn advice_does_not_block_done() {
    let advice = Says { unsupported: 5, ..passing() };
    let (f, _) = factory(budget(5, 10_000, 3), vec![session(true, advice, false)], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.tally.unsupported, 5);
}

// mitra: supports Factory::only_checked
#[test]
fn a_done_said_on_what_blocks_goes_on() {
    let blocks = [
        Says { run: 0, ..passing() },
        Says { failed: 1, ..passing() },
        Says { lint: 1, ..passing() },
        Says { contradicted: 1, ..passing() },
        Says { unmeasured: 1, ..passing() },
    ];
    for b in blocks {
        let (f, w) = factory(budget(1, 10_000, 9), vec![session(true, b, false)], vec![], vec![]);
        let d = f.run(&request()).expect("a branch");
        assert_eq!(d.report.stop, Stop::OutOfBudget);
        assert!(d.report.log.0[0].contains("says done"));
        assert_eq!(roles(&w).len(), 3, "the cycle goes on to Search and Compress");
    }
}

#[test]
fn verdict_done_only_held() {
    for (t, y, done, want) in [
        (Tests { run: 2, ..Tests::default() }, Tally { assumed: 3, ..Tally::default() }, true, Some(Stop::Done)),
        (Tests { run: 2, ..Tests::default() }, Tally::default(), false, None),
        (Tests { run: 2, lint: 1, ..Tests::default() }, Tally::default(), true, None),
        (Tests { run: 2, ..Tests::default() }, Tally { unmeasured: 1, ..Tally::default() }, true, None),
    ] {
        let w = Run { tests: t, tally: y, ..state("t") };
        assert_eq!(verdict(w, done).stop, want);
    }
}

// mitra: supports Factory::robust
#[test]
fn a_refused_model_a_machine_not_ready_or_git_stop_before_any_session() {
    /// What breaks, and the failure it gives.
    type Case = (fn(&mut World), Failure);
    let cases: [Case; 3] =
        [(|w| w.refuse = true, Failure::ModelRefused), (|w| w.no_machine = true, Failure::Environment), (|w| w.fail_start = true, Failure::Git)];
    for (set, want) in cases {
        let (f, w) = factory(budget(5, 10_000, 3), vec![], vec![], vec![]);
        set(&mut w.borrow_mut());
        let r = f.run(&request()).expect_err("no branch");
        assert_eq!(r.stop, Stop::Failed(want));
        assert!(!r.log.0.is_empty(), "the report says why");
        assert_eq!(r.cycles, 0);
        assert!(roles(&w).is_empty(), "no session ran");
        assert!(!w.borrow().events.contains(&"branch".to_string()));
    }
}

// mitra: supports Factory::robust
#[test]
fn a_branch_that_cannot_be_pushed_is_a_git_failure() {
    let (f, w) = factory(budget(1, 10_000, 3), vec![], vec![], vec![]);
    w.borrow_mut().fail_branch = true;
    let r = f.cycles(&request(), Revision("r1".into())).expect_err("no branch");
    assert_eq!(r.stop, Stop::Failed(Failure::Git));
    assert_eq!(r.log.0.last().unwrap(), "cannot push");
    assert_eq!(r.cycles, 1);
}

// mitra: supports Factory::robust
#[test]
fn a_commit_that_fails_stops_the_run_as_git() {
    let (f, w) = factory(budget(5, 10_000, 3), vec![session(false, passing(), true)], vec![], vec![]);
    w.borrow_mut().fail_commit = true;
    let d = f.run(&request()).expect("a branch on the request's commit");
    assert_eq!(d.report.stop, Stop::Failed(Failure::Git));
    assert_eq!(d.report.log.0, ["cannot commit"]);
    assert_eq!(d.branch.tip, Revision("r1".into()));
    assert_eq!(roles(&w), [Role::Intuition]);
}

// mitra: supports Factory::robust
#[test]
fn cycles_that_change_nothing_stall() {
    let (f, w) = factory(budget(10, 1_000_000, 2), vec![], vec![session(false, passing(), true)], vec![]);
    let d = f.run(&request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Stalled);
    assert_eq!(d.report.cycles, 3, "one cycle that changed something, then two that did not");
    assert_eq!(w.borrow().commits.len(), 1);
}

// mitra: supports Factory::robust
#[test]
fn a_harness_failing_twice_stops_the_run_and_both_are_paid() {
    let (f, w) = factory(budget(5, 10_000, 3), vec![fault("asleep", 3, 7), fault("still asleep", 4, 8)], vec![], vec![]);
    let d = f.run(&request()).expect("a branch on the last commit");
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert_eq!(d.report.spent, Spent { tokens: 7, seconds: 15 });
    assert_eq!(d.report.log.0, ["asleep", "still asleep"]);
    assert_eq!(d.branch.tip, Revision("r1".into()));
    assert_eq!(roles(&w), [Role::Intuition, Role::Intuition]);
}

// mitra: supports Factory::robust
#[test]
fn a_harness_failing_once_is_tried_again() {
    let (f, w) = factory(budget(5, 10_000, 3), vec![fault("asleep", 3, 7), session(true, passing(), false)], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.spent, Spent { tokens: 13, seconds: 8 });
    assert_eq!(d.report.log.0[0], "asleep");
    assert!(d.report.log.0[1].starts_with("cycle 1 Intuition: 10 tokens, 1 s;"));
    assert_eq!(roles(&w), [Role::Intuition, Role::Intuition]);
}

// mitra: supports Factory::robust
#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    // Each session spends 10 tokens: past 25 after the third, none starts.
    let (f, w) = factory(budget(10, 25, 9), vec![], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(roles(&w).len(), 3);
    assert_eq!(d.report.spent.tokens, 30);
}

// mitra: supports Factory::robust
#[test]
fn a_cycle_is_counted_and_one_that_changed_nothing_stalls() {
    let after = |tip: &str| Run { cycles: 7, ..state(tip) };
    let before = Run { cycles: 2, stall: 1, ..state("t") };
    let same = counted(&before, after("t"));
    assert_eq!((same.cycles, same.stall), (3, 2));
    let moved = counted(&before, after("u"));
    assert_eq!((moved.cycles, moved.stall), (3, 0));
}

// mitra: supports Factory::focused
// mitra: supports Briefing::told
// mitra: supports Briefing::guided
#[test]
fn each_role_is_told_its_state_and_the_asks_guide() {
    let mut i = session(false, Says { failed: 1, unsupported: 2, ..Says::default() }, false);
    if let Ok(x) = &mut i.result {
        x.focus = Focus("build the Judge".into());
    }
    let (f, w) = factory(budget(1, 10_000, 3), vec![i], vec![session(false, passing(), true)], vec![]);
    f.run(&request()).expect("a branch");
    let briefs = w.borrow().briefs.clone();
    let [(_, intuition), (_, search), (_, compress)] = &briefs[..] else { panic!("three sessions: {briefs:?}") };
    for (b, role) in [(intuition, "Intuition"), (search, "Search"), (compress, "Compress")] {
        assert!(b.contains(&format!("# Your role: {role}")) && b.contains(&format!("You are the {role}.")) && b.contains("the ask"));
        assert!(b.contains("m.mitra") && b.contains("evidence.mitra"));
        assert!(b.contains("what blocks done, what is advice") && b.contains("X021") && b.contains("X012"), "the asks guide");
    }
    assert!(intuition.contains("VERDICT: done"));
    assert!(search.contains("## Your focus\nbuild the Judge"));
    assert!(search.contains("Tests: 0 run, 1 failed; static checks failed: 0.") && search.contains("2 unsupported"));
    assert!(compress.contains("## What the last search changed") && compress.contains("r1..c1"));
}

// mitra: supports Factory::traced
#[test]
fn the_report_traces_the_run() {
    let (f, w) = factory(
        budget(3, 10_000, 3),
        vec![session(false, Says { failed: 1, ..Says::default() }, false), session(true, passing(), false)],
        vec![session(false, passing(), true)],
        vec![session(false, passing(), false)],
    );
    let d = f.run(&request()).expect("a branch");
    let lines = &d.report.log.0;
    assert_eq!(lines.len(), 4, "a line per session: {lines:?}");
    for (l, role) in lines.iter().zip(["Intuition", "Search", "Compress", "Intuition"]) {
        assert!(l.starts_with("cycle ") && l.contains(&format!(" {role}: 10 tokens, 1 s;")), "{l}");
        assert!(l.contains("checks failed") && l.contains("unmeasured") && l.contains("size "), "{l}");
    }
    assert!(lines[1].starts_with("cycle 1 Search") && lines[1].ends_with("changed things"));
    assert!(lines[3].starts_with("cycle 2 Intuition") && lines[3].contains("says done"));
    assert_eq!(d.report.input, request().model);
    assert_eq!(w.borrow().commits, ["factory: Search: changed things"], "only the session that changed something is a commit");
}
