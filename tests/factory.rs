mod fakes;

use fakes::*;
use mitra_factory::judge::holds;
use mitra_factory::*;

fn stop_of(r: &Result<Delivery, Report>) -> Stop {
    match r {
        Ok(d) => d.report.stop,
        Err(r) => r.stop,
    }
}

// ---- The flow, end to end, with fake tools.

#[test]
fn run_done_when_intuition_says_so_and_all_holds() {
    let git = FakeGit::default();
    let f = plain(git.clone(), budget());
    let r = f.run(&request("model"));
    let d = r.expect("a branch");
    println!("mitra: row Factory::run (plain) -> {:?} after {} cycles", d.report.stop, d.report.cycles);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.cycles, 2);
    assert_eq!(d.branch.name, "out");
    assert_eq!(d.branch.from, Revision::new("r0"));
    assert_eq!(d.branch.tip, Revision::new("r4"));
    assert_eq!(d.report.spent, Spent { tokens: 40, seconds: 4 });
    assert!(holds(&d.report.tests, &d.report.tally));
    let lines = d.report.log.lines();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].starts_with("cycle 1 Intuition: 10 tokens, 1 s;"), "{}", lines[0]);
    assert!(lines[1].starts_with("cycle 1 Search: 10 tokens, 1 s;"));
    assert!(lines[2].starts_with("cycle 1 Compress:"));
    assert!(lines[3].starts_with("cycle 2 Intuition:"));
    assert_eq!(git.0.borrow().made, 4);
}

#[test]
fn run_stops_before_any_session_on_refused_model_environment_or_git() {
    let r = plain(FakeGit::default(), budget()).run(&request(""));
    println!("mitra: row Factory::run (empty model) -> {:?}", stop_of(&r));
    assert_eq!(r.unwrap_err().stop, Stop::Failed(Failure::ModelRefused));

    let f = alike(session(GOOD, true, 1), FakeGit::default(), budget(), false);
    let r = f.run(&request("model"));
    println!("mitra: row Factory::run (machine not ready) -> {:?}", stop_of(&r));
    assert_eq!(r.unwrap_err().stop, Stop::Failed(Failure::Environment));

    let git = FakeGit::default();
    git.0.borrow_mut().start_fails = true;
    let r = plain(git, budget()).run(&request("model"));
    println!("mitra: row Factory::run (git start fails) -> {:?}", stop_of(&r));
    let rep = r.unwrap_err();
    assert_eq!(rep.stop, Stop::Failed(Failure::Git));
    assert_eq!(rep.log, Log::new("git: clone failed"));
}

#[test]
fn branch_failure_is_a_git_failure() {
    let git = FakeGit::default();
    git.0.borrow_mut().branch_fails = true;
    let r = plain(git, budget()).run(&request("model"));
    println!("mitra: row Factory::cycles (branch fails) -> {:?}", stop_of(&r));
    let rep = r.unwrap_err();
    assert_eq!(rep.stop, Stop::Failed(Failure::Git));
    assert!(rep.log.0.ends_with("git: branch failed"));
}

#[test]
fn done_said_on_failing_tests_goes_on() {
    // Intuition always says done, but nobody writes the good tree.
    let f = factory(
        FakeCoder::new(vec![], session("", true, 1)),
        FakeCoder::new(vec![], session("", false, 1)),
        FakeCoder::new(vec![], session("", false, 1)),
        FakeGit::default(),
        Budget { cycles: 3, ..budget() },
        true,
    );
    let r = f.run(&request("model")).unwrap();
    println!("mitra: row Factory::run (done said, never held) -> {:?}", r.report.stop);
    assert_eq!(r.report.stop, Stop::OutOfBudget);
    assert_eq!(r.report.cycles, 3);
}

#[test]
fn harness_failing_twice_stops_the_run_and_both_are_paid() {
    let f = factory(
        FakeCoder::new(vec![fault(7), fault(5)], session(GOOD, true, 1)),
        FakeCoder::new(vec![], session(GOOD, false, 1)),
        FakeCoder::new(vec![], session(GOOD, false, 1)),
        FakeGit::default(),
        budget(),
        true,
    );
    let d = f.run(&request("model")).unwrap();
    println!("mitra: row Factory::run (harness fails twice) -> {:?}, spent {:?}", d.report.stop, d.report.spent);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Harness));
    assert_eq!(d.report.spent, Spent { tokens: 12, seconds: 4 });
    assert_eq!(d.report.log.lines(), vec!["harness: lost", "harness: lost"]);
}

