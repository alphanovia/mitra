//! The factory (see factory.mitra): a request in, a branch and a report out.
//!
//! The same results as the model's bodies, in plain Rust: a loop of steps,
//! each a loop of turns, the goal judged after every turn. What the model
//! leaves opaque is made here: the work folder holds the model and the
//! code (the harness edits them in place), so a model change set aside is
//! undone by writing the run's model back, and a turn thrown away by going
//! back to the last commit kept.

use crate::briefing::{Briefing, SUMMARY};
use crate::judge::Judge;
use crate::registry::{Freedom, Plan, Registry, Schedule, Turn};
use crate::report::Remarks;
use crate::tools::coder::Harnesses;
use crate::tools::git::Git;
use crate::tools::machine::Machine;
use crate::tools::mitra::Mitra;
use crate::tools::tests::TestKit;
use crate::vocabulary::*;
use crate::workspace::Workspace;
use std::path::PathBuf;

// mitra: implements Factory
/// The settings.
#[derive(Clone, Debug)]
pub struct Factory {
    pub folder: Folder,
    pub registry: Registry,
    pub schedule: Schedule,
    pub tests: TestKit,
    pub goal: Goal,
    pub budget: Budget,
}

/// The environments' handles: where the repository is, the `mitra`
/// program, and the harnesses (with the programs the machine must have).
#[derive(Clone)]
pub struct World {
    pub repository: String,
    pub mitra: Mitra,
    pub harnesses: Harnesses,
    pub programs: Vec<String>,
}

/// What the last test run and explain left, for the next brief and the
/// next explain: not in the model's Run, which leaves them opaque.
struct Seen {
    report: PathBuf,
    why: Diagnostics,
}

/// What a step needs that does not change from turn to turn.
struct At<'a> {
    w: &'a World,
    f: &'a Folder,
    q: &'a Request,
    d: &'a ModelDiff,
}

impl Factory {
    // mitra: implements Factory::run
    pub fn run(&self, w: &World, q: &Request) -> Result<Delivery, Report> {
        if let Err(why) = w.mitra.check(&q.model) {
            return Err(refused(q, why));
        }
        let f = Git::prepare(&w.repository, &self.folder, &q.at).map_err(|l| stopped(q, Failure::Git, l))?;
        Git::may_write(&f, &q.output).map_err(|l| stopped(q, Failure::Git, l))?;
        let f = Machine::setup(&f, &self.tests.capabilities, &self.registry.tools(), &w.mitra.program, &w.programs)
            .map_err(|l| stopped(q, Failure::Setup, l))?;
        Git::exclude(&f, &self.tests.output()).map_err(|l| stopped(q, Failure::Git, l))?;
        let old = Git::model(&f, &q.model_root, &q.model.entry).map_err(|l| stopped(q, Failure::Git, l))?;
        let code = Git::code(&f, &q.build).map_err(|l| stopped(q, Failure::Git, l))?;
        self.steps_on(w, &f, q, old, code)
    }

    // mitra: implements Factory::steps_on
    /// The request's state is the branch's first commit. It is made after
    /// the first test run, like every turn's: what the build writes that
    /// git keeps (Cargo.lock) is then in the commit, and a turn thrown away
    /// goes back to the very files the next one sees.
    fn steps_on(&self, w: &World, f: &Folder, q: &Request, old: Model, code: Tree) -> Result<Delivery, Report> {
        let (tip, tested) =
            Git::start(f, q, |p| self.tests.is_source(p), || self.tests.run(f, &q.build)).map_err(|l| stopped(q, Failure::Git, l))?;
        self.built(w, f, q, old, code, tip, tested)
    }

