//! Fake tools for the factory's loop tests, over one shared world: no
//! program runs, so each test takes milliseconds and checks exact values.
//! A session's tree says what the build and Mitra will say of it (`run`,
//! `failed`, `lint`, `unsupported`, `unmeasured`); a session that
//! `changes` the folder makes a commit. (Brought over from the
//! factory's self-built iteration 6, 2026-12-06.)
#![allow(dead_code)]

use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::vocabulary::*;
use mitra_factory::world::{Build, Coder, Git, Machine, Mitra};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

#[derive(Default)]
pub struct World {
    pub dirty: bool,
    /// The model a session reworded: the folder keeps it from then on.
    pub reworded: Option<Model>,
    pub revisions: usize,
    /// Each commit made: its message.
    pub commits: Vec<String>,
    /// Each brief a harness was given, with its role.
    pub briefs: Vec<(Role, String)>,
    /// What happened, in order: `check`, `probe N`, `start`, `session R`, `branch`.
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

/// What the build and Mitra will say of a session's code.
#[derive(Clone, Copy, Default)]
pub struct Says {
    pub run: i64,
    pub failed: i64,
    pub lint: i64,
    pub contradicted: i64,
    pub unsupported: i64,
    pub unmeasured: i64,
}

pub fn passing() -> Says {
    Says { run: 2, ..Says::default() }
}

/// A session that leaves code of which the build and Mitra say `s`.
pub fn session(done: bool, s: Says, changes: bool) -> Play {
    let files = [
        ("run", s.run),
        ("failed", s.failed),
        ("lint", s.lint),
        ("contradicted", s.contradicted),
        ("unsupported", s.unsupported),
        ("unmeasured", s.unmeasured),
    ];
    let tree = Tree { files: files.map(|(k, v)| (k.to_string(), v.to_string().into_bytes())).into() };
    Play {
        result: Ok(Session {
            model: model("ensure e: \"x\";"),
            tree,
            done,
            focus: Focus("the focus".into()),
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
    Model { entry: "m.mitra".into(), files: [("m.mitra".to_string(), format!("subject A {{ {text} }}\n").into_bytes())].into() }
}

pub fn request() -> Request {
    Request { model: model("ensure e: \"x\";"), ask: Prompt("the ask".into()), at: Revision("r0".into()), output: Location("out".into()) }
}

pub struct FakeCoder {
    pub world: Shared,
    pub role: Role,
    pub script: RefCell<VecDeque<Play>>,
}

impl Coder for FakeCoder {
    fn work(&self, b: &Brief, _: &Folder, _: &str) -> Result<Session, Fault> {
        let mut w = self.world.borrow_mut();
        w.briefs.push((self.role, b.0.clone()));
        w.events.push(format!("session {:?}", self.role));
        // An empty script: the session changes nothing and does not say done.
        let p = self.script.borrow_mut().pop_front().unwrap_or_else(|| session(false, Says { run: 1, ..Says::default() }, false));
        w.dirty |= p.changes;
        p.result.map(|mut x| {
            if x.model != request().model {
                w.reworded = Some(x.model.clone());
            }
            x.model = w.reworded.clone().unwrap_or(x.model);
            x
        })
    }
    fn name(&self) -> String {
        format!("fake {:?}", self.role)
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
            Ok(Revision("r1".into()))
        }
    }
    fn commit(&self, _: &Folder, tip: &Revision, message: &Log) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        if w.fail_commit {
            return Err(Log::of("cannot commit"));
        }
        if !std::mem::take(&mut w.dirty) {
            return Ok(tip.clone());
        }
        w.revisions += 1;
        w.commits.push(message.text());
        Ok(Revision(format!("c{}", w.revisions)))
    }
    fn change(&self, _: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff(format!("{}..{}", from.0, to.0))
    }
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        Diff(if old == new { String::new() } else { "the models differ".into() })
    }
    fn branch(&self, _: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let mut w = self.0.borrow_mut();
        w.events.push("branch".into());
        if w.fail_branch {
            Err(Log::of("cannot push"))
        } else {
            Ok(Branch { name: to.0.clone(), from: from.clone(), tip: tip.clone() })
        }
    }
}

/// The number a fake tree says for `k`.
fn said(t: &Tree, k: &str) -> i64 {
    t.files.get(k).and_then(|v| String::from_utf8_lossy(v).parse().ok()).unwrap_or(0)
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
    fn explain(&self, _: &Folder, _: &Model, t: &Tree, _: &Tests) -> Tally {
        Tally {
            explained: 1,
            contradicted: said(t, "contradicted"),
            unsupported: said(t, "unsupported"),
            unmeasured: said(t, "unmeasured"),
            ..Tally::default()
        }
    }
}

pub struct FakeBuild;

impl Build for FakeBuild {
    fn run(&self, _: &Folder, t: &Tree) -> Tests {
        Tests { run: said(t, "run"), failed: said(t, "failed"), lint: said(t, "lint"), ..Tests::default() }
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
        coder: Rc::new(FakeCoder { world: w.clone(), role, script: RefCell::new(script.into()) }),
        prompt: Prompt(format!("You are the {role:?}.")),
    };
    let f = Factory {
        folder: Folder { path: "/work".into(), repository: "/repo".into(), model_root: String::new(), build_root: String::new() },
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