#[test]
fn harness_failing_once_is_tried_again() {
    let f = factory(
        FakeCoder::new(vec![fault(7)], session(GOOD, true, 1)),
        FakeCoder::new(vec![], session(GOOD, false, 1)),
        FakeCoder::new(vec![], session(GOOD, false, 1)),
        FakeGit::default(),
        budget(),
        true,
    );
    let d = f.run(&request("model")).unwrap();
    println!("mitra: row Factory::run (harness fails once) -> {:?}", d.report.stop);
    assert_eq!(d.report.stop, Stop::Done);
    assert_eq!(d.report.spent.tokens, 8);
}

#[test]
fn commit_failure_stops_the_run_as_git() {
    let git = FakeGit::default();
    git.0.borrow_mut().commits = vec![Commit::New, Commit::Fail].into();
    let d = plain(git, budget()).run(&request("model")).unwrap();
    println!("mitra: row Factory::run (commit fails) -> {:?}", d.report.stop);
    assert_eq!(d.report.stop, Stop::Failed(Failure::Git));
    assert_eq!(d.report.cycles, 1);
}

#[test]
fn cycles_that_change_nothing_stall() {
    let git = FakeGit::default();
    git.0.borrow_mut().commits = std::iter::repeat(Commit::Same).take(100).collect();
    let d = plain(git, budget()).run(&request("model")).unwrap();
    println!("mitra: row Factory::run (nothing changes) -> {:?} after {}", d.report.stop, d.report.cycles);
    // The plain Intuition says done in cycle 2 on a good tree; the stall
    // (2) is reached first only if done never holds: check it did.
    assert_eq!(d.report.stop, Stop::Done);

    let git = FakeGit::default();
    git.0.borrow_mut().commits = std::iter::repeat(Commit::Same).take(100).collect();
    let f = alike(session("", false, 1), git, budget(), true);
    let d = f.run(&request("model")).unwrap();
    println!("mitra: row Factory::run (nothing changes, never done) -> {:?} after {}", d.report.stop, d.report.cycles);
    assert_eq!(d.report.stop, Stop::Stalled);
    assert_eq!(d.report.cycles, 2);
}

#[test]
fn tokens_pass_the_budget_by_one_session_at_most() {
    let f = alike(session("", false, 30), FakeGit::default(), Budget { tokens: 100, ..budget() }, true);
    let d = f.run(&request("model")).unwrap();
    println!("mitra: row Factory::run (tokens 100, 30 a session) -> {:?}, spent {:?}", d.report.stop, d.report.spent);
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert_eq!(d.report.spent.tokens, 120);
    assert_eq!(d.report.cycles, 2);
}

#[test]
fn search_is_told_intuitions_focus() {
    let f = plain(FakeGit::default(), budget());
    let _ = f.run(&request("model")).unwrap();
    let w = Run {
        model: Model::new("m"), tree: Tree::default(), tip: Revision::new("r"),
        tests: Tests { run: 4, failed: 1, said: Log::new("test parse_fails ... FAILED") },
        tally: Tally { explained: 6, assumed: 2, contradicted: 1, unsupported: 3, said: Log::new("unsupported  P::parse") },
        size: 0, cycles: 0, stall: 0, spent: Spent::default(),
        focus: Focus::new("the parser"), last: Diff::new("+fn parse"), stop: None,
        log: Log::new("cycle 1 Search: 9 tokens, 1 s; the lexer"),
    };
    let q = request("model");
    let s = f.brief(&q, Role::Search, &w);
    let c = f.brief(&q, Role::Compress, &w);
    let i = f.brief(&q, Role::Intuition, &w);
    for (k, b) in [(Role::Intuition, &i), (Role::Search, &s), (Role::Compress, &c)] {
        let role = format!("# Your role: {k:?}");
        let own = b.0.contains(&role) && b.0.contains(f.agent(k).prompt.as_str()) && b.0.contains("in Rust");
        let others = Role::ALL.iter().filter(|o| **o != k).any(|o| b.0.contains(&format!("# Your role: {o:?}")));
        println!("mitra: row Factory::brief ({k:?}) -> its role, prompt and ask: {own}; another role: {others}");
        assert!(own && !others && b.0.contains("SUMMARY:"));
    }
    println!("mitra: row Factory::brief (Search, focus \"the parser\") -> mentions focus: {}", s.0.contains("the parser"));
    assert!(s.0.contains("the parser"));
    assert!(c.0.contains("+fn parse"));
    // Intuition: the whole state, and how to end.
    let whole = ["Tests: 4 run, 1 failed", "test parse_fails ... FAILED", "6 explained, 2 assumed, 1 contradicted, 3 unsupported",
                 "unsupported  P::parse", "cycle 1 Search: 9 tokens, 1 s; the lexer"];
    for part in whole {
        println!("mitra: row Factory::brief (Intuition, {part:?}) -> told {}", i.0.contains(part));
        assert!(i.0.contains(part));
    }
    assert!(i.0.contains("VERDICT: done") && i.0.contains("FOCUS:") && i.0.contains("evidence.mitra"));
}