    // mitra: implements Factory::built
    #[allow(clippy::too_many_arguments)]
    fn built(&self, w: &World, f: &Folder, q: &Request, old: Model, _code: Tree, tip: Revision, tested: crate::tools::tests::Output) -> Result<Delivery, Report> {
        // The code at the revision is read again: the same on Diff, none
        // on Scratch, now that the request's state is written.
        let start = Git::code(f, &q.build).map_err(|l| stopped(q, Failure::Git, l))?;
        let d = if q.mode == Mode::Diff { Git::diff(&old, &q.model) } else { Git::diff(&no_model(), &q.model) };
        let first = w.mitra.explain(f, &q.model, &q.build, &q.model_root, &tested.file);
        let ls = Plan::layers(&q.model, self.schedule.layered);
        let mut seen = Seen { report: tested.file.clone(), why: first.why.clone() };
        let mut log = empty_log();
        log.0.push(format!(
            "start: {} tests, {} failed; {:?}; {} layer{}",
            tested.report.run,
            tested.report.failed,
            first.tally,
            ls.len(),
            if ls.len() == 1 { "" } else { "s" }
        ));
        let floor = floor_of(&TestReport { passed: vec![], ..tested.report.clone() }, &tested.report);
        let mut r = Run {
            model: q.model.clone(),
            tree: start,
            tip,
            steps: 0,
            turns: 0,
            stall: 0,
            spent: nothing(),
            tests: tested.report.clone(),
            floor,
            tally: first.tally,
            reviews: no_reviews(),
            reviewed: false,
            proposals: vec![],
            failed: None,
            reasoning: empty_log(),
            log,
        };
        let at = At { w, f, q, d: &d };
        while self.goes_on(&r) {
            r = self.step(&at, &ls, r, &mut seen);
        }
        // The remarks of a diff: the new model on the old code is the
        // start's tally; the old model on the new code, its own explain.
        let remarks = if q.mode == Mode::Diff {
            let old_after = w.mitra.explain(f, &old, &q.build, &q.model_root, &seen.report).tally;
            Remarks::of(q.mode, old_after, first.tally, &tested.report, &r.tests)
        } else {
            vec![]
        };
        let _ = std::fs::remove_file(&seen.report);
        let report = Report {
            mode: q.mode,
            stop: ended(self.goal, self.budget, &r),
            steps: r.steps,
            turns: r.turns,
            spent: r.spent,
            tally: r.tally,
            tests: r.tests.clone(),
            old_model: old,
            requested_model: q.model.clone(),
            output_model: r.model.clone(),
            model_change: Git::diff(&q.model, &r.model),
            lost: Mitra::lost(&q.model, &r.model),
            proposals: r.proposals.clone(),
            reviewed: r.reviewed,
            remarks,
            reasoning: r.reasoning.clone(),
            log: r.log.clone(),
            reviews: r.reviews.clone(),
        };
        match Git::branch(f, &q.at, &r.tip, &q.output) {
            Err(l) => {
                let mut report = report;
                report.log.0.extend(l.0);
                report.stop = Stop::Failed(Failure::Git);
                Err(report)
            }
            Ok(b) => Ok(Delivery { branch: b, report }),
        }
    }

    // mitra: implements Factory::goes_on
    pub fn goes_on(&self, w: &Run) -> bool {
        w.failed.is_none() && !finished(self.goal, w) && !over(self.budget, w)
    }

    // mitra: implements Factory::next_turn
    pub fn next_turn(&self, r: &Run) -> bool {
        r.failed.is_none() && !spent_out(self.budget, r) && !finished(self.goal, r)
    }

    // mitra: implements Factory::step
    fn step(&self, at: &At, ls: &[Focus], before: Run, seen: &mut Seen) -> Run {
        let focus = Plan::focus(ls, before.steps, &at.q.model);
        let mut r = before.clone();
        for k in self.schedule.step(before.steps, ls.len() as i64) {
            if !self.next_turn(&r) {
                break;
            }
            let was = r.clone();
            r = self.turn(at, &focus, k, r, seen);
            r = logged(k, &was, r);
        }
        let stall = if Workspace::changed(&before.model, &before.tree, &r.model, &r.tree) { 0 } else { before.stall + 1 };
        r.log.0.push(format!("step {}: {} turns so far, {} tests failed, {:?}", r.steps + 1, r.turns, r.tests.failed, r.tally));
        stepped(r, stall)
    }

