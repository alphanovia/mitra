//! The factory's loop (`src/factory.mitra`): a request in, a branch and a
//! report out, by cycles of Intuition, Search and Compress.

use crate::judge::Judge;
use crate::model::*;
use crate::world::{Briefing, Build, Coder, Git, Machine, Mitra};

// mitra: implements Agent
/// A role: its harness and model, and its own instructions.
pub struct Agent {
    pub coder: Box<dyn Coder>,
    pub prompt: Prompt,
}

// mitra: implements Agents
pub struct Agents {
    pub intuition: Agent,
    pub search: Agent,
    pub compress: Agent,
}

// mitra: implements Factory
/// The settings, and the tools the run uses.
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
    pub fn run(&self, q: &Request) -> Result<Delivery, Report> {
        if let Err(l) = self.mitra.check(&q.model) {
            return Err(Factory::stopped(q, Failure::ModelRefused, &l));
        }
        let coders: [&dyn Coder; 3] =
            [&*self.agents.intuition.coder, &*self.agents.search.coder, &*self.agents.compress.coder];
        if let Err(l) = self.machine.probe(&self.folder, &coders) {
            return Err(Factory::stopped(q, Failure::Environment, &l));
        }
        match self.git.start(&self.folder, q) {
            Err(l) => Err(Factory::stopped(q, Failure::Git, &l)),
            Ok(tip) => self.cycles(q, tip),
        }
    }

    // mitra: implements Factory::cycles
    /// The cycles, from no code, until the run stops; then the branch.
    pub fn cycles(&self, q: &Request, tip: Revision) -> Result<Delivery, Report> {
        let code = self.no_code();
        let t = self.build.run(&code);
        let tally = self.mitra.explain(&q.model, &code, &t);
        let size = self.build.size(&q.model, &code);
        let mut w = Run {
            model: q.model.clone(),
            tree: code,
            tip,
            tests: t,
            tally,
            size,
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
        let report = self.reported(q, &w);
        match self.git.branch(&self.folder, &q.at, &w.tip, &q.output) {
            Err(l) => Err(Report { stop: Stop::Failed(Failure::Git), log: Factory::noted(&report.log, &l), ..report }),
            Ok(b) => Ok(Delivery { branch: b, report }),
        }
    }

    // mitra: implements Factory::reported
    /// The report of the last state.
    pub fn reported(&self, q: &Request, last: &Run) -> Report {
        Report {
            stop: last.stop.unwrap_or(Stop::OutOfBudget),
            cycles: last.cycles,
            spent: last.spent,
            tests: last.tests.clone(),
            tally: last.tally.clone(),
            input: q.model.clone(),
            output: last.model.clone(),
            change: self.git.diff(&q.model, &last.model),
            lost: self.mitra.lost(&q.model, &last.model),
            log: last.log.clone(),
        }
    }

    // mitra: implements Factory::cycle
    /// One cycle, unless the budget stops the run first.
    pub fn cycle(&self, q: &Request, w: Run) -> Run {
        if let Some(s) = Judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return Factory::ended(w, s);
        }
        let i = self.session(q, Role::Intuition, w.clone());
        let s = if i.stop.is_some() { i } else { self.session(q, Role::Search, i) };
        let c = if s.stop.is_some() { s } else { self.session(q, Role::Compress, s) };
        Run { cycles: w.cycles + 1, stall: if c.tip == w.tip { w.stall + 1 } else { 0 }, ..c }
    }

    // mitra: implements Factory::session
    /// One session, unless the budget stops the run first; a harness that
    /// fails is tried once more.
    pub fn session(&self, q: &Request, k: Role, w: Run) -> Run {
        if let Some(s) = Judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return Factory::ended(w, s);
        }
        let coder = &self.agent(k).coder;
        match coder.work(&self.brief(q, k, &w), &self.folder) {
            Ok(x) => self.worked(k, w, x),
            Err(e) => {
                let again = Factory::faulted(w, &e);
                match coder.work(&self.brief(q, k, &again), &self.folder) {
                    Ok(x) => self.worked(k, again, x),
                    Err(e2) => Factory::failed(again, Failure::Harness, &e2),
                }
            }
        }
    }

    // mitra: implements Factory::worked
    pub fn worked(&self, k: Role, w: Run, x: Session) -> Run {
        let done = x.done;
        let next = self.judged(k, w, x);
        if k == Role::Intuition { Factory::verdict(next, done) } else { next }
    }

    // mitra: implements Factory::judged
    /// Build, test, ask Mitra, and commit what the session left.
    pub fn judged(&self, k: Role, w: Run, x: Session) -> Run {
        let t = self.build.run(&x.tree);
        let y = self.mitra.explain(&x.model, &x.tree, &t);
        let n = self.build.size(&x.model, &x.tree);
        match self.git.commit(&self.folder, &w.tip, k, &x.summary) {
            Err(l) => Factory::failed(w, Failure::Git, &Fault { said: l, spent: Spent::default() }),
            Ok(tip) => {
                let last = if k == Role::Search { self.git.change(&self.folder, &w.tip, &tip) } else { w.last.clone() };
                let log = Factory::noted(&w.log, &Factory::line(w.cycles + 1, k, &x, &t, &y, n));
                Run {
                    model: x.model.clone(),
                    tree: x.tree.clone(),
                    tip,
                    tests: t,
                    tally: y,
                    size: n,
                    spent: Factory::add(w.spent, x.spent),
                    focus: if k == Role::Intuition { x.focus.clone() } else { w.focus.clone() },
                    last,
                    log,
                    ..w
                }
            }
        }
    }

    // mitra: implements Factory::failed
    /// A tool that failed: the run stops as that failure, the fault paid and told.
    pub fn failed(w: Run, f: Failure, e: &Fault) -> Run {
        Factory::ended(Factory::faulted(w, e), Stop::Failed(f))
    }

    // mitra: implements Factory::faulted
    pub fn faulted(w: Run, e: &Fault) -> Run {
        Run { spent: Factory::add(w.spent, e.spent), log: Factory::noted(&w.log, &e.said), ..w }
    }

    // mitra: implements Factory::verdict
    /// Done when Intuition says so and every check holds; else go on.
    pub fn verdict(w: Run, done: bool) -> Run {
        if done && Judge::holds(&w.tests, &w.tally) { Factory::ended(w, Stop::Done) } else { w }
    }

    // mitra: implements Factory::agent
    pub fn agent(&self, k: Role) -> &Agent {
        match k {
            Role::Intuition => &self.agents.intuition,
            Role::Search => &self.agents.search,
            Role::Compress => &self.agents.compress,
        }
    }

    // mitra: implements Factory::brief
    pub fn brief(&self, q: &Request, k: Role, w: &Run) -> Brief {
        let p = &self.agent(k).prompt;
        match k {
            Role::Intuition => Briefing::intuition(p, &q.ask, &self.folder, w),
            Role::Search => Briefing::search(p, &q.ask, &w.focus, &self.folder, w),
            Role::Compress => Briefing::compress(p, &q.ask, &w.last, &self.folder, w),
        }
    }

    // mitra: implements Factory::ended
    pub fn ended(w: Run, s: Stop) -> Run {
        Run { stop: Some(s), ..w }
    }

    // mitra: implements Factory::add
    pub fn add(a: Spent, b: Spent) -> Spent {
        Spent { tokens: a.tokens + b.tokens, seconds: a.seconds + b.seconds }
    }

    /// The code before any session: the work folder, its sources cleared.
    pub fn no_code(&self) -> Tree {
        Tree { dir: self.folder.root.clone() }
    }

    // mitra: implements Factory::noted
    pub fn noted(l: &Log, more: &Log) -> Log {
        Log { lines: l.lines.iter().chain(more.lines.iter()).cloned().collect() }
    }

    // mitra: implements Factory::line
    /// `cycle N Role: T tokens, S s; tests …; mitra …; size N; summary`.
    pub fn line(cycle: i64, k: Role, x: &Session, t: &Tests, y: &Tally, n: i64) -> Log {
        let summary = x.summary.lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        Log {
            lines: vec![format!(
                "cycle {cycle} {}: {} tokens, {} s; tests {} run, {} failed; mitra {} explained, {} assumed, {} contradicted, {} unsupported; size {n}; {summary}",
                k.name(),
                x.spent.tokens,
                x.spent.seconds,
                t.run,
                t.failed,
                y.explained,
                y.assumed,
                y.contradicted,
                y.unsupported,
            )],
        }
    }

    // mitra: implements Factory::stopped
    /// The report of a run with no branch.
    pub fn stopped(q: &Request, f: Failure, l: &Log) -> Report {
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
            log: l.clone(),
        }
    }
}
