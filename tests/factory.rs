//! The factory's loop, on fake tools (tests/fakes).
//! Most measure no row Mitra reads: the reviews in `evidence.mitra` cite
//! them by name, and Mitra lists them (R004) only so they are not lost.
//! `// mitra: supports` goes above a test of an ensure only (else V009).

mod fakes;

use fakes::*;
use mitra_factory::*;

fn spent(tokens: i64, seconds: i64) -> Spent {
    Spent { tokens, seconds }
}

/// A world whose request commit `r0` holds `files`.
fn seeded(files: &str) -> Shared {
    let w = world();
    w.borrow_mut().files = files.into();
    w.borrow_mut().commits.push((Revision { hash: "r0".into() }, files.into()));
    w
}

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

// mitra: supports Factory::only_checked
#[test]
fn run_done_when_intuition_says_so_and_all_holds() {
    let (w, f) = done_run();
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} after {} cycles, tip {}", d.report.stop, d.report.cycles, d.branch.tip.hash);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(d.branch, Branch { name: "out".into(), from: Revision { hash: "base".into() }, tip: Revision { hash: "r1".into() } });
    assert_eq!(w.borrow().messages, vec!["factory: the request".to_string(), "factory: Search: built it all".into()]);
    assert_eq!(w.borrow().probed_before_session, Some(true));
    assert_eq!(d.report.spent, spent(40, 4));
    assert!(Judge::holds(&d.report.tests, &d.report.tally));
}

// mitra: supports Factory::robust
#[test]
fn run_stops_before_any_session_on_refused_model_environment_or_git() {
    for (which, failure) in [("check", Failure::ModelRefused), ("probe", Failure::Environment), ("start", Failure::Git)] {
        let (w, f) = done_run();
        {
            let mut w = w.borrow_mut();
            let e = Err(format!("{which} said no"));
            match which {
                "check" => w.check = e,
                "probe" => w.probe = e,
                _ => w.start = e,
            }
        }
        let r = f.run(&request()).expect_err("no branch");
        println!("mitra: saw {which} failing: stop {:?}, log {:?}", r.stop, r.log.lines);
        assert_eq!(r.stop, Stop::Failed(failure));
        assert_eq!(r.log, Log::of(&format!("{which} said no")));
        assert_eq!(r.cycles, 0);
        assert!(w.borrow().briefs.is_empty(), "no session started");
        assert_eq!(r.input, request().model);
    }
}

// mitra: supports Factory::robust
#[test]
fn branch_failure_is_a_git_failure() {
    let (w, f) = done_run();
    w.borrow_mut().branch = Err("push refused".into());
    let r = f.run(&request()).expect_err("no branch");
    println!("mitra: saw stop {:?}, last log line {:?}", r.stop, r.log.lines.last());
    assert_eq!(r.stop, Stop::Failed(Failure::Git));
    assert_eq!(r.log.lines.last().map(String::as_str), Some("push refused"));
    assert_eq!(r.cycles, 2);
}

// mitra: supports Factory::robust
#[test]
fn cycles_that_change_nothing_stall() {
    let w = world();
    let f = factory(&w, budget(), vec![], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} after {} cycles", d.report.stop, d.report.cycles);
    assert_eq!(d.report.stop, Stop::Stalled);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(d.report.log.lines.len(), 6);
    assert_eq!(w.borrow().messages, vec!["factory: the request".to_string()]);
    assert_eq!(d.branch.tip, Revision { hash: "r0".into() });
}