// ---- The claims, over generated cases.

fn varied(g: &mut Gen) -> Factory {
    let pick = |g: &mut Gen| -> Result<Session, Fault> {
        match g.below(4) {
            0 => fault(g.below(50)),
            1 => session(GOOD, g.coin(), g.below(50)),
            _ => session("", g.coin(), g.below(50)),
        }
    };
    let script = |g: &mut Gen| (0..3).map(|_| pick(g)).collect::<Vec<_>>();
    let git = FakeGit::default();
    git.0.borrow_mut().commits = (0..6)
        .map(|_| match g.below(4) {
            0 => Commit::Same,
            1 => Commit::Fail,
            _ => Commit::New,
        })
        .collect();
    let b = Budget { cycles: 2 + g.below(6), tokens: 100 + g.below(400), seconds: 100 + g.below(400), stall: 2 + g.below(4) };
    let (i, s, c) = (script(g), script(g), script(g));
    let (ti, ts, tc) = (pick(g), pick(g), pick(g));
    factory(FakeCoder::new(i, ti), FakeCoder::new(s, ts), FakeCoder::new(c, tc), git, b, true)
}

#[test]
fn cycle_counted() {
    let mut g = Gen(0x9e3779b97f4a7c15);
    for _ in 0..300 {
        let f = varied(&mut g);
        let w = run_state(&mut g);
        let next = f.cycle(&request("model"), w.clone());
        println!("mitra: row Factory::cycle (cycles {}, {:?}) -> cycles {}, {:?}", w.cycles, f.budget, next.cycles, next.stop);
        assert!(next.cycles == w.cycles + 1 || (next.cycles == w.cycles && next.stop.is_some()));
    }
}

#[test]
fn cycle_stall_counted() {
    let mut g = Gen(0x2545f4914f6cdd1d);
    for _ in 0..300 {
        let f = varied(&mut g);
        let w = run_state(&mut g);
        let next = f.cycle(&request("model"), w.clone());
        println!(
            "mitra: row Factory::cycle (tip {}, stall {}) -> tip {}, stall {}, {:?}",
            w.tip.0, w.stall, next.tip.0, next.stall, next.stop
        );
        assert!(next.tip != w.tip || next.stall == w.stall + 1 || next.stop.is_some());
    }
}

#[test]
fn faulted_paid() {
    let mut g = Gen(0xdeadbeefcafef00d);
    for _ in 0..100 {
        let w = run_state(&mut g);
        let e = Fault { said: Log::new("lost"), spent: Spent { tokens: g.below(100), seconds: g.below(100) } };
        let next = Factory::faulted(w.clone(), &e);
        println!("mitra: row Factory::faulted ({:?}, {:?}) -> {:?}", w.spent, e.spent, next.spent);
        assert_eq!(next.spent, Factory::add(w.spent, e.spent));
    }
}

#[test]
fn verdict_done_only_held() {
    let mut g = Gen(0x0123456789abcdef);
    for _ in 0..200 {
        let w = run_state(&mut g);
        let done = g.coin();
        let next = Factory::verdict(w.clone(), done);
        let h = holds(&w.tests, &w.tally);
        println!("mitra: row Factory::verdict (stop {:?}, holds {h}, {done}) -> {:?}", w.stop, next.stop);
        assert!(next.stop == w.stop || (done && h));
    }
}

#[test]
fn ended_told() {
    let mut g = Gen(0xfeedface12345678);
    let stops = [Stop::Done, Stop::OutOfBudget, Stop::Stalled, Stop::Failed(Failure::Harness), Stop::Failed(Failure::Git)];
    for _ in 0..50 {
        let w = run_state(&mut g);
        for s in stops {
            let next = Factory::ended(w.clone(), s);
            println!("mitra: row Factory::ended (tip {}, {s:?}) -> {:?}, tip {}", w.tip.0, next.stop, next.tip.0);
            assert!(next.stop == Some(s) && next.tip == w.tip);
        }
    }
}

