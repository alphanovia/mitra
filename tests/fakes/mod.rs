//! Fake tools for the factory's tests: one shared world, scripted sessions.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use mitra_factory::*;

/// What a scripted session does.
#[derive(Clone, Debug)]
pub enum Step {
    /// It works: changes the folder or not, says done or not, its focus,
    /// its tokens.
    Work { change: bool, done: bool, focus: &'static str, tokens: u64 },
    /// The harness fails, after these tokens.
    Fail { tokens: u64 },
}

pub fn work(change: bool, done: bool) -> Step {
    Step::Work { change, done, focus: "", tokens: 10 }
}

#[derive(Default)]
pub struct World {
    pub check: Option<Log>,
    pub probe: Option<Log>,
    pub start: Option<Log>,
    pub commit: Option<Log>,
    pub branch: Option<Log>,
    pub tests: Tests,
    pub tally: Tally,
    /// What the next commit holds: a session changed the folder.
    pub dirty: bool,
    pub commits: u64,
    /// The model's name after the last change.
    pub model: String,
    pub briefs: Vec<(Role, String)>,
    pub scripts: [VecDeque<Step>; 3],
}

pub type Shared = Rc<RefCell<World>>;

/// A world where tests pass and Mitra explains everything.
pub fn world() -> Shared {
    Rc::new(RefCell::new(World {
        tests: Tests { run: 3, failed: 0, said: Log("3 passed".into()) },
        tally: Tally { explained: 5, said: Log("5 explained".into()), ..Tally::default() },
        model: "m0".into(),
        ..World::default()
    }))
}

fn index(k: Role) -> usize {
    match k {
        Role::Intuition => 0,
        Role::Search => 1,
        Role::Compress => 2,
    }
}

pub fn script(w: &Shared, k: Role, steps: Vec<Step>) {
    w.borrow_mut().scripts[index(k)] = steps.into();
}

pub fn model(name: &str) -> Model {
    Model { root: PathBuf::from(name), entry: PathBuf::from("src/m.mitra") }
}

struct FakeCoder(Shared, Role);
impl Coder for FakeCoder {
    fn work(&self, b: &Brief, _f: &Folder) -> Result<Session, Fault> {
        let mut w = self.0.borrow_mut();
        w.briefs.push((self.1, b.0.clone()));
        let step = w.scripts[index(self.1)].pop_front().unwrap_or(work(false, false));
        match step {
            Step::Fail { tokens } => Err(Fault { said: Log(format!("{:?} harness failed", self.1)), spent: Spent { tokens, seconds: 1 } }),
            Step::Work { change, done, focus, tokens } => {
                if change {
                    w.dirty = true;
                    let n = w.commits + 1;
                    w.model = format!("m{n}");
                }
                Ok(Session {
                    model: model(&w.model),
                    tree: Tree(PathBuf::from("tree")),
                    done,
                    focus: Focus(focus.into()),
                    summary: Log(format!("{:?} did its part", self.1)),
                    spent: Spent { tokens, seconds: 1 },
                })
            }
        }
    }
}

struct FakeGit(Shared);
impl Git for FakeGit {
    fn start(&self, _f: &Folder, _q: &Request) -> Result<Revision, Log> {
        self.0.borrow().start.clone().map_or(Ok(Revision("r0".into())), Err)
    }
    fn commit(&self, _f: &Folder, tip: &Revision, _k: Role, _s: &Log) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        if let Some(l) = &w.commit {
            return Err(l.clone());
        }
        if !w.dirty {
            return Ok(tip.clone());
        }
        w.dirty = false;
        w.commits += 1;
        Ok(Revision(format!("r{}", w.commits)))
    }
    fn change(&self, _f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff(format!("{}..{}", from.0, to.0))
    }
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        Diff(format!("{} -> {}", old.root.display(), new.root.display()))
    }
    fn branch(&self, _f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        match &self.0.borrow().branch {
            Some(l) => Err(l.clone()),
            None => Ok(Branch { name: to.0.clone(), from: from.clone(), tip: tip.clone() }),
        }
    }
}

struct FakeMitra(Shared);
impl Mitra for FakeMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        self.0.borrow().check.clone().map_or(Ok(m.clone()), Err)
    }
    fn explain(&self, _m: &Model, _t: &Tree, _r: &Tests) -> Tally {
        self.0.borrow().tally.clone()
    }
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        if old == new {
            vec![]
        } else {
            vec![Promise(format!("ensure of {}", old.root.display()))]
        }
    }
}

struct FakeBuild(Shared);
impl Build for FakeBuild {
    fn run(&self, _t: &Tree) -> Tests {
        self.0.borrow().tests.clone()
    }
    fn size(&self, _m: &Model, _t: &Tree) -> u64 {
        10
    }
}

struct FakeMachine(Shared);
impl Machine for FakeMachine {
    fn probe(&self, f: &Folder, _cs: &[&dyn Coder]) -> Result<Folder, Log> {
        self.0.borrow().probe.clone().map_or(Ok(f.clone()), Err)
    }
}

pub fn budget() -> Budget {
    Budget { cycles: 4, tokens: 10_000, seconds: 10_000, stall: 2 }
}

pub fn factory(w: &Shared, budget: Budget) -> Factory {
    let agent = |k: Role| Agent { coder: Box::new(FakeCoder(w.clone(), k)), prompt: Prompt(format!("You are the {k:?}.")) };
    Factory {
        folder: Folder { root: PathBuf::from("work"), entry: PathBuf::from("src/m.mitra") },
        agents: Agents { intuition: agent(Role::Intuition), search: agent(Role::Search), compress: agent(Role::Compress) },
        budget,
        git: Box::new(FakeGit(w.clone())),
        mitra: Box::new(FakeMitra(w.clone())),
        build: Box::new(FakeBuild(w.clone())),
        machine: Box::new(FakeMachine(w.clone())),
    }
}

pub fn request() -> Request {
    Request { model: model("m0"), ask: Prompt("Build it in Rust.".into()), at: Revision("r0".into()), output: Location("out".into()) }
}

/// A run's state after the request's commit, before any cycle.
pub fn start() -> Run {
    Run { model: model("m0"), tip: Revision("r0".into()), ..Run::default() }
}

pub fn report(r: &Result<Delivery, Report>) -> &Report {
    match r {
        Ok(d) => &d.report,
        Err(p) => p,
    }
}