/// Cycles from several states: within budget or not, changing or not,
/// a harness failing.
fn cycles_seen() -> Vec<(Run, Run)> {
    let mut seen = vec![];
    let cases: Vec<(Budget, Run, Vec<Step>)> = vec![
        (budget(), state("", "r0", 0, 0, spent(0, 0)), vec![work(Some("code"), "built")]),
        (budget(), state("", "r0", 3, 1, spent(5, 5)), vec![]),
        (Budget { cycles: 3, ..budget() }, state("", "r0", 3, 0, spent(0, 0)), vec![]),
        (Budget { tokens: 10, ..budget() }, state("", "r0", 1, 0, spent(10, 0)), vec![]),
        (budget(), state("", "r0", 1, 2, spent(0, 0)), vec![]),
        (budget(), state("", "r0", 1, 0, spent(0, 0)), vec![fault("gone", 1), fault("gone again", 1)]),
        (Budget { tokens: 15, ..budget() }, state("", "r0", 0, 1, spent(0, 0)), vec![work(Some("more"), "built")]),
    ];
    for (b, before, search) in cases {
        let w = seeded("");
        let intuition = if search.iter().any(|s| matches!(s, Step::Fault { .. })) { search.clone() } else { vec![] };
        let search = if intuition.is_empty() { search } else { vec![] };
        let f = factory(&w, b, intuition, search, vec![]);
        let after = f.cycle(&request(), before.clone());
        println!(
            "mitra: saw cycle from (cycles {}, stall {}, tip {}) to (cycles {}, stall {}, tip {}, stop {:?})",
            before.cycles, before.stall, before.tip.hash, after.cycles, after.stall, after.tip.hash, after.stop
        );
        seen.push((before, after));
    }
    seen
}

// mitra: supports Factory::robust
#[test]
fn cycle_counted() {
    for (w, next) in cycles_seen() {
        assert!(next.cycles == w.cycles + 1 || (next.cycles == w.cycles && next.stop.is_some()), "{w:?} -> {next:?}");
    }
}

// mitra: supports Factory::robust
#[test]
fn cycle_stall_counted() {
    let seen = cycles_seen();
    assert!(seen.iter().any(|(w, n)| n.tip != w.tip && n.stall == 0), "a change resets the stall");
    assert!(seen.iter().any(|(w, n)| n.tip == w.tip && n.stall == w.stall + 1), "no change counts");
    for (w, next) in seen {
        assert!(next.tip != w.tip || next.stall == w.stall + 1 || next.stop.is_some(), "{w:?} -> {next:?}");
    }
}

// mitra: supports Factory::robust
#[test]
fn harness_failing_twice_stops_the_run_and_both_are_paid() {
    let w = world();
    let f = factory(&w, budget(), vec![fault("machine asleep", 5), fault("network lost", 7)], vec![], vec![]);
    let d = f.run(&request()).expect("a branch on the last commit");
    println!("mitra: saw stop {:?}, spent {:?}, log {:?}", d.report.stop, d.report.spent, d.report.log.lines);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert_eq!(d.report.spent, spent(12, 4));
    assert_eq!(d.report.log.lines, vec!["machine asleep".to_string(), "network lost".into()]);
    assert_eq!(w.borrow().briefs.len(), 2);
    assert_eq!(d.branch.tip, Revision { hash: "r0".into() });
}

// mitra: supports Factory::robust
#[test]
fn harness_failing_once_is_tried_again() {
    let w = world();
    let f = factory(&w, Budget { cycles: 1, ..budget() }, vec![fault("machine asleep", 5), says(false, "x")], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    let roles: Vec<Role> = w.borrow().briefs.iter().map(|(r, _)| *r).collect();
    println!("mitra: saw sessions {roles:?}, stop {:?}", d.report.stop);
    assert_eq!(roles, vec![Role::Intuition, Role::Intuition, Role::Search, Role::Compress]);
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(d.report.spent.tokens, 5 + 10 + 10 + 10);
    assert_eq!(d.report.log.lines[0], "machine asleep");
    // The second try is told the fault it follows.
    assert!(w.borrow().briefs[1].1.contains("machine asleep"));
}

// mitra: supports Factory::robust
#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    let w = world();
    let big = Step::Work { files: Some("code".into()), done: false, focus: "f".into(), summary: "costly".into(), tokens: 150, seconds: 1 };
    let f = factory(&w, Budget { tokens: 100, ..budget() }, vec![big], vec![], vec![]);
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?}, spent {:?}, {} sessions", d.report.stop, d.report.spent, w.borrow().briefs.len());
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(d.report.spent.tokens, 150);
    assert_eq!(w.borrow().briefs.len(), 1, "no session starts past the budget");
    assert_eq!(d.report.cycles, 1);
}

