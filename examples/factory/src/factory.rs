//! The factory (see factory.mitra): a request in, a branch and a report out.
//!
//! The same results as the model's bodies, in plain Rust: a loop of steps,
//! each a loop of turns. Two things the model leaves opaque are made here:
//! the work folder holds the model and the code (the harness edits them in
//! place), and the request's state (its model written in, the code
//! cleared on Scratch) is the branch's first commit, so that a turn thrown
//! away goes back to it.

use crate::briefing::Briefing;
use crate::judge::Judge;
use crate::registry::{Registry, Schedule, Turn};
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
    fn steps_on(&self, w: &World, f: &Folder, q: &Request, old: Model, _code: Tree) -> Result<Delivery, Report> {
        // The code at the revision is read again below, once the request's
        // state is written: the same on Diff, none on Scratch.
        let d = if q.mode == Mode::Diff { Git::diff(&old, &q.model) } else { Git::diff(&no_model(), &q.model) };
        let mut log = Log::default();
        // The request's state, as the branch's first commit. It is made
        // after the first test run, like every turn's: what the build
        // writes that git keeps (Cargo.lock) is then in the commit, and a
        // turn thrown away goes back to the very files the next one sees.
        Git::put_model(f, &q.model_root, &q.model)
            .and_then(|_| if q.mode == Mode::Scratch { Git::clear_code(f, &q.build, |p| self.tests.is_source(p)) } else { Ok(()) })
            .map_err(|l| stopped(q, Failure::Git, l))?;
        let tested = self.tests.run(f, &q.build);
        let first = w.mitra.explain(f, &q.model, &q.build, &q.model_root, &tested.file);
        let start = Git::code(f, &q.build).map_err(|l| stopped(q, Failure::Git, l))?;
        let tip = Git::commit(f, &Log::of(format!("factory: the request ({:?})", q.mode))).map_err(|l| stopped(q, Failure::Git, l))?;
        let mut seen = Seen { report: tested.file.clone(), why: first.why.clone() };
        log.0.push(format!("start: {} tests, {} failed; {:?}", tested.report.run, tested.report.failed, first.tally));
        let mut r = Run {
            model: q.model.clone(),
            tree: start,
            tip,
            steps: 0,
            turns: 0,
            stall: 0,
            spent: nothing(),
            tests: tested.report.clone(),
            tally: first.tally,
            reviews: Reviews::default(),
            failed: None,
            reasoning: Log::default(),
            log,
        };
        while self.goes_on(&r) {
            r = self.step(w, f, q, &d, r, &mut seen);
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
        w.failed.is_none() && !Judge::met(self.goal, w.tally, &w.tests) && !over(self.budget, w)
    }

    // mitra: implements Factory::step
    fn step(&self, w: &World, f: &Folder, q: &Request, d: &ModelDiff, before: Run, seen: &mut Seen) -> Run {
        let mut r = before.clone();
        for k in self.schedule.step(before.steps) {
            if r.failed.is_some() || spent_out(self.budget, &r) {
                break;
            }
            r = self.turn(w, f, q, d, k, r, seen);
        }
        let stall = if Workspace::changed(&before.model, &before.tree, &r.model, &r.tree) { 0 } else { before.stall + 1 };
        r.log.0.push(format!("step {}: {} turns so far, {} tests failed, {:?}", r.steps + 1, r.turns, r.tests.failed, r.tally));
        Run { steps: r.steps + 1, stall, ..r }
    }

    // mitra: implements Factory::turn
    #[allow(clippy::too_many_arguments)]
    fn turn(&self, w: &World, f: &Folder, q: &Request, d: &ModelDiff, k: Turn, r: Run, seen: &mut Seen) -> Run {
        let a = self.registry.agent(k);
        // Blame, like every verdict, is on the requested model.
        let why = w.mitra.blame(f, &q.model, &q.build, &seen.report, &seen.why);
        let brief = Briefing::make(&a.prompt, k, q.mode, &r.model, d, &why, &r.tests, &r.reviews);
        let (worked, spent) = match a.coder.work(&w.harnesses, &f.0, k, &brief, &a.tools) {
            Err(l) => return failed(r, Failure::Coder, l),
            Ok(x) => x,
        };
        let round = match (Git::model(f, &q.model_root, &r.model.entry), Git::code(f, &q.build)) {
            (Ok(model), Ok(tree)) => Round { model, tree, reviews: worked.reviews, spent, reasoning: worked.reasoning },
            (Err(l), _) | (_, Err(l)) => return failed(r, Failure::Git, l),
        };
        let within = match Git::within(f, &q.build, &q.model_root) {
            Ok(b) => b,
            Err(l) => return failed(r, Failure::Git, l),
        };
        if !(Workspace::takes(a.may, &r.model, &r.tree, &round.model, &round.tree) && within) {
            let why = not_allowed(&r.reviews, k);
            return undone(f, r, round, why);
        }
        self.judged(w, f, q, a.may.git, k, r, round, seen)
    }

    // mitra: implements Factory::judged
    /// A turn that changed something is tested and explained against the
    /// requested model, then committed with what the build wrote; one that
    /// changed nothing (a review) keeps the last verdicts, with no run.
    #[allow(clippy::too_many_arguments)]
    fn judged(&self, w: &World, f: &Folder, q: &Request, git: bool, k: Turn, r: Run, round: Round, seen: &mut Seen) -> Run {
        if !Workspace::changed(&r.model, &r.tree, &round.model, &round.tree) {
            let (tests, tally) = (r.tests.clone(), r.tally);
            return kept(f, git, k, r, round, tests, tally);
        }
        let tested = self.tests.run(f, &q.build);
        if !Judge::kept_tests(&r.tests, &tested.report) {
            let _ = std::fs::remove_file(&tested.file);
            let why = fewer_tests(&r.reviews, k, &r.tests, &tested.report);
            return undone(f, r, round, why);
        }
        let ex = w.mitra.explain(f, &q.model, &q.build, &q.model_root, &tested.file);
        let round = match Git::code(f, &q.build) {
            Ok(tree) => Round { tree, ..round },
            Err(l) => return failed(r, Failure::Git, l),
        };
        let next = kept(f, git, k, r, round, tested.report, ex.tally);
        if next.failed.is_none() {
            let _ = std::fs::remove_file(&seen.report);
            *seen = Seen { report: tested.file, why: ex.why };
        }
        next
    }
}

