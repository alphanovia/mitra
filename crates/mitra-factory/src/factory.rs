//! The factory (see factory.mitra): a request in, a branch and a report
//! out, by cycles of Intuition, Search and Compress.

use crate::briefing::Briefing;
use crate::judge::Judge;
use crate::vocabulary::*;
use crate::world::{Build, Coder, Git, Machine, Mitra};
use std::rc::Rc;

// mitra: implements Agent
#[derive(Clone)]
pub struct Agent {
    pub coder: Rc<dyn Coder>,
    pub prompt: Prompt,
}

// mitra: implements Agents
#[derive(Clone)]
pub struct Agents {
    pub intuition: Agent,
    pub search: Agent,
    pub compress: Agent,
}

// mitra: implements Factory
/// The settings: the work folder, the three roles, the budget; and the
/// tools it uses (the model's environments): real ones from the
/// settings, fakes in tests.
pub struct Factory {
    pub folder: Folder,
    pub agents: Agents,
    pub budget: Budget,
    pub git: Box<dyn Git>,
    pub mitra: Box<dyn Mitra>,
    pub build: Box<dyn Build>,
    pub machine: Box<dyn Machine>,
}

impl Factory {
    // mitra: implements Factory::run
    /// A request. An Err is a run with no branch; its report says why.
    #[allow(clippy::result_large_err)] // the model's Err is the whole report
    pub fn run(&self, q: &Request) -> Result<Delivery, Report> {
        // The machine first: a tool missing there (mitra itself) is the
        // machine's fault, not the model's.
        let a = &self.agents;
        if let Err(l) = self.machine.probe(&self.folder, &[&*a.intuition.coder, &*a.search.coder, &*a.compress.coder]) {
            return Err(stopped(q, Failure::Environment, l));
        }
        if let Err(l) = self.mitra.check(&q.model) {
            return Err(stopped(q, Failure::ModelRefused, l));
        }
        match self.git.start(&self.folder, q) {
            Err(l) => Err(stopped(q, Failure::Git, l)),
            Ok(tip) => self.cycles(q, tip),
        }
    }

    // mitra: implements Factory::cycles
    /// The cycles, from no code, until the run stops.
    #[allow(clippy::result_large_err)] // the model's Err is the whole report
    pub fn cycles(&self, q: &Request, tip: Revision) -> Result<Delivery, Report> {
        let f = &self.folder;
        let none = no_code();
        let t = self.build.run(f, &none);
        let mut w = Run {
            model: q.model.clone(),
            tally: self.mitra.explain(f, &q.model, &none, &t),
            size: self.build.size(&q.model, &none),
            tree: none,
            tip,
            tests: t,
            cycles: 0,
            stall: 0,
            spent: Spent::default(),
            focus: Focus::default(),
            last: Diff::default(),
            stop: None,
            log: Log::default(),
        };
        while w.stop.is_none() {
            w = self.cycle(q, w);
        }
        let report = Report {
            stop: stop_of(&w),
            cycles: w.cycles,
            spent: w.spent,
            tests: w.tests.clone(),
            tally: w.tally.clone(),
            input: q.model.clone(),
            output: w.model.clone(),
            change: self.git.diff(&q.model, &w.model),
            lost: self.mitra.lost(&q.model, &w.model),
            log: w.log.clone(),
        };
        match self.git.branch(f, &q.at, &w.tip, &q.output) {
            Err(l) => Err(Report { stop: Stop::Failed(Failure::Git), log: noted(report.log.clone(), l), ..report }),
            Ok(b) => Ok(Delivery { branch: b, report }),
        }
    }

    // mitra: implements Factory::cycle
    /// Intuition, then Search on its focus, then Compress. A cycle that
    /// changed nothing counts towards the stall.
    pub fn cycle(&self, q: &Request, w: Run) -> Run {
        if let Some(s) = Judge::over(self.budget, w.cycles, w.stall, w.spent) {
            return ended(w, s);
        }
        let (cycles, tip, stall) = (w.cycles, w.tip.clone(), w.stall);
        let i = self.session(q, Role::Intuition, w);
        let s = if i.stop.is_some() { i } else { self.session(q, Role::Search, i) };
        let c = if s.stop.is_some() { s } else { self.session(q, Role::Compress, s) };
        counted(cycles, &tip, stall, c)
    }