// mitra: supports Factory::robust
#[test]
fn faulted_paid() {
    for (before, cost) in [(spent(0, 0), spent(5, 2)), (spent(10, 3), spent(0, 7)), (spent(1, 1), spent(1, 1))] {
        let w = state("code", "r0", 1, 0, before);
        let e = Fault { said: Log::of("fault"), spent: cost };
        let next = Factory::faulted(w.clone(), &e);
        let sum = Factory::add(before, cost);
        println!(
            "mitra: row Factory::add (Spent {{ tokens: {}, seconds: {} }}, Spent {{ tokens: {}, seconds: {} }}) -> Spent {{ tokens: {}, seconds: {} }}",
            before.tokens, before.seconds, cost.tokens, cost.seconds, sum.tokens, sum.seconds
        );
        assert_eq!(next.spent, sum);
        assert_eq!(next.log, Factory::noted(&w.log, &e.said));
        assert_eq!(next.tip, w.tip);
    }
}

// mitra: supports Factory::robust
#[test]
fn commit_failure_stops_the_run_as_git() {
    let w = world();
    let f = factory(&w, budget(), vec![says(false, "build")], vec![work(Some("code"), "built")], vec![]);
    w.borrow_mut().commit_fails = true;
    let d = f.run(&request()).expect("a branch on the last commit");
    println!("mitra: saw stop {:?}, tip {}, log {:?}", d.report.stop, d.branch.tip.hash, d.report.log.lines);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Git));
    assert_eq!(d.branch.tip, Revision { hash: "r0".into() });
    assert_eq!(d.report.log.lines.last().map(String::as_str), Some("git commit failed"));
}

// mitra: supports Factory::only_checked
#[test]
fn done_said_on_failing_tests_goes_on() {
    let w = world();
    let f = factory(
        &w,
        budget(),
        vec![says(true, ""), says(true, ""), says(true, ""), says(true, "")],
        vec![work(Some("code broken explained"), "built, one test failing")],
        vec![],
    );
    let d = f.run(&request()).expect("a branch");
    println!("mitra: saw stop {:?} after {} cycles", d.report.stop, d.report.cycles);
    assert_ne!(d.report.stop, Stop::Done);
    assert_eq!(d.report.stop, Stop::Stalled);
}

// mitra: supports Factory::only_checked
#[test]
fn verdict_done_only_held() {
    for files in ["", "code", "code broken explained", "code explained"] {
        for done in [false, true] {
            let w = state(files, "r1", 1, 0, spent(0, 0));
            let next = Factory::verdict(w.clone(), done);
            println!("mitra: saw verdict on {files:?} said done {done}: stop {:?}", next.stop);
            assert!(next.stop == w.stop || (done && Judge::holds(&w.tests, &w.tally)));
            assert_eq!(next.stop == Some(Stop::Done), done && files == "code explained");
        }
    }
}

// mitra: supports Factory::robust
#[test]
fn ended_told() {
    for s in [Stop::Done, Stop::OutOfBudget, Stop::Stalled, Stop::Failed(Failure::Harness), Stop::Failed(Failure::Git)] {
        let w = state("code", "r3", 2, 1, spent(3, 4));
        let next = Factory::ended(w.clone(), s);
        println!("mitra: saw ended with {s:?}: stop {:?}, tip {}", next.stop, next.tip.hash);
        assert_eq!(next.stop, Some(s));
        assert_eq!(next.tip, w.tip);
        assert_eq!(Run { stop: None, ..next }, w);
    }
}

