//! The factory: a request in, a branch and a report out (factory.mitra).

use crate::judge;
use crate::model::*;
use crate::world::{briefing, Build, Coder, Git, Machine, Mitra};

// mitra: implements Agent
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

/// The settings, and the tools the factory runs.
// mitra: implements Factory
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
    pub fn run(&self, q: &Request) -> Result<Delivery, Report> {
        if let Err(l) = self.mitra.check(&q.model) {
            return Err(Self::stopped(q, Failure::ModelRefused, l));
        }
        let coders: [&dyn Coder; 3] = [
            self.agents.intuition.coder.as_ref(),
            self.agents.search.coder.as_ref(),
            self.agents.compress.coder.as_ref(),
        ];
        if let Err(l) = self.machine.probe(&self.folder, &coders) {
            return Err(Self::stopped(q, Failure::Environment, l));
        }
        match self.git.start(&self.folder, q) {
            Err(l) => Err(Self::stopped(q, Failure::Git, l)),
            Ok(tip) => self.cycles(q, tip),
        }
    }

    // mitra: implements Factory::cycles
    pub fn cycles(&self, q: &Request, tip: Revision) -> Result<Delivery, Report> {
        let tree = Self::no_code();
        let t = self.build.run(&tree);
        let mut w = Run {
            model: q.model.clone(),
            tally: self.mitra.explain(&q.model, &tree, &t),
            size: self.build.size(&q.model, &tree),
            tree,
            tip,
            tests: t,
            cycles: 0,
            stall: 0,
            spent: Spent::default(),
            focus: Self::no_focus(),
            last: Self::no_diff(),
            stop: None,
            log: Self::empty_log(),
        };
        while w.stop.is_none() {
            w = self.cycle(q, w);
        }
        let report = Report {
            stop: Self::stop_of(&w),
            cycles: w.cycles,
            spent: w.spent,
            change: self.git.diff(&q.model, &w.model),
            lost: self.mitra.lost(&q.model, &w.model),
            input: q.model.clone(),
            output: w.model.clone(),
            tests: w.tests.clone(),
            tally: w.tally.clone(),
            log: w.log.clone(),
        };
        match self.git.branch(&self.folder, &q.at, &w.tip, &q.output) {
            Err(l) => Err(Report { stop: Stop::Failed(Failure::Git), log: report.log.noted(&l), ..report }),
            Ok(b) => Ok(Delivery { branch: b, report }),
        }
    }

    /// One cycle, unless the budget stops the run first.
    // mitra: implements Factory::cycle
    pub fn cycle(&self, q: &Request, w: Run) -> Run {
        if let Some(s) = judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return Self::ended(w, s);
        }
        let i = self.session(q, Role::Intuition, w.clone());
        let s = if i.stop.is_some() { i } else { self.session(q, Role::Search, i) };
        let c = if s.stop.is_some() { s } else { self.session(q, Role::Compress, s) };
        let stall = if c.tip == w.tip { w.stall + 1 } else { 0 };
        Run { cycles: w.cycles + 1, stall, ..c }
    }

    /// One session, unless the budget stops the run first; a failed
    /// harness is tried once more.
    // mitra: implements Factory::session
    pub fn session(&self, q: &Request, k: Role, w: Run) -> Run {
        if let Some(s) = judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return Self::ended(w, s);
        }
        let coder = self.coder(k);
        match coder.work(&self.brief(q, k, &w), &self.folder) {
            Ok(x) => self.worked(k, w, x),
            Err(e) => {
                let w1 = Self::faulted(w, &e);
                match coder.work(&self.brief(q, k, &w1), &self.folder) {
                    Ok(x) => self.worked(k, w1, x),
                    Err(e2) => Self::ended(Self::faulted(w1, &e2), Stop::Failed(Failure::Harness)),
                }
            }
        }
    }

    // mitra: implements Factory::worked
    pub fn worked(&self, k: Role, w: Run, x: Session) -> Run {
        let done = x.done;
        let next = self.judged(k, w, x);
        if k == Role::Intuition { Self::verdict(next, done) } else { next }
    }

    // mitra: implements Factory::faulted
    pub fn faulted(w: Run, e: &Fault) -> Run {
        Run { spent: Self::add(w.spent, e.spent), log: w.log.noted(&e.said), ..w }
    }

    /// The factory builds, tests, asks Mitra and commits.
    // mitra: implements Factory::judged
    pub fn judged(&self, k: Role, w: Run, x: Session) -> Run {
        let t = self.build.run(&x.tree);
        let y = self.mitra.explain(&x.model, &x.tree, &t);
        let n = self.build.size(&x.model, &x.tree);
        match self.git.commit(&self.folder, &w.tip, &Self::message(k, &x)) {
            Err(l) => Self::ended(Self::noted_run(w, &l), Stop::Failed(Failure::Git)),
            Ok(tip) => {
                let line = Self::line(w.cycles + 1, k, &x, &t, &y, n);
                Run {
                    last: if k == Role::Search { self.git.change(&self.folder, &w.tip, &tip) } else { w.last.clone() },
                    focus: if k == Role::Intuition { x.focus.clone() } else { w.focus.clone() },
                    spent: Self::add(w.spent, x.spent),
                    log: w.log.noted(&line),
                    model: x.model,
                    tree: x.tree,
                    tip,
                    tests: t,
                    tally: y,
                    size: n,
                    ..w
                }
            }
        }
    }

    /// Done when Intuition says so and every check holds.
    // mitra: implements Factory::verdict
    pub fn verdict(w: Run, done: bool) -> Run {
        if done && judge::holds(&w.tests, &w.tally) { Self::ended(w, Stop::Done) } else { w }
    }

    // mitra: implements Factory::coder
    pub fn coder(&self, k: Role) -> &dyn Coder {
        match k {
            Role::Intuition => self.agents.intuition.coder.as_ref(),
            Role::Search => self.agents.search.coder.as_ref(),
            Role::Compress => self.agents.compress.coder.as_ref(),
        }
    }

    // mitra: implements Factory::brief
    pub fn brief(&self, q: &Request, k: Role, w: &Run) -> Brief {
        match k {
            Role::Intuition => briefing::intuition(&self.agents.intuition.prompt, &q.ask, &self.folder, w),
            Role::Search => briefing::search(&self.agents.search.prompt, &q.ask, &w.focus, &self.folder, w),
            Role::Compress => briefing::compress(&self.agents.compress.prompt, &q.ask, &w.last, &self.folder, w),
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

    // mitra: implements Factory::noted_run
    pub fn noted_run(w: Run, l: &Log) -> Run {
        Run { log: w.log.noted(l), ..w }
    }

    // mitra: implements Factory::no_code
    pub fn no_code() -> Tree { Tree::default() }
    // mitra: implements Factory::no_focus
    pub fn no_focus() -> Focus { Focus::default() }
    // mitra: implements Factory::no_diff
    pub fn no_diff() -> Diff { Diff::default() }
    // mitra: implements Factory::empty_log
    pub fn empty_log() -> Log { Log::default() }

    /// A line per session: `cycle N Role: T tokens, S s; ...`.
    // mitra: implements Factory::line
    pub fn line(cycle: u64, k: Role, x: &Session, t: &Tests, y: &Tally, n: u64) -> Log {
        Log(format!(
            "cycle {cycle} {k:?}: {} tokens, {} s; tests {} run, {} failed; mitra {} explained, {} assumed, {} contradicted, {} unsupported; size {n}; {}",
            x.spent.tokens, x.spent.seconds, t.run, t.failed,
            y.explained, y.assumed, y.contradicted, y.unsupported,
            x.summary.0.replace('\n', " ")
        ))
    }

    /// A commit's message: its role and the agent's summary.
    // mitra: implements Factory::message
    pub fn message(k: Role, x: &Session) -> Log {
        Log(format!("{}: {}", format!("{k:?}").to_lowercase(), x.summary.0))
    }

    /// The report of a run with no branch.
    // mitra: implements Factory::stopped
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
}