    // mitra: implements Factory::turn
    fn turn(&self, at: &At, focus: &Focus, k: Turn, r: Run, seen: &mut Seen) -> Run {
        let (w, f, q) = (at.w, at.f, at.q);
        let a = self.registry.agent(k);
        // Blame, like every verdict, is on the run's model.
        let why = w.mitra.blame(f, &r.model, &q.build, &seen.report, &seen.why);
        let ours = Git::diff(&q.model, &r.model);
        let brief = Briefing::make(&a.prompt, k, a.may, focus, q.mode, &r.model, at.d, &ours, &why, &r.tests, &r.reviews);
        let (worked, spent) = match a.coder.work(&w.harnesses, &f.0, k, &brief, &a.tools) {
            Err(l) => {
                // A harness that fails is told as such: undoing its work
                // is tried, and only logged if it fails.
                let undo = Git::reset(f, &r.tip).err().unwrap_or_default();
                return failed(r, Failure::Coder, noted(l, undo));
            }
            Ok(x) => x,
        };
        let round = match (Git::model(f, &q.model_root, &r.model.entry), Git::code(f, &q.build)) {
            (Ok(model), Ok(tree)) => Round { model, tree, reviews: worked.reviews, approved: worked.approved, spent, reasoning: worked.reasoning },
            (Err(l), _) | (_, Err(l)) => return failed(r, Failure::Git, l),
        };
        let within = match Git::within(f, &q.build, &q.model_root) {
            Ok(b) => b,
            Err(l) => return failed(r, Failure::Git, l),
        };
        if !(Workspace::takes_code(a.may, &r.tree, &round.tree) && within) {
            let why = not_allowed(&r.reviews, k);
            return rejected(f, r, round, why);
        }
        self.modelled(at, a.may, k, r, round, seen)
    }

    // mitra: implements Factory::modelled
    /// A model change is kept where the agent may change the model and
    /// Mitra reads it; else it is set aside as a proposal.
    fn modelled(&self, at: &At, may: Freedom, k: Turn, r: Run, x: Round, seen: &mut Seen) -> Run {
        let same = Workspace::same_model(&r.model, &x.model);
        if Workspace::takes_model(may, !same && may.model && readable(at.w, &x.model), &r.model, &x.model) {
            return self.judged(at, may, k, r, x, seen);
        }
        if let Err(l) = Git::put_model(at.f, &at.q.model_root, &r.model) {
            return failed(r, Failure::Git, l);
        }
        let change = Git::diff(&r.model, &x.model);
        let r = proposed(r, change);
        let x = Round { model: r.model.clone(), ..x };
        self.judged(at, may, k, r, x, seen)
    }

    // mitra: implements Factory::judged
    /// A turn that changed something is tested and explained against the
    /// run's model, then committed with what the build wrote; one that
    /// changed nothing (a review) keeps the last verdicts, with no run.
    fn judged(&self, at: &At, may: Freedom, k: Turn, r: Run, x: Round, seen: &mut Seen) -> Run {
        let (w, f, q) = (at.w, at.f, at.q);
        if !Workspace::changed(&r.model, &r.tree, &x.model, &x.tree) {
            let (tests, tally) = (r.tests.clone(), r.tally);
            let reviewed = approval(k, &x, r.reviewed);
            return kept(f, may.git, k, r, x, tests, tally, reviewed);
        }
        let tested = self.tests.run(f, &q.build);
        if !Judge::kept_tests(&r.floor, &tested.report) {
            let _ = std::fs::remove_file(&tested.file);
            let why = fewer_tests(&r.reviews, k, &r.floor, &tested.report);
            return rejected(f, r, x, why);
        }
        let ex = w.mitra.explain(f, &x.model, &q.build, &q.model_root, &tested.file);
        let x = match Git::code(f, &q.build) {
            Ok(tree) => Round { tree, ..x },
            Err(l) => return failed(r, Failure::Git, l),
        };
        let next = kept(f, may.git, k, r, x, tested.report, ex.tally, false);
        if next.failed.is_none() {
            let _ = std::fs::remove_file(&seen.report);
            *seen = Seen { report: tested.file, why: ex.why };
        }
        next
    }
}

// mitra: implements Factory::finished
/// The goal, judged on the run's model, its tests and its last review.
pub fn finished(g: Goal, w: &Run) -> bool {
    Judge::met(g, w.tally, &w.tests, w.reviewed)
}

// mitra: implements Factory::readable
/// Whether Mitra reads a model: `mitra check` passes.
fn readable(w: &World, m: &Model) -> bool {
    w.mitra.check(m).is_ok()
}

// mitra: implements Factory::approval
/// Only a review approves; any other turn that changes nothing leaves the
/// last approval as it was.
pub fn approval(k: Turn, x: &Round, before: bool) -> bool {
    match k {
        Turn::Review => x.approved,
        _ => before,
    }
}

// mitra: implements Factory::kept
#[allow(clippy::too_many_arguments)]
fn kept(f: &Folder, git: bool, k: Turn, r: Run, x: Round, tests: TestReport, tally: Tally, reviewed: bool) -> Run {
    match committed(f, git, &x, r.turns + 1, k) {
        Err(l) => failed(r, Failure::Git, l),
        Ok(tip) => took(r, x, tip, tests, tally, reviewed),
    }
}