// mitra: supports Factory::focused
#[test]
fn search_is_told_intuitions_focus() {
    let (w, f) = done_run();
    f.run(&request()).expect("a branch");
    let briefs = w.borrow().briefs.clone();
    let of = |k: Role| briefs.iter().find(|(r, _)| *r == k).map(|(_, b)| b.clone()).unwrap();
    let (intuition, search, compress) = (of(Role::Intuition), of(Role::Search), of(Role::Compress));
    println!("mitra: saw the search told: {:?}", search.lines().skip_while(|l| !l.contains("Your focus")).nth(1));
    assert!(search.contains("## Your focus\nbuild it all"));
    for (b, role) in [(&intuition, "Intuition"), (&search, "Search"), (&compress, "Compress")] {
        assert!(b.contains(&format!("# Your role: {role}")), "{role} is told its role");
        assert!(b.contains("You are the ") && b.contains("Build the model in Rust."), "{role} is told its prompt and the ask");
        assert!(b.contains("src/factory.mitra") && b.contains("Cargo crate"), "{role} is told where things are");
    }
    assert!(intuition.contains("Tests: 0 run, 1 failed.") && intuition.contains("there is no Cargo.toml to build"));
    assert!(intuition.contains("Mitra: 2 explained, 0 assumed, 0 contradicted, 3 unsupported.") && intuition.contains("unsupported  A::b"));
    assert!(intuition.contains("VERDICT: done") && intuition.contains("FOCUS:"));
    assert!(compress.contains("change r0..r1"), "Compress is told what the search changed");
    // The second Intuition sees the last cycle's log.
    let second = briefs.iter().filter(|(r, _)| *r == Role::Intuition).nth(1).unwrap().1.clone();
    assert!(second.contains("cycle 1 Search: 10 tokens, 1 s;"));
}

// mitra: supports Factory::faithful
// mitra: supports Factory::traced
#[test]
fn reported_shows() {
    let w = seeded("");
    let f = factory(&w, budget(), vec![], vec![], vec![]);
    let q = request();
    for (files, stop) in [("code explained", Some(Stop::Done)), ("", None), ("code", Some(Stop::Stalled))] {
        let last = Run { stop, ..state(files, "r2", 3, 0, spent(30, 9)) };
        let p = f.reported(&q, &last);
        println!("mitra: saw report stop {:?}, change {:?}, lost {:?}", p.stop, p.change.text, p.lost);
        assert!(
            p.input == q.model
                && p.output == last.model
                && p.change == f.git.diff(&q.model, &last.model)
                && p.lost == f.mitra.lost(&q.model, &last.model)
                && p.log == last.log
        );
        assert_eq!(p.stop, stop.unwrap_or(Stop::OutOfBudget));
        assert_eq!((p.cycles, p.spent, &p.tests, &p.tally), (last.cycles, last.spent, &last.tests, &last.tally));
    }
}

// mitra: supports Factory::robust
#[test]
fn failed_told() {
    for f in [Failure::Harness, Failure::Git, Failure::Environment, Failure::ModelRefused] {
        let w = state("code", "r1", 1, 0, spent(4, 4));
        let e = Fault { said: Log::of("it broke"), spent: spent(2, 3) };
        let next = Factory::failed(w.clone(), f, &e);
        println!("mitra: saw failed {f:?}: stop {:?}, spent {:?}", next.stop, next.spent);
        assert!(
            next.stop == Some(Stop::Failed(f))
                && next.spent == Factory::add(w.spent, e.spent)
                && next.log == Factory::noted(&w.log, &e.said)
                && next.tip == w.tip
        );
    }
}

// mitra: supports Factory::traced
#[test]
fn the_report_traces_the_run() {
    let (w, f) = done_run();
    let q = request();
    let d = f.run(&q).expect("a branch");
    let r = &d.report;
    for l in &r.log.lines {
        println!("mitra: saw log {l}");
    }
    assert_eq!(r.input, q.model);
    assert_eq!(r.output, model_of("code explained"));
    assert_eq!(r.change, Diff { text: "diff model: model:code explained".into() });
    assert_eq!(r.lost.len(), 1);
    let starts = ["cycle 1 Intuition: 10 tokens, 1 s;", "cycle 1 Search: 10 tokens, 1 s;", "cycle 1 Compress: 10 tokens, 1 s;", "cycle 2 Intuition: 10 tokens, 1 s;"];
    assert_eq!(r.log.lines.len(), starts.len());
    for (l, s) in r.log.lines.iter().zip(starts) {
        assert!(l.starts_with(s), "{l}");
    }
    assert!(r.log.lines[1].contains("tests 3 run, 0 failed; mitra 5 explained, 0 assumed, 0 contradicted, 0 unsupported; size 14; built it all"));
    // Only the session that changed something is a commit.
    assert_eq!(w.borrow().messages.len(), 2);
}
