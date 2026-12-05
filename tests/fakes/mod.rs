//! Fake tools: they play what a test gives them and call nothing.
#![allow(dead_code)]

use mitra_factory::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

/// The tree whose tests all pass and that Mitra fully explains.
pub const GOOD: &str = "good";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Commit {
    New,
    Same,
    Fail,
}

#[derive(Default)]
pub struct GitState {
    pub start_fails: bool,
    pub branch_fails: bool,
    pub commits: VecDeque<Commit>,
    pub made: u64,
}

#[derive(Clone, Default)]
pub struct FakeGit(pub Rc<RefCell<GitState>>);

impl Git for FakeGit {
    fn start(&self, _f: &Folder, _q: &Request) -> Result<Revision, Log> {
        if self.0.borrow().start_fails { Err(Log::new("git: clone failed")) } else { Ok(Revision::new("r0")) }
    }
    fn commit(&self, _f: &Folder, tip: &Revision, _k: Role, _s: &Log) -> Result<Revision, Log> {
        let mut s = self.0.borrow_mut();
        match s.commits.pop_front().unwrap_or(Commit::New) {
            Commit::Same => Ok(tip.clone()),
            Commit::Fail => Err(Log::new("git: commit failed")),
            Commit::New => {
                s.made += 1;
                Ok(Revision(format!("r{}", s.made)))
            }
        }
    }
    fn change(&self, _f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff(format!("{}..{}", from.0, to.0))
    }
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        Diff(format!("{} -> {}", old.0, new.0))
    }
    fn branch(&self, _f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        if self.0.borrow().branch_fails {
            Err(Log::new("git: branch failed"))
        } else {
            Ok(Branch { name: to.0.clone(), from: from.clone(), tip: tip.clone() })
        }
    }
}

pub struct FakeMitra;
impl Mitra for FakeMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        if m.0.is_empty() { Err(Log::new("mitra: nothing promised")) } else { Ok(m.clone()) }
    }
    fn explain(&self, _m: &Model, t: &Tree, _r: &Tests) -> Tally {
        if t.0 == GOOD {
            Tally { explained: 3, ..Tally::default() }
        } else {
            Tally { unsupported: 3, ..Tally::default() }
        }
    }
    /// Nothing lost between equal models; else one promise, named by both.
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        if old == new { vec![] } else { vec![Promise::new(format!("{} lost in {}", old.0, new.0))] }
    }
}

pub struct FakeBuild;
impl Build for FakeBuild {
    fn run(&self, t: &Tree) -> Tests {
        if t.0 == GOOD { Tests { run: 3, failed: 0, said: Log::default() } } else { Tests { run: 0, failed: 1, said: Log::new("no crate") } }
    }
    fn size(&self, _m: &Model, t: &Tree) -> u64 {
        t.0.len() as u64
    }
}

pub struct FakeMachine(pub bool);
impl Machine for FakeMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        assert_eq!(cs.len(), 3);
        if self.0 { Ok(f.clone()) } else { Err(Log::new("machine: no git")) }
    }
}

/// A scripted harness: plays its script, then `then` forever. It counts
/// the briefs it was given.
pub struct FakeCoder {
    pub script: RefCell<VecDeque<Result<Session, Fault>>>,
    pub then: Result<Session, Fault>,
    pub briefs: Rc<RefCell<Vec<Brief>>>,
}

impl FakeCoder {
    pub fn new(script: Vec<Result<Session, Fault>>, then: Result<Session, Fault>) -> Self {
        FakeCoder { script: RefCell::new(script.into()), then, briefs: Rc::default() }
    }
}

impl Coder for FakeCoder {
    fn work(&self, b: &Brief, _f: &Folder) -> Result<Session, Fault> {
        self.briefs.borrow_mut().push(b.clone());
        self.script.borrow_mut().pop_front().unwrap_or_else(|| self.then.clone())
    }
}

pub fn session(tree: &str, done: bool, tokens: u64) -> Result<Session, Fault> {
    Ok(Session {
        model: Model::new("model"),
        tree: Tree::new(tree),
        done,
        focus: Focus::new("build it"),
        summary: Log::new(format!("worked on {tree}")),
        spent: Spent { tokens, seconds: 1 },
    })
}

pub fn fault(tokens: u64) -> Result<Session, Fault> {
    Err(Fault { said: Log::new("harness: lost"), spent: Spent { tokens, seconds: 2 } })
}

pub fn request(model: &str) -> Request {
    Request { model: Model::new(model), ask: Prompt::new("in Rust"), at: Revision::new("r0"), output: Location::new("out") }
}

pub fn budget() -> Budget {
    Budget { cycles: 5, tokens: 1_000, seconds: 1_000, stall: 2 }
}

pub fn factory(intuition: FakeCoder, search: FakeCoder, compress: FakeCoder, git: FakeGit, budget: Budget, machine_ok: bool) -> Factory {
    let agent = |c: FakeCoder, p: &str| Agent { coder: Box::new(c), prompt: Prompt::new(p) };
    Factory {
        folder: Folder::default(),
        agents: Agents { intuition: agent(intuition, "intuition"), search: agent(search, "search"), compress: agent(compress, "compress") },
        budget,
        git: Box::new(git),
        mitra: Box::new(FakeMitra),
        build: Box::new(FakeBuild),
        machine: Box::new(FakeMachine(machine_ok)),
    }
}

/// A factory whose three roles all play the same session.
pub fn alike(s: Result<Session, Fault>, git: FakeGit, budget: Budget, machine_ok: bool) -> Factory {
    let c = || FakeCoder::new(vec![], s.clone());
    factory(c(), c(), c(), git, budget, machine_ok)
}

/// A plain factory: Intuition says done once the tree is good, Search
/// writes the good tree, Compress keeps it.
pub fn plain(git: FakeGit, budget: Budget) -> Factory {
    factory(
        FakeCoder::new(vec![session("", false, 10)], session(GOOD, true, 10)),
        FakeCoder::new(vec![], session(GOOD, false, 10)),
        FakeCoder::new(vec![], session(GOOD, false, 10)),
        git,
        budget,
        true,
    )
}

/// A small deterministic generator for cases.
pub struct Gen(pub u64);
impl Gen {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn coin(&mut self) -> bool {
        self.below(2) == 0
    }
}

pub fn run_state(g: &mut Gen) -> Run {
    let good = g.coin();
    Run {
        model: Model::new("model"),
        tree: Tree::new(if good { GOOD } else { "" }),
        tip: Revision(format!("t{}", g.below(3))),
        tests: Tests { run: g.below(3), failed: g.below(2), said: Log::default() },
        tally: Tally { explained: 1, assumed: g.below(2), contradicted: g.below(2), unsupported: g.below(2), said: Log::default() },
        size: 0,
        cycles: g.below(4),
        stall: g.below(3),
        spent: Spent { tokens: g.below(200), seconds: g.below(200) },
        focus: Focus::default(),
        last: Diff::default(),
        stop: match g.below(4) {
            0 => Some(Stop::Done),
            1 => Some(Stop::OutOfBudget),
            _ => None,
        },
        log: Log::default(),
    }
}