// mitra: implements Factory::rejected
/// A turn thrown away: the folder goes back to the last commit kept.
fn rejected(f: &Folder, r: Run, x: Round, why: Reviews) -> Run {
    match Git::reset(f, &r.tip) {
        Ok(()) => thrown(r, x, why),
        Err(l) => failed(r, Failure::Git, l),
    }
}

// mitra: implements Factory::committed
/// The factory commits for an agent that may not use git; else it reads
/// what the agent committed (F10).
fn committed(f: &Folder, git: bool, x: &Round, n: i64, k: Turn) -> Result<Revision, Log> {
    if git {
        Git::head(f)
    } else {
        Git::commit(f, &message(n, k, &x.reasoning))
    }
}

// mitra: implements Factory::took
fn took(r: Run, x: Round, tip: Revision, tests: TestReport, tally: Tally, reviewed: bool) -> Run {
    Run {
        model: x.model,
        tree: x.tree,
        tip,
        turns: r.turns + 1,
        spent: add(r.spent, x.spent),
        floor: floor_of(&r.floor, &tests),
        tests,
        tally,
        reviews: x.reviews,
        reviewed,
        reasoning: noted(r.reasoning, x.reasoning),
        ..r
    }
}

// mitra: implements Factory::floor_of
/// The floor rises to every report where all tests pass.
pub fn floor_of(before: &TestReport, t: &TestReport) -> TestReport {
    if t.failed > 0 {
        before.clone()
    } else {
        t.clone()
    }
}

// mitra: implements Factory::thrown
fn thrown(r: Run, x: Round, why: Reviews) -> Run {
    Run { turns: r.turns + 1, spent: add(r.spent, x.spent), reviews: why, reasoning: noted(r.reasoning.clone(), x.reasoning), ..r }
}

// mitra: implements Factory::proposed
fn proposed(r: Run, change: ModelDiff) -> Run {
    let mut proposals = r.proposals.clone();
    proposals.push(change);
    Run { proposals, ..r }
}

// mitra: implements Factory::failed
fn failed(r: Run, f: Failure, l: Log) -> Run {
    Run { failed: Some(f), log: noted(r.log.clone(), l), ..r }
}

// mitra: implements Factory::logged
fn logged(k: Turn, before: &Run, after: Run) -> Run {
    let l = line(k, before, &after);
    Run { log: noted(after.log.clone(), l), ..after }
}

// mitra: implements Factory::line
/// The log's line of a turn: its number and kind, what it cost, what
/// became of it, the tests and the verdicts after it.
pub fn line(k: Turn, before: &Run, after: &Run) -> Log {
    let what = if let Some(f) = after.failed {
        format!("failed ({f:?})")
    } else if after.tip == before.tip {
        "thrown away".to_string()
    } else if Workspace::changed(&before.model, &before.tree, &after.model, &after.tree) {
        "kept".to_string()
    } else if k == Turn::Review {
        format!("review, {}", if after.reviewed { "approved" } else { "not approved" })
    } else {
        "no change".to_string()
    };
    let proposed = after.proposals.len() - before.proposals.len();
    let t = &after.tally;
    Log::of(format!(
        "turn {} ({k:?}): {what}{}; {} tokens, {} s; tests {} run, {} failed; {} explained, {} assumed, {} contradicted, {} unsupported",
        before.turns + 1,
        if proposed > 0 { ", model change set aside as a proposal" } else { "" },
        after.spent.tokens - before.spent.tokens,
        after.spent.seconds - before.spent.seconds,
        after.tests.run,
        after.tests.failed,
        t.explained,
        t.assumed,
        t.contradicted,
        t.unsupported
    ))
}

// mitra: implements Factory::ended
pub fn ended(g: Goal, b: Budget, r: &Run) -> Stop {
    match r.failed {
        Some(f) => Stop::Failed(f),
        None if finished(g, r) => Stop::Done,
        None if r.stall >= b.stall => Stop::NoProgress,
        None => Stop::OutOfBudget,
    }
}

// mitra: implements Factory::over
pub fn over(b: Budget, r: &Run) -> bool {
    r.steps >= b.steps || spent_out(b, r) || r.stall >= b.stall
}

// mitra: implements Factory::spent_out
/// The budgets a step checks before each turn: no turn starts once the
/// turns, tokens or time are spent.
pub fn spent_out(b: Budget, r: &Run) -> bool {
    r.turns >= b.turns || r.spent.tokens >= b.tokens || r.spent.seconds >= b.seconds
}