    // mitra: implements Factory::session
    /// One session, unless the budget stops the run first; then judged,
    /// and after Intuition, its verdict.
    pub fn session(&self, q: &Request, k: Role, w: Run) -> Run {
        if let Some(s) = Judge::over(self.budget, w.cycles, w.stall, w.spent) {
            return ended(w, s);
        }
        match self.coder(k).work(&self.brief(q, k, &w), &self.folder, &w.model.entry) {
            Ok(x) => self.worked(k, w, x),
            Err(e) => {
                let w = faulted(w, e);
                match self.coder(k).work(&self.brief(q, k, &w), &self.folder, &w.model.entry) {
                    Ok(x) => self.worked(k, w, x),
                    Err(e2) => ended(faulted(w, e2), Stop::Failed(Failure::Harness)),
                }
            }
        }
    }

    // mitra: implements Factory::worked
    /// Judged, and after Intuition, its verdict.
    pub fn worked(&self, k: Role, w: Run, x: Session) -> Run {
        let done = x.done;
        let n = self.judged(k, w, x);
        if k == Role::Intuition {
            verdict(n, done)
        } else {
            n
        }
    }

    // mitra: implements Factory::judged
    /// Built, tested and judged by the factory itself, then committed.
    pub fn judged(&self, k: Role, w: Run, x: Session) -> Run {
        let f = &self.folder;
        let t = self.build.run(f, &x.tree);
        let y = self.mitra.explain(f, &x.model, &x.tree, &t);
        let n = self.build.size(&x.model, &x.tree);
        match self.git.commit(f, &w.tip, &message(k, &x)) {
            Err(l) => ended(noted_run(w, l), Stop::Failed(Failure::Git)),
            Ok(tip) => Run {
                last: if k == Role::Search { self.git.change(f, &w.tip, &tip) } else { w.last.clone() },
                focus: if k == Role::Intuition { x.focus.clone() } else { w.focus.clone() },
                spent: add(w.spent, x.spent),
                log: noted(w.log.clone(), line(w.cycles, k, &x, &t, &y, n)),
                model: x.model,
                tree: x.tree,
                tip,
                tests: t,
                tally: y,
                size: n,
                ..w
            },
        }
    }

    // mitra: implements Factory::coder
    pub fn coder(&self, k: Role) -> &dyn Coder {
        &*self.agent(k).coder
    }

    fn agent(&self, k: Role) -> &Agent {
        match k {
            Role::Intuition => &self.agents.intuition,
            Role::Search => &self.agents.search,
            Role::Compress => &self.agents.compress,
        }
    }

    // mitra: implements Factory::brief
    pub fn brief(&self, q: &Request, k: Role, w: &Run) -> Brief {
        let (p, f) = (&self.agent(k).prompt, &self.folder);
        match k {
            Role::Intuition => Briefing::intuition(p, &q.ask, f, w),
            Role::Search => Briefing::search(p, &q.ask, &w.focus, f, w),
            Role::Compress => Briefing::compress(p, &q.ask, &w.last, f, w),
        }
    }
}

// mitra: implements Factory::counted
/// A cycle that started, counted: from the run before it (its cycles,
/// tip and stall) and after its sessions `c`.
pub fn counted(cycles: i64, tip: &Revision, stall: i64, c: Run) -> Run {
    Run { cycles: cycles + 1, stall: if c.tip == *tip { stall + 1 } else { 0 }, ..c }
}

// mitra: implements Factory::verdict
/// Done when Intuition says so and every check holds on what is committed.
pub fn verdict(w: Run, done: bool) -> Run {
    if done && Judge::holds(&w.tests, &w.tally) {
        ended(w, Stop::Done)
    } else {
        w
    }
}

// mitra: implements Factory::ended
pub fn ended(w: Run, s: Stop) -> Run {
    Run { stop: Some(s), ..w }
}

