//! Fake tools for the factory's tests, over one shared world. A session's
//! tree says what the build and Mitra will say of it (`run`, `failed`,
//! `unsupported`); a session that `changes` the folder makes a commit.
#![allow(dead_code)]

use mitra_factory::factory::{Agent, Agents, AnyCoder, Factory};
use mitra_factory::model::*;
use mitra_factory::world::{Build, Coder, Git, Machine, Mitra};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

#[derive(Default)]
pub struct World {
    pub dirty: bool,
    pub revisions: usize,
    /// Each commit made: its role and summary.
    pub commits: Vec<(Role, String)>,
    /// Each brief a harness was given, with its role.
    pub briefs: Vec<(Role, String)>,
    /// What happened, in order: `check`, `probe`, `start`, `session`, `branch`.
    pub events: Vec<String>,
    pub refuse: bool,
    pub no_machine: bool,
    pub fail_start: bool,
    pub fail_commit: bool,
    pub fail_branch: bool,
}

pub type Shared = Rc<RefCell<World>>;

/// One scripted session: what the harness gives, and whether it changed
/// the folder.
pub struct Play {
    pub result: Result<Session, Fault>,
    pub changes: bool,
}

/// A session leaving code whose build runs `run` tests, `failed` failing,
/// and on which Mitra finds `unsupported` items.
pub fn session(done: bool, run: i64, failed: i64, unsupported: i64, changes: bool) -> Play {
    let tree = Tree { files: [("run", run), ("failed", failed), ("unsupported", unsupported)].map(|(k, v)| (k.to_string(), v.to_string())).into() };
    Play {
        result: Ok(Session {
            model: model("ensure e: \"x\";"),
            tree,
            done,
            focus: Focus { text: "the focus".into() },
            summary: Log::of(if changes { "changed things" } else { "nothing" }),
            spent: Spent { tokens: 10, seconds: 1 },
        }),
        changes,
    }
}

pub fn fault(said: &str, tokens: i64, seconds: i64) -> Play {
    Play { result: Err(Fault { said: Log::of(said), spent: Spent { tokens, seconds } }), changes: false }
}

pub fn model(text: &str) -> Model {
    Model { entry: "m.mitra".into(), files: [("m.mitra".to_string(), format!("subject A {{ {text} }}\n"))].into() }
}

pub fn request() -> Request {
    Request {
        model: model("ensure e: \"x\";"),
        ask: Prompt { text: "the ask".into() },
        at: Revision { hash: "r0".into() },
        output: Location { name: "out".into() },
    }
}

pub struct FakeCoder {
    pub world: Shared,
    pub role: Role,
    pub script: RefCell<VecDeque<Play>>,
}

impl Coder for FakeCoder {
    fn work(&self, b: &Brief, _: &Folder) -> Result<Session, Fault> {
        let mut w = self.world.borrow_mut();
        w.briefs.push((self.role, b.text.clone()));
        w.events.push(format!("session {}", self.role));
        // An empty script: the session changes nothing and does not say done.
        let p = self.script.borrow_mut().pop_front().unwrap_or_else(|| session(false, 1, 0, 0, false));
        w.dirty |= p.changes;
        p.result
    }
}

pub struct FakeGit(pub Shared);

impl Git for FakeGit {
    fn start(&self, _: &Folder, _: &Request) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push("start".into());
        if w.fail_start {
            Err(Log::of("cannot clone"))
        } else {
            Ok(Revision { hash: "r1".into() })
        }
    }
    fn commit(&self, _: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        if w.fail_commit {
            return Err(Log::of("cannot commit"));
        }
        if !std::mem::take(&mut w.dirty) {
            return Ok(tip.clone());
        }
        w.revisions += 1;
        w.commits.push((k, summary.text()));
        Ok(Revision { hash: format!("c{}", w.revisions) })
    }
    fn change(&self, _: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff { text: format!("{}..{}", from.hash, to.hash) }
    }
    fn branch(&self, _: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push("branch".into());
        if w.fail_branch {
            Err(Log::of("cannot push"))
        } else {
            Ok(Branch { name: to.name.clone(), from: from.clone(), tip: tip.clone() })
        }
    }
}

/// The number a fake tree says for `k`.
fn said(t: &Tree, k: &str) -> i64 {
    t.files.get(k).and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub struct FakeMitra(pub Shared);

impl Mitra for FakeMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push("check".into());
        if w.refuse {
            Err(Log::of("refused"))
        } else {
            Ok(m.clone())
        }
    }
    fn explain(&self, _: &Model, t: &Tree, _: &Tests) -> Tally {
        Tally { explained: 1, unsupported: said(t, "unsupported"), ..Tally::default() }
    }
}

pub struct FakeBuild;

impl Build for FakeBuild {
    fn run(&self, t: &Tree) -> Tests {
        Tests { run: said(t, "run"), failed: said(t, "failed"), said: Log::default() }
    }
}

pub struct FakeMachine(pub Shared);

impl Machine for FakeMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push(format!("probe {}", cs.len()));
        if w.no_machine {
            Err(Log::of("no cargo"))
        } else {
            Ok(f.clone())
        }
    }
}

/// A factory on fake tools, each role playing its script.
pub fn factory(budget: Budget, intuition: Vec<Play>, search: Vec<Play>, compress: Vec<Play>) -> (Factory, Shared) {
    let w: Shared = Rc::default();
    let agent = |role, script: Vec<Play>| Agent {
        coder: AnyCoder { harness: Box::new(FakeCoder { world: w.clone(), role, script: RefCell::new(script.into()) }) },
        prompt: Prompt { text: format!("You are the {role}.") },
    };
    let f = Factory {
        folder: Folder { path: "/work".into(), entry: "m.mitra".into() },
        agents: Agents { intuition: agent(Role::Intuition, intuition), search: agent(Role::Search, search), compress: agent(Role::Compress, compress) },
        budget,
        git: Box::new(FakeGit(w.clone())),
        mitra: Box::new(FakeMitra(w.clone())),
        build: Box::new(FakeBuild),
        machine: Box::new(FakeMachine(w.clone())),
    };
    (f, w)
}

pub fn budget(cycles: i64, tokens: i64, stall: i64) -> Budget {
    Budget { cycles, tokens, seconds: 1_000_000, stall }
}