// mitra: implements Factory::kept
fn kept(f: &Folder, git: bool, k: Turn, r: Run, x: Round, tests: TestReport, tally: Tally) -> Run {
    match committed(f, git, &x, r.turns + 1, k) {
        Err(l) => failed(r, Failure::Git, l),
        Ok(tip) => took(r, x, tip, tests, tally),
    }
}

/// A turn thrown away: the folder goes back to the last commit.
fn undone(f: &Folder, r: Run, x: Round, why: Reviews) -> Run {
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
fn took(r: Run, x: Round, tip: Revision, tests: TestReport, tally: Tally) -> Run {
    Run {
        model: x.model,
        tree: x.tree,
        tip,
        turns: r.turns + 1,
        spent: add(r.spent, x.spent),
        tests,
        tally,
        reviews: x.reviews,
        failed: None,
        reasoning: noted(r.reasoning, x.reasoning),
        ..r
    }
}

// mitra: implements Factory::thrown
fn thrown(r: Run, x: Round, why: Reviews) -> Run {
    Run {
        turns: r.turns + 1,
        spent: add(r.spent, x.spent),
        reviews: why,
        reasoning: noted(r.reasoning.clone(), x.reasoning),
        ..r
    }
}

// mitra: implements Factory::failed
fn failed(r: Run, f: Failure, l: Log) -> Run {
    Run { failed: Some(f), log: noted(r.log.clone(), l), ..r }
}

// mitra: implements Factory::ended
pub fn ended(g: Goal, b: Budget, r: &Run) -> Stop {
    match r.failed {
        Some(f) => Stop::Failed(f),
        None if Judge::met(g, r.tally, &r.tests) => Stop::Done,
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

// mitra: implements Factory::no_model
fn no_model() -> Model {
    Model { files: Files::new(), entry: String::new() }
}

// mitra: implements Factory::noted
fn noted(mut l: Log, more: Log) -> Log {
    l.0.extend(more.0);
    l
}

// mitra: implements Factory::message
fn message(n: i64, k: Turn, why: &Log) -> Log {
    let mut lines = vec![format!("factory: turn {n} ({k:?})"), String::new()];
    lines.extend(why.0.iter().cloned());
    Log(lines)
}

// mitra: implements Factory::not_allowed
fn not_allowed(rv: &Reviews, k: Turn) -> Reviews {
    Reviews(format!(
        "{}\nThe last {k:?} turn changed what its agent may not change (the model, the code, the tests, or files outside the build and the model): it was thrown away.",
        rv.0
    ))
}

// mitra: implements Factory::fewer_tests
fn fewer_tests(rv: &Reviews, k: Turn, before: &TestReport, after: &TestReport) -> Reviews {
    Reviews(format!(
        "{}\nThe last {k:?} turn left {} tests running, all passing, where {} ran before: passing tests may not be deleted or ignored. It was thrown away.",
        rv.0, after.run, before.run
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
        Run {
            model: no_model(),
            tree: Tree::default(),
            tip: Revision("a".into()),
            steps,
            turns,
            stall,
            spent,
            tests: TestReport::default(),
            tally,
            reviews: Reviews::default(),
            failed,
            reasoning: Log::default(),
            log: Log::default(),
        }
    }
    const BROKEN: Tally = Tally { explained: 1, assumed: 0, contradicted: 1, unsupported: 0 };
    const HELD: Tally = Tally { explained: 2, assumed: 0, contradicted: 0, unsupported: 0 };
    const GOAL: Goal = Goal { accept_assumed: false };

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
    }

    #[test]
    fn spending_adds_up() {
        mitra::check_eq!(add(Spent { tokens: 1, seconds: 2 }, Spent { tokens: 3, seconds: 4 }), Spent { tokens: 4, seconds: 6 });
    }
}