// mitra: implements Factory::stop_of
pub fn stop_of(w: &Run) -> Stop {
    w.stop.unwrap_or(Stop::OutOfBudget)
}

// mitra: implements Factory::add
pub fn add(a: Spent, b: Spent) -> Spent {
    Spent { tokens: a.tokens + b.tokens, seconds: a.seconds + b.seconds }
}

// mitra: implements Factory::faulted
/// A harness's failure: its cost counted, what it said logged.
pub fn faulted(w: Run, e: Fault) -> Run {
    Run { spent: add(w.spent, e.spent), log: noted(w.log.clone(), e.said), ..w }
}

// mitra: implements Factory::noted_run
pub fn noted_run(w: Run, l: Log) -> Run {
    Run { log: noted(w.log.clone(), l), ..w }
}

// mitra: implements Factory::no_code
pub fn no_code() -> Tree {
    Tree::default()
}

// mitra: implements Factory::noted
pub fn noted(l: Log, more: Log) -> Log {
    Log(l.0.into_iter().chain(more.0).collect())
}

// mitra: implements Factory::line
/// A log line: the cycle, the role, the cost, the tests, the verdicts,
/// the size, and the agent's summary.
pub fn line(cycle: i64, k: Role, x: &Session, t: &Tests, y: &Tally, n: i64) -> Log {
    Log::of(format!(
        "cycle {} {k:?}: {} tokens, {} s; tests {} run, {} failed, {} checks failed; {} explained, {} assumed, {} contradicted, {} unsupported, {} end-to-end unmeasured; size {n}{}; {}",
        cycle + 1,
        x.spent.tokens,
        x.spent.seconds,
        t.run,
        t.failed,
        t.lint,
        y.explained,
        y.assumed,
        y.contradicted,
        y.unsupported,
        y.unmeasured,
        if k == Role::Intuition { if x.done { "; says done" } else { "; says go on" } } else { "" },
        x.summary.text().replace('\n', " ")
    ))
}

// mitra: implements Factory::message
pub fn message(k: Role, x: &Session) -> Log {
    Log::of(format!("factory: {k:?}: {}", x.summary.text()))
}

// mitra: implements Factory::stopped
/// The report of a run with no branch: nothing built, the model as given.
pub fn stopped(q: &Request, f: Failure, l: Log) -> Report {
    Report {
        stop: Stop::Failed(f),
        cycles: 0,
        spent: Spent::default(),
        tests: Tests::default(),
        tally: Tally::default(),
        input: q.model.clone(),
        output: q.model.clone(),
        change: Diff::default(),
        lost: vec![],
        log: l,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(tests: Tests, tally: Tally) -> Run {
        Run {
            model: Model::default(),
            tree: Tree::default(),
            tip: Revision::default(),
            tests,
            tally,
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
    #[test]
    fn done_only_when_said_and_held() {
        let good = Tests { run: 2, ..Tests::default() };
        let advice = Tally { explained: 3, assumed: 1, unsupported: 2, ..Tally::default() };
        let unmeasured = Tally { explained: 3, unmeasured: 1, ..Tally::default() };
        let lint = Tests { lint: 1, ..good.clone() };
        assert_eq!(verdict(state(good.clone(), advice.clone()), true).stop, Some(Stop::Done), "advice does not block");
        assert_eq!(verdict(state(good.clone(), advice.clone()), false).stop, None);
        assert_eq!(verdict(state(good, unmeasured), true).stop, None);
        assert_eq!(verdict(state(lint, advice), true).stop, None);
    }

    #[test]
    fn spent_adds_up_and_a_stop_is_kept() {
        assert_eq!(add(Spent { tokens: 1, seconds: 2 }, Spent { tokens: 10, seconds: 20 }), Spent { tokens: 11, seconds: 22 });
        assert_eq!(stop_of(&ended(state(Tests::default(), Tally::default()), Stop::Stalled)), Stop::Stalled);
        assert_eq!(stop_of(&state(Tests::default(), Tally::default())), Stop::OutOfBudget);
    }
}
