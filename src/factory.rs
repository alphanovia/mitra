//! The factory (`src/factory.mitra`): a request in, a branch and a
//! report out, by cycles of Intuition, Search and Compress.

use crate::judge::Judge;
use crate::model::*;
use crate::world::{AnyCoder, Briefing, Build, Coder, Git, Machine, Mitra};

// mitra: implements Agent
/// A role: its harness and model, and its own instructions.
pub struct Agent {
    pub coder: AnyCoder,
    pub prompt: Prompt,
}

// mitra: implements Agents
pub struct Agents {
    pub intuition: Agent,
    pub search: Agent,
    pub compress: Agent,
}

// mitra: implements Factory
/// The settings, and (the model's `..`) the tools a run uses.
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
        let a = &self.agents;
        let coders: [&dyn Coder; 3] = [&a.intuition.coder, &a.search.coder, &a.compress.coder];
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
        let tests = self.build.run(&code);
        let mut w = Run {
            model: q.model.clone(),
            tally: self.mitra.explain(&q.model, &code, &tests),
            size: self.build.size(&q.model, &code),
            tree: code,
            tip,
            tests,
            cycles: 0,
            stall: 0,
            spent: Spent::default(),
            focus: Factory::no_focus(),
            last: Factory::no_diff(),
            stop: None,
            log: Factory::empty_log(),
        };
        while w.stop.is_none() {
            w = self.cycle(q, w);
        }
        let report = self.reported(q, &w);
        match self.git.branch(&self.folder, &q.at, &w.tip, &q.output) {
            Err(l) => Err(Report { stop: Stop::Failed(Failure::Git), log: Factory::noted(&report.log, &l), ..report }),
            Ok(branch) => Ok(Delivery { branch, report }),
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
        let stall = if c.tip == w.tip { w.stall + 1 } else { 0 };
        Run { cycles: w.cycles + 1, stall, ..c }
    }

    // mitra: implements Factory::session
    /// One session, unless the budget stops the run first; a harness that
    /// fails is tried once more, its cost counted each time.
    pub fn session(&self, q: &Request, k: Role, w: Run) -> Run {
        if let Some(s) = Judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return Factory::ended(w, s);
        }
        let coder = &self.agent(k).coder;
        match coder.work(&self.brief(q, k, &w), &self.folder) {
            Ok(x) => self.worked(k, w, x),
            Err(e) => {
                let w = Factory::faulted(w, &e);
                match coder.work(&self.brief(q, k, &w), &self.folder) {
                    Ok(x) => self.worked(k, w, x),
                    Err(e2) => Factory::failed(w, Failure::Harness, &e2),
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

    // mitra: implements Factory::failed
    /// A tool that failed: the run stops as that failure, on the last
    /// commit, the fault paid and told.
    pub fn failed(w: Run, f: Failure, e: &Fault) -> Run {
        Factory::ended(Factory::faulted(w, e), Stop::Failed(f))
    }

    // mitra: implements Factory::faulted
    pub fn faulted(w: Run, e: &Fault) -> Run {
        Run { spent: Factory::add(w.spent, e.spent), log: Factory::noted(&w.log, &e.said), ..w }
    }

    // mitra: implements Factory::judged
    /// The factory builds, tests and asks Mitra itself, and commits what
    /// the session left.
    pub fn judged(&self, k: Role, w: Run, x: Session) -> Run {
        let t = self.build.run(&x.tree);
        let y = self.mitra.explain(&x.model, &x.tree, &t);
        let n = self.build.size(&x.model, &x.tree);
        match self.git.commit(&self.folder, &w.tip, k, &x.summary) {
            Err(l) => Factory::failed(w, Failure::Git, &Fault { said: l, spent: Spent::default() }),
            Ok(tip) => {
                let line = Factory::line(w.cycles + 1, k, &x, &t, &y, n);
                Run {
                    focus: if k == Role::Intuition { x.focus.clone() } else { w.focus.clone() },
                    last: if k == Role::Search { self.git.change(&self.folder, &w.tip, &tip) } else { w.last.clone() },
                    log: Factory::noted(&w.log, &line),
                    spent: Factory::add(w.spent, x.spent),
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

    /// The work folder before any session: the build's sources cleared.
    pub fn no_code(&self) -> Tree {
        Tree { dir: self.folder.root.clone() }
    }

    pub fn no_focus() -> Focus {
        Focus::default()
    }

    pub fn no_diff() -> Diff {
        Diff::default()
    }

    pub fn empty_log() -> Log {
        Log::default()
    }

    // mitra: implements Factory::noted
    pub fn noted(l: &Log, more: &Log) -> Log {
        Log { lines: l.lines.iter().chain(&more.lines).cloned().collect() }
    }

    // mitra: implements Factory::line
    /// `cycle N Role: T tokens, S s; tests …; mitra …; size N; summary`.
    pub fn line(cycle: i64, k: Role, x: &Session, t: &Tests, y: &Tally, n: i64) -> Log {
        Log {
            lines: vec![format!(
                "cycle {cycle} {}: {} tokens, {} s; tests {}; mitra {}; size {n}; {}",
                k.name(),
                x.spent.tokens,
                x.spent.seconds,
                t.counts(),
                y.counts(),
                x.summary.one_line()
            )],
        }
    }

    // mitra: implements Factory::stopped
    /// The report of a run that stopped before any session.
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