// mitra: implements Factory::add
pub fn add(a: Spent, b: Spent) -> Spent {
    Spent { tokens: a.tokens + b.tokens, seconds: a.seconds + b.seconds }
}

// mitra: implements Factory::nothing
pub fn nothing() -> Spent {
    Spent { tokens: 0, seconds: 0 }
}

// mitra: implements Factory::stepped
fn stepped(r: Run, stall: i64) -> Run {
    Run { steps: r.steps + 1, stall, ..r }
}

// mitra: implements Factory::no_model
fn no_model() -> Model {
    Model { files: Files::new(), entry: String::new() }
}

// mitra: implements Factory::no_code
/// The code a build from scratch starts from. Here the work folder's,
/// once cleared: kept for the model's word, and for tests.
pub fn no_code() -> Tree {
    Tree::default()
}

// mitra: implements Factory::no_reviews
fn no_reviews() -> Reviews {
    Reviews::default()
}

// mitra: implements Factory::empty_log
fn empty_log() -> Log {
    Log::default()
}

// mitra: implements Factory::noted
fn noted(mut l: Log, more: Log) -> Log {
    l.0.extend(more.0);
    l
}

// mitra: implements Factory::message
/// A turn's commit message: its subject says the turn, its kind and the
/// agent's own summary (its `SUMMARY:` line, else the first line it said),
/// the agent's whole answer below.
pub fn message(n: i64, k: Turn, why: &Log) -> Log {
    let said = why.0.join("\n");
    let summary = said
        .lines()
        .rev()
        .find_map(|l| l.trim().trim_matches(['*', '`']).strip_prefix(SUMMARY))
        .or_else(|| said.lines().map(|l| l.trim().trim_start_matches('#').trim()).find(|l| !l.is_empty()))
        .map(|s| s.trim().trim_matches(['*', '`']).trim().to_string())
        .unwrap_or_default();
    let mut subject = format!("factory: turn {n} ({k:?})");
    if !summary.is_empty() {
        let short: String = summary.chars().take(72).collect();
        subject.push_str(&format!(": {short}{}", if summary.chars().count() > 72 { "…" } else { "" }));
    }
    let mut lines = vec![subject, String::new()];
    lines.extend(why.0.iter().cloned());
    Log(lines)
}

// mitra: implements Factory::not_allowed
fn not_allowed(rv: &Reviews, k: Turn) -> Reviews {
    Reviews(format!(
        "{}\nThe last {k:?} turn changed what its agent may not change (the code, the tests, or files outside the build and the model): it was thrown away.",
        rv.0
    ))
}

// mitra: implements Factory::fewer_tests
fn fewer_tests(rv: &Reviews, k: Turn, floor: &TestReport, after: &TestReport) -> Reviews {
    let gone: Vec<&str> = floor.passed.iter().filter(|n| !after.passed.contains(n)).map(|n| n.0.as_str()).take(20).collect();
    Reviews(format!(
        "{}\nThe last {k:?} turn left every test passing but no longer passed these, which passed before: {}. Passing tests may not be deleted, ignored or renamed away. It was thrown away.",
        rv.0,
        gone.join(", ")
    ))
}

fn empty_report(q: &Request, stop: Stop, log: Log) -> Report {
    Report {
        mode: q.mode,
        stop,
        steps: 0,
        turns: 0,
        spent: nothing(),
        tally: Tally::default(),
        tests: TestReport::default(),
        old_model: no_model(),
        requested_model: q.model.clone(),
        output_model: q.model.clone(),
        model_change: ModelDiff::default(),
        lost: vec![],
        proposals: vec![],
        reviewed: false,
        remarks: vec![],
        reasoning: Log::default(),
        log,
        reviews: Reviews::default(),
    }
}

// mitra: implements Factory::stopped
fn stopped(q: &Request, f: Failure, l: Log) -> Report {
    empty_report(q, Stop::Failed(f), l)
}

