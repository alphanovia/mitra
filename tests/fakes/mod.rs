//! Fake tools for the factory's tests: git, Mitra, the build, the
//! harnesses and the machine, over one shared world. A session's tree
//! carries what the build and Mitra will say of it (`run`, `failed`,
//! `unsupported`); a session that `changes` something makes a commit.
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
    /// What happened, in order: `probe`, `start`, `session`, `branch`.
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
    let mut tree = Tree::default();
    for (k, v) in [("run", run), ("failed", failed), ("unsupported", unsupported)] {
        tree.files.insert(k.into(), v.to_string());
    }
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
    fn work(&self, b: &Brief, _f: &Folder) -> Result<Session, Fault> {
        let mut w = self.world.borrow_mut();
        w.briefs.push((self.role, b.text.clone()));
        w.events.push("session".into());
        let p = self.script.borrow_mut().pop_front().unwrap_or_else(|| session(false, 3, 0, 0, false));
        if p.changes {
            w.dirty = true;
        }
        p.result
    }
}

pub struct FakeGit(pub Shared);

impl Git for FakeGit {
    fn start(&self, _f: &Folder, _q: &Request) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push("start".into());
        if w.fail_start {
            return Err(Log::of("git: cannot clone"));
        }
        Ok(Revision { hash: "r0".into() })
    }
    fn commit(&self, _f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        if w.fail_commit {
            return Err(Log::of("git: cannot commit"));
        }
        if !w.dirty {
            return Ok(tip.clone());
        }
        w.dirty = false;
        w.revisions += 1;
        w.commits.push((k, summary.text()));
        Ok(Revision { hash: format!("r{}", w.revisions) })
    }
    fn change(&self, _f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff { text: format!("change {}..{}", from.hash, to.hash) }
    }
    fn branch(&self, _f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push("branch".into());
        if w.fail_branch {
            return Err(Log::of("git: cannot push"));
        }
        Ok(Branch { name: to.name.clone(), from: from.clone(), tip: tip.clone() })
    }
}

pub struct FakeMitra(pub Shared);

fn number(t: &Tree, k: &str) -> Option<i64> {
    t.files.get(k).and_then(|v| v.parse().ok())
}

impl Mitra for FakeMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        if self.0.borrow().refuse {
            Err(Log::of("mitra: the model is refused"))
        } else {
            Ok(m.clone())
        }
    }
    fn explain(&self, _m: &Model, t: &Tree, _r: &Tests) -> Tally {
        let unsupported = number(t, "unsupported").unwrap_or(1);
        Tally { explained: 5, unsupported, said: Log::of(format!("{unsupported} unsupported")), ..Tally::default() }
    }
}

pub struct FakeBuild;

impl Build for FakeBuild {
    fn run(&self, t: &Tree) -> Tests {
        match (number(t, "run"), number(t, "failed")) {
            (Some(run), Some(failed)) => Tests { run, failed, said: Log::of(format!("{run} run, {failed} failed")) },
            _ => Tests { run: 0, failed: 1, said: Log::of("there is no Cargo.toml to build") },
        }
    }
}

pub struct FakeMachine(pub Shared);

impl Machine for FakeMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push(format!("probe {} harnesses", cs.len()));
        if w.no_machine {
            return Err(Log::of("no cargo here"));
        }
        Ok(f.clone())
    }
}

/// A factory over fake tools, each role playing its script.
pub fn factory(world: &Shared, budget: Budget, intuition: Vec<Play>, search: Vec<Play>, compress: Vec<Play>) -> Factory {
    let agent = |role: Role, script: Vec<Play>| Agent {
        coder: AnyCoder { harness: Box::new(FakeCoder { world: world.clone(), role, script: RefCell::new(script.into()) }) },
        prompt: Prompt { text: format!("You are the {role}.") },
    };
    Factory {
        folder: Folder { path: "/work".into(), entry: "m.mitra".into() },
        agents: Agents {
            intuition: agent(Role::Intuition, intuition),
            search: agent(Role::Search, search),
            compress: agent(Role::Compress, compress),
        },
        budget,
        git: Box::new(FakeGit(world.clone())),
        mitra: Box::new(FakeMitra(world.clone())),
        build: Box::new(FakeBuild),
        machine: Box::new(FakeMachine(world.clone())),
    }
}

pub fn budget() -> Budget {
    Budget { cycles: 5, tokens: 1_000_000, seconds: 100_000, stall: 2 }
}

pub fn world() -> Shared {
    Rc::new(RefCell::new(World::default()))
}

/// A run state with the given counts, nothing stopped.
pub fn state(cycles: i64, stall: i64, tokens: i64) -> Run {
    Run {
        tip: Revision { hash: "r0".into() },
        cycles,
        stall,
        spent: Spent { tokens, seconds: 0 },
        ..Run::default()
    }
}
