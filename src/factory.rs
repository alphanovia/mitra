//! The factory (factory.mitra): a request in, a branch and a report out,
//! by cycles of Intuition, Search and Compress.

use crate::judge;
use crate::model::*;
use crate::world::{briefing, Build, Coder, Git, Machine, Mitra};

/// A role: its harness and model, and its own instructions.
// mitra: implements Agent
pub struct Agent {
    pub coder: Box<dyn Coder>,
    pub prompt: Prompt,
}

pub struct Agents {
    pub intuition: Agent,
    pub search: Agent,
    pub compress: Agent,
}

/// The settings, and the tools the factory runs.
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
    /// A request. An Err is a run with no branch; its report says why.
    // mitra: implements Factory::run
    pub fn run(&self, q: &Request) -> Result<Delivery, Report> {
        if let Err(l) = self.mitra.check(&q.model) {
            return Err(stopped(q, Failure::ModelRefused, &l));
        }
        let a = &self.agents;
        let coders = [&*a.intuition.coder, &*a.search.coder, &*a.compress.coder];
        if let Err(l) = self.machine.probe(&self.folder, &coders) {
            return Err(stopped(q, Failure::Environment, &l));
        }
        match self.git.start(&self.folder, q) {
            Err(l) => Err(stopped(q, Failure::Git, &l)),
            Ok(tip) => self.cycles(q, tip),
        }
    }

    /// The cycles, from no code, until the run stops.
    // mitra: implements Factory::cycles
    pub fn cycles(&self, q: &Request, tip: Revision) -> Result<Delivery, Report> {
        let none = no_code();
        let t = self.build.run(&none);
        let mut w = Run {
            model: q.model.clone(),
            tally: self.mitra.explain(&q.model, &none, &t),
            size: self.build.size(&q.model, &none),
            tree: none,
            tip,
            tests: t,
            ..Run::default()
        };
        while w.stop.is_none() {
            w = self.cycle(q, w);
        }
        let report = self.reported(q, &w);
        match self.git.branch(&self.folder, &q.at, &w.tip, &q.output) {
            Err(l) => Err(Report { stop: Stop::Failed(Failure::Git), log: noted(&report.log, &l), ..report }),
            Ok(b) => Ok(Delivery { branch: b, report }),
        }
    }

    /// The report of the last state.
    // mitra: implements Factory::reported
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

    /// One cycle, unless the budget stops the run first.
    // mitra: implements Factory::cycle
    pub fn cycle(&self, q: &Request, w: Run) -> Run {
        if let Some(s) = judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return ended(w, s);
        }
        let i = self.session(q, Role::Intuition, w.clone());
        let s = if i.stop.is_some() { i } else { self.session(q, Role::Search, i) };
        let c = if s.stop.is_some() { s } else { self.session(q, Role::Compress, s) };
        Run { cycles: w.cycles + 1, stall: if c.tip == w.tip { w.stall + 1 } else { 0 }, ..c }
    }

    /// One session, unless the budget stops the run first; a harness that
    /// fails is tried once more, its cost counted each time.
    // mitra: implements Factory::session
    pub fn session(&self, q: &Request, k: Role, w: Run) -> Run {
        if let Some(s) = judge::over(&self.budget, w.cycles, w.stall, &w.spent) {
            return ended(w, s);
        }
        let coder = &self.agent(k).coder;
        match coder.work(&self.brief(q, k, &w), &self.folder) {
            Ok(x) => self.worked(k, w, x),
            Err(e) => {
                let w = faulted(w, &e);
                match coder.work(&self.brief(q, k, &w), &self.folder) {
                    Ok(x) => self.worked(k, w, x),
                    Err(e2) => failed(w, Failure::Harness, &e2),
                }
            }
        }
    }

    // mitra: implements Factory::worked
    pub fn worked(&self, k: Role, w: Run, x: Session) -> Run {
        let next = self.judged(k, w, &x);
        if k == Role::Intuition {
            verdict(next, x.done)
        } else {
            next
        }
    }

    /// Built, tested, judged by Mitra and committed by the factory itself.
    // mitra: implements Factory::judged
    pub fn judged(&self, k: Role, w: Run, x: &Session) -> Run {
        let t = self.build.run(&x.tree);
        let y = self.mitra.explain(&x.model, &x.tree, &t);
        let n = self.build.size(&x.model, &x.tree);
        match self.git.commit(&self.folder, &w.tip, k, &x.summary) {
            Err(l) => failed(w, Failure::Git, &Fault { said: l, spent: Spent::default() }),
            Ok(tip) => Run {
                model: x.model.clone(),
                tree: x.tree.clone(),
                spent: add(w.spent, x.spent),
                focus: if k == Role::Intuition { x.focus.clone() } else { w.focus.clone() },
                last: if k == Role::Search { self.git.change(&self.folder, &w.tip, &tip) } else { w.last.clone() },
                log: noted(&w.log, &line(w.cycles + 1, k, x, &t, &y, n)),
                tip,
                tests: t,
                tally: y,
                size: n,
                ..w
            },
        }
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
            Role::Intuition => briefing::intuition(p, &q.ask, &self.folder, w),
            Role::Search => briefing::search(p, &q.ask, &w.focus, &self.folder, w),
            Role::Compress => briefing::compress(p, &q.ask, &w.last, &self.folder, w),
        }
    }
}

/// Done when Intuition says so and every check holds; else the run goes on.
// mitra: implements Factory::verdict
pub fn verdict(w: Run, done: bool) -> Run {
    if done && judge::holds(&w.tests, &w.tally) {
        ended(w, Stop::Done)
    } else {
        w
    }
}

/// A tool that failed: the run stops as that failure, the fault paid and told.
// mitra: implements Factory::failed
pub fn failed(w: Run, f: Failure, e: &Fault) -> Run {
    ended(faulted(w, e), Stop::Failed(f))
}

// mitra: implements Factory::faulted
pub fn faulted(w: Run, e: &Fault) -> Run {
    Run { spent: add(w.spent, e.spent), log: noted(&w.log, &e.said), ..w }
}

// mitra: implements Factory::ended
pub fn ended(w: Run, s: Stop) -> Run {
    Run { stop: Some(s), ..w }
}

// mitra: implements Factory::add
pub fn add(a: Spent, b: Spent) -> Spent {
    Spent { tokens: a.tokens + b.tokens, seconds: a.seconds + b.seconds }
}

/// The code before any session: none.
pub fn no_code() -> Tree {
    Tree::default()
}

/// A log with `more` as its last lines.
// mitra: implements Factory::noted
pub fn noted(l: &Log, more: &Log) -> Log {
    let more = more.0.trim();
    if l.0.is_empty() {
        Log(more.to_string())
    } else {
        Log(format!("{}\n{more}", l.0))
    }
}

/// A session's line: role, cost, tests, verdicts, size and summary.
// mitra: implements Factory::line
pub fn line(cycle: u64, k: Role, x: &Session, t: &Tests, y: &Tally, n: u64) -> Log {
    let says = match (k, x.done) {
        (Role::Intuition, true) => "says done; ",
        (Role::Intuition, false) => "says go on; ",
        _ => "",
    };
    Log(format!(
        "cycle {cycle} {k:?}: {} tokens, {} s; tests {} run, {} failed; {} explained, {} assumed, {} contradicted, {} unsupported; size {n}; {says}{}",
        x.spent.tokens, x.spent.seconds, t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported,
        x.summary.0.split_whitespace().collect::<Vec<_>>().join(" ")
    ))
}

/// The report of a run that stopped before any session.
// mitra: implements Factory::stopped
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
        log: noted(&Log::default(), l),
    }
}