#[test]
fn reported_shows() {
    let mut g = Gen(0x5bd1e9955bd1e995);
    let f = plain(FakeGit::default(), budget());
    for _ in 0..100 {
        let mut last = run_state(&mut g);
        last.model = Model::new(if g.coin() { "model" } else { "changed" });
        last.log = Log::new(format!("cycle {} Search: 1 tokens, 1 s;", last.cycles));
        let q = request("model");
        let p = f.reported(&q, &last);
        println!("mitra: row Factory::reported (model, {}) -> change {:?}, lost {:?}, stop {:?}", last.model.0, p.change.0, p.lost, p.stop);
        assert!(p.input == q.model && p.output == last.model && p.log == last.log);
        assert_eq!(p.change, f.git.diff(&q.model, &last.model));
        assert_eq!(p.lost, f.mitra.lost(&q.model, &last.model));
        assert_eq!(p.stop, last.stop.unwrap_or(Stop::OutOfBudget));
    }
}

#[test]
fn gave_up_harness_told() {
    let mut g = Gen(0x94d049bb133111eb);
    for _ in 0..100 {
        let w = run_state(&mut g);
        let e = Fault { said: Log::new("harness: lost"), spent: Spent { tokens: g.below(100), seconds: g.below(100) } };
        let next = Factory::gave_up(w.clone(), &e);
        println!("mitra: row Factory::gave_up ({:?}, {:?}) -> {:?}, {:?}", w.stop, e.spent, next.stop, next.spent);
        assert_eq!(next.stop, Some(Stop::Failed(Failure::Harness)));
        assert_eq!(next.spent, Factory::add(w.spent, e.spent));
        assert!(next.log == w.log.noted(&e.said) && next.tip == w.tip);
    }
}

#[test]
fn unwritten_git_told() {
    let mut g = Gen(0xbf58476d1ce4e5b9);
    for _ in 0..100 {
        let w = run_state(&mut g);
        let l = Log::new("git: commit failed");
        let next = Factory::unwritten(w.clone(), &l);
        println!("mitra: row Factory::unwritten (tip {}, {:?}) -> {:?}, tip {}", w.tip.0, w.stop, next.stop, next.tip.0);
        assert!(next.stop == Some(Stop::Failed(Failure::Git)) && next.tip == w.tip && next.log == w.log.noted(&l));
    }
}

/// The report of a run whose search changes the model: both models,
/// their diff, the lost promise, and a line per session with its role,
/// cost, tests, verdicts, size and summary; a commit per session that
/// changed something.
// mitra: supports Factory::traced
#[test]
fn the_report_traces_the_run() {
    let changed = Ok(Session {
        model: Model::new("changed"),
        tree: Tree::new(GOOD),
        done: false,
        focus: Focus::new("build it"),
        summary: Log::new("the crate"),
        spent: Spent { tokens: 7, seconds: 3 },
    });
    let mut done = session(GOOD, true, 5);
    if let Ok(s) = &mut done {
        s.model = Model::new("changed");
    }
    let git = FakeGit::default();
    // Intuition's first session and Compress change nothing.
    git.0.borrow_mut().commits = vec![Commit::Same, Commit::New, Commit::Same, Commit::Same].into();
    let f = factory(
        FakeCoder::new(vec![session("", false, 2)], done),
        FakeCoder::new(vec![], changed),
        FakeCoder::new(vec![], session(GOOD, false, 1).map(|s| Session { model: Model::new("changed"), ..s })),
        git.clone(),
        budget(),
        true,
    );
    let d = f.run(&request("model")).expect("a branch");
    let r = &d.report;
    println!("mitra: row Factory::run (search changes the model) -> input {}, output {}, change {:?}, lost {:?}", r.input.0, r.output.0, r.change.0, r.lost);
    assert_eq!(r.stop, Stop::Done);
    assert_eq!((r.input.0.as_str(), r.output.0.as_str()), ("model", "changed"));
    assert_eq!(r.change, Diff::new("model -> changed"));
    assert_eq!(r.lost, vec![Promise::new("model lost in changed")]);
    let lines = r.log.lines();
    for l in &lines {
        println!("log line: {l}");
    }
    assert_eq!(lines.len(), 4);
    assert_eq!(
        lines[1],
        "cycle 1 Search: 7 tokens, 3 s; tests 3 run, 0 failed; mitra 3 explained, 0 assumed, 0 contradicted, 0 unsupported; size 4; the crate"
    );
    assert!(lines[0].starts_with("cycle 1 Intuition: 2 tokens, 1 s; tests 0 run, 1 failed; mitra 0 explained, 0 assumed, 0 contradicted, 3 unsupported; size 0;"));
    assert!(lines[2].starts_with("cycle 1 Compress:") && lines[3].starts_with("cycle 2 Intuition: 5 tokens"));
    // One session changed something: one commit, the branch's tip.
    assert_eq!(git.0.borrow().made, 1);
    assert_eq!(d.branch.tip, Revision::new("r1"));
}
