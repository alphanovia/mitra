//! The factory (src/factory.mitra): a request in, a branch and a report
//! out, by cycles of Intuition, Search and Compress.

use crate::judge;
use crate::model::*;
use crate::world::{self, Build, Coder, Git, Machine, Mitra};

// mitra: implements Coder
/// A harness, whichever it is: the field type an Agent's `coder` has.
pub struct AnyCoder {
    pub harness: Box<dyn Coder>,
}

// mitra: implements Agent
/// A role: its harness (and the model it runs), and its own instructions.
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
/// The settings (folder, roles, budget), and as `..` the tools it runs.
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
            return Err(stopped(q, Failure::ModelRefused, l));
        }
        let a = &self.agents;
        if let Err(l) = self.machine.probe(&self.folder, &[&*a.intuition.coder.harness, &*a.search.coder.harness, &*a.compress.coder.harness]) {
            return Err(stopped(q, Failure::Environment, l));
        }
        match self.git.start(&self.folder, q) {
            Err(l) => Err(stopped(q, Failure::Git, l)),
            Ok(tip) => self.cycles(q, tip),
        }
    }

    // mitra: implements Factory::cycles
    /// The cycles, from no code, until the run stops; then the branch.
    pub fn cycles(&self, q: &Request, tip: Revision) -> Result<Delivery, Report> {
        let t = self.build.run(&no_code());
        let mut w = Run {
            model: q.model.clone(),
            tip,
            tally: self.mitra.explain(&q.model, &no_code(), &t),
            size: self.build.size(&q.model, &no_code()),
            tests: t,
            ..Run::default()
        };
        while w.stop.is_none() {
            w = self.cycle(q, w);
        }
        let report = self.reported(q, &w);
        match self.git.branch(&self.folder, &q.at, &w.tip, &q.output) {
            Err(l) => Err(Report { stop: Stop::Failed(Failure::Git), log: noted(&report.log, &l), ..report }),
            Ok(branch) => Ok(Delivery { branch, report }),
        }
    }

    // mitra: implements Factory::reported
    /// The report of the last state: how it stopped (out of budget if
    /// nothing stopped it), its cost and verdicts, the requested and
    /// output models, their diff, the promises lost, and the log.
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
    /// One cycle, unless the budget stops the run first: Intuition, then
    /// Search, then Compress; a cycle that changed nothing stalls.
    pub fn cycle(&self, q: &Request, w: Run) -> Run {
        if let Some(s) = self.over(&w) {
            return ended(w, s);
        }
        let i = self.session(q, Role::Intuition, w.clone());
        let s = if i.stop.is_some() { i } else { self.session(q, Role::Search, i) };
        let c = if s.stop.is_some() { s } else { self.session(q, Role::Compress, s) };
        Run { cycles: w.cycles + 1, stall: if c.tip == w.tip { w.stall + 1 } else { 0 }, ..c }
    }

    // mitra: implements Factory::session
    /// One session, unless the budget stops the run first; a harness that
    /// fails is tried once more, its cost counted each time.
    pub fn session(&self, q: &Request, k: Role, w: Run) -> Run {
        if let Some(s) = self.over(&w) {
            return ended(w, s);
        }
        let coder = &self.agent(k).coder.harness;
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
    /// What a session left, judged; after Intuition, its verdict.
    pub fn worked(&self, k: Role, w: Run, x: Session) -> Run {
        let done = x.done;
        let next = self.judged(k, w, x);
        if k == Role::Intuition {
            verdict(next, done)
        } else {
            next
        }
    }

    // mitra: implements Factory::judged
    /// The factory builds, tests and asks Mitra itself, and commits what
    /// the session left; the log gets a line.
    pub fn judged(&self, k: Role, w: Run, x: Session) -> Run {
        let t = self.build.run(&x.tree);
        let y = self.mitra.explain(&x.model, &x.tree, &t);
        let n = self.build.size(&x.model, &x.tree);
        match self.git.commit(&self.folder, &w.tip, k, &x.summary) {
            Err(l) => failed(w, Failure::Git, &Fault { said: l, spent: Spent::default() }),
            Ok(tip) => Run {
                spent: add(w.spent, x.spent),
                focus: if k == Role::Intuition { x.focus.clone() } else { w.focus.clone() },
                last: if k == Role::Search { self.git.change(&self.folder, &w.tip, &tip) } else { w.last.clone() },
                log: noted(&w.log, &line(w.cycles + 1, k, &x, &t, &y, n)),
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

    /// How the budget stops the run before the next step, if it does.
    fn over(&self, w: &Run) -> Option<Stop> {
        judge::over(&self.budget, w.cycles, w.stall, &w.spent)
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
            Role::Intuition => world::intuition(p, &q.ask, &self.folder, w),
            Role::Search => world::search(p, &q.ask, &w.focus, &self.folder, w),
            Role::Compress => world::compress(p, &q.ask, &w.last, &self.folder, w),
        }
    }
}

// mitra: implements Factory::failed
/// A tool that failed: the run stops as that failure, on the last
/// commit, the fault paid and told.
pub fn failed(w: Run, f: Failure, e: &Fault) -> Run {
    ended(faulted(w, e), Stop::Failed(f))
}

// mitra: implements Factory::faulted
pub fn faulted(w: Run, e: &Fault) -> Run {
    Run { spent: add(w.spent, e.spent), log: noted(&w.log, &e.said), ..w }
}

// mitra: implements Factory::verdict
/// Done when Intuition says so and every check holds on what is committed.
pub fn verdict(w: Run, done: bool) -> Run {
    if done && judge::holds(&w.tests, &w.tally) {
        ended(w, Stop::Done)
    } else {
        w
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

/// No code yet: the build from scratch.
pub fn no_code() -> Tree {
    Tree::default()
}

// mitra: implements Factory::noted
pub fn noted(l: &Log, more: &Log) -> Log {
    Log { lines: l.lines.iter().chain(&more.lines).cloned().collect() }
}

// mitra: implements Factory::line
/// A session's log line: its role, cost, tests, verdicts, size, and the
/// agent's summary.
pub fn line(cycle: i64, k: Role, x: &Session, t: &Tests, y: &Tally, n: i64) -> Log {
    let says = match (k, x.done) {
        (Role::Intuition, true) => "says done; ",
        (Role::Intuition, false) => "says go on; ",
        _ => "",
    };
    Log::of(format!(
        "cycle {cycle} {k}: {} tokens, {} s; tests {} run, {} failed; {} explained, {} assumed, {} contradicted, {} unsupported; size {n}; {says}{}",
        x.spent.tokens,
        x.spent.seconds,
        t.run,
        t.failed,
        y.explained,
        y.assumed,
        y.contradicted,
        y.unsupported,
        x.summary.lines.join(" ")
    ))
}

// mitra: implements Factory::stopped
/// The report of a run stopped before any session, with no branch.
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