// mitra: implements Factory::refused
fn refused(q: &Request, why: Diagnostics) -> Report {
    empty_report(q, Stop::Failed(Failure::ModelRefused), Log::of(why.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> Budget {
        Budget { steps: 3, turns: 10, tokens: 1000, seconds: 60, stall: 2 }
    }
    fn run(steps: i64, turns: i64, stall: i64, spent: Spent, failed: Option<Failure>, tally: Tally) -> Run {
        let tests = TestReport { run: 1, ..TestReport::default() };
        Run {
            model: no_model(),
            tree: no_code(),
            tip: Revision("a".into()),
            steps,
            turns,
            stall,
            spent,
            tests: tests.clone(),
            floor: tests,
            tally,
            reviews: Reviews::default(),
            reviewed: false,
            proposals: vec![],
            failed,
            reasoning: Log::default(),
            log: Log::default(),
        }
    }
    const BROKEN: Tally = Tally { explained: 1, assumed: 0, contradicted: 1, unsupported: 0 };
    const HELD: Tally = Tally { explained: 2, assumed: 0, contradicted: 0, unsupported: 0 };
    const GOAL: Goal = Goal { accept_assumed: false, reviewed: false };

    // mitra: supports Factory::bounded
    #[test]
    fn each_budget_stops_the_run() {
        let b = budget();
        let none = nothing();
        assert!(!over(b, &run(2, 9, 1, Spent { tokens: 999, seconds: 59 }, None, BROKEN)));
        assert!(over(b, &run(3, 0, 0, none, None, BROKEN)));
        assert!(over(b, &run(0, 10, 0, none, None, BROKEN)));
        assert!(over(b, &run(0, 0, 0, Spent { tokens: 1000, seconds: 0 }, None, BROKEN)));
        assert!(over(b, &run(0, 0, 0, Spent { tokens: 0, seconds: 60 }, None, BROKEN)));
        assert!(over(b, &run(0, 0, 2, none, None, BROKEN)));
    }

    // mitra: supports Factory::stops_on_failure
    // mitra: supports Factory::only_good_code
    #[test]
    fn how_a_run_ended_is_told() {
        let b = budget();
        let none = nothing();
        mitra::check_eq!(ended(GOAL, b, &run(1, 1, 0, none, Some(Failure::Coder), HELD)), Stop::Failed(Failure::Coder));
        mitra::check_eq!(ended(GOAL, b, &run(1, 1, 0, none, None, HELD)), Stop::Done);
        mitra::check_eq!(ended(GOAL, b, &run(1, 1, 2, none, None, BROKEN)), Stop::NoProgress);
        mitra::check_eq!(ended(GOAL, b, &run(3, 1, 0, none, None, BROKEN)), Stop::OutOfBudget);
        let wait = Goal { reviewed: true, ..GOAL };
        mitra::check_eq!(ended(wait, b, &run(3, 1, 0, none, None, HELD)), Stop::OutOfBudget);
        mitra::check_eq!(ended(wait, b, &Run { reviewed: true, ..run(3, 1, 0, none, None, HELD) }), Stop::Done);
    }

    // mitra: supports Factory::stops_when_met
    #[test]
    fn only_a_review_approves() {
        let x = Round { model: no_model(), tree: Tree::default(), reviews: Reviews::default(), approved: true, spent: nothing(), reasoning: Log::default() };
        assert!(approval(Turn::Review, &x, false));
        assert!(!approval(Turn::Fix, &x, false), "a fix that says it approves does not count");
        assert!(approval(Turn::Fix, &x, true), "a fix that changes nothing leaves the approval");
        assert!(!approval(Turn::Review, &Round { approved: false, ..x }, true));
    }

    #[test]
    fn the_floor_rises_to_every_run_that_passes() {
        let (a, b) = (TestReport { run: 1, ..TestReport::default() }, TestReport { run: 2, ..TestReport::default() });
        assert_eq!(floor_of(&a, &b), b);
        assert_eq!(floor_of(&a, &TestReport { failed: 1, ..b.clone() }), a);
    }

    #[test]
    fn a_commit_is_named_by_the_agents_summary() {
        let m = message(3, Turn::Fix, &Log(vec!["I fixed the floor.\n\nSUMMARY: tests judged by name, not count".into(), "(claude: 4 steps)".into()]));
        assert_eq!(m.0[0], "factory: turn 3 (Fix): tests judged by name, not count");
        let m = message(1, Turn::Implement, &Log(vec!["## Wrote the crate\nall of it".into()]));
        assert_eq!(m.0[0], "factory: turn 1 (Implement): Wrote the crate");
        assert_eq!(message(2, Turn::Review, &Log::default()).0[0], "factory: turn 2 (Review)");
    }

    #[test]
    fn spending_adds_up() {
        mitra::check_eq!(add(Spent { tokens: 1, seconds: 2 }, Spent { tokens: 3, seconds: 4 }), Spent { tokens: 4, seconds: 6 });
    }
}
