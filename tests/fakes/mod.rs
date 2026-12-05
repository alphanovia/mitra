//! Fake tools for the factory's loop: a folder that is a string, a git that
//! commits it, a build and a Mitra that read it, and coders that play a
//! script (the files they leave, their verdict, focus, summary and cost).
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use mitra_factory::*;

/// One session of a script: what it leaves, or a fault.
#[derive(Clone, Debug)]
pub enum Step {
    Work { files: Option<String>, done: bool, focus: String, summary: String, tokens: i64, seconds: i64 },
    Fault { said: String, tokens: i64, seconds: i64 },
}

/// A session that writes `files` (or leaves the folder as it is).
pub fn work(files: Option<&str>, summary: &str) -> Step {
    Step::Work { files: files.map(String::from), done: false, focus: String::new(), summary: summary.into(), tokens: 10, seconds: 1 }
}
/// Intuition's verdict and focus.
pub fn says(done: bool, focus: &str) -> Step {
    Step::Work { files: None, done, focus: focus.into(), summary: format!("verdict {done}"), tokens: 10, seconds: 1 }
}
pub fn fault(said: &str, tokens: i64) -> Step {
    Step::Fault { said: said.into(), tokens, seconds: 2 }
}

/// The world the fakes share.
pub struct World {
    pub files: String,
    pub commits: Vec<(Revision, String)>,
    pub messages: Vec<String>,
    pub briefs: Vec<(Role, String)>,
    pub check: Result<(), String>,
    pub probe: Result<(), String>,
    pub start: Result<(), String>,
    pub branch: Result<(), String>,
    pub commit_fails: bool,
    pub probed_before_session: Option<bool>,
}

pub type Shared = Rc<RefCell<World>>;

pub fn world() -> Shared {
    Rc::new(RefCell::new(World {
        files: String::new(),
        commits: vec![],
        messages: vec![],
        briefs: vec![],
        check: Ok(()),
        probe: Ok(()),
        start: Ok(()),
        branch: Ok(()),
        commit_fails: false,
        probed_before_session: None,
    }))
}

/// Files with `broken` fail a test; no files, no build.
pub fn tests_of(files: &str) -> Tests {
    if files.is_empty() {
        Tests { run: 0, failed: 1, said: Log::of("there is no Cargo.toml to build") }
    } else if files.contains("broken") {
        Tests { run: 3, failed: 1, said: Log::of("test x ... FAILED") }
    } else {
        Tests { run: 3, failed: 0, said: Log::of("test result: ok. 3 passed; 0 failed") }
    }
}
/// Files with `explained` are explained throughout.
pub fn tally_of(files: &str) -> Tally {
    if files.contains("explained") {
        Tally { explained: 5, assumed: 0, contradicted: 0, unsupported: 0, said: Log::of("explain: all") }
    } else {
        Tally { explained: 2, assumed: 0, contradicted: 0, unsupported: 3, said: Log::of("unsupported  A::b") }
    }
}

pub fn model_of(files: &str) -> Model {
    Model { dir: PathBuf::from(format!("model:{files}")), entry: PathBuf::from("src/factory.mitra") }
}

pub struct FakeGit(pub Shared);
impl Git for FakeGit {
    fn start(&self, _f: &Folder, _q: &Request) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        w.start.clone().map_err(|e| Log::of(&e))?;
        let r = Revision { hash: "r0".into() };
        let files = w.files.clone();
        w.commits.push((r.clone(), files));
        w.messages.push("factory: the request".into());
        Ok(r)
    }
    fn commit(&self, _f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        if w.commit_fails {
            return Err(Log::of("git commit failed"));
        }
        let at_tip = w.commits.iter().find(|(r, _)| r == tip).map(|(_, f)| f.clone()).unwrap_or_default();
        if at_tip == w.files {
            return Ok(tip.clone());
        }
        let r = Revision { hash: format!("r{}", w.commits.len()) };
        let files = w.files.clone();
        w.commits.push((r.clone(), files));
        w.messages.push(format!("factory: {}: {}", k.name(), summary.text()));
        Ok(r)
    }
    fn change(&self, _f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff { text: format!("change {}..{}", from.hash, to.hash) }
    }
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        Diff { text: format!("diff {} {}", old.dir.display(), new.dir.display()) }
    }
    fn branch(&self, _f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        self.0.borrow().branch.clone().map_err(|e| Log::of(&e))?;
        Ok(Branch { name: to.name.clone(), from: from.clone(), tip: tip.clone() })
    }
}

pub struct FakeMitra(pub Shared);
impl Mitra for FakeMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        self.0.borrow().check.clone().map(|_| m.clone()).map_err(|e| Log::of(&e))
    }
    fn explain(&self, _m: &Model, _t: &Tree, _r: &Tests) -> Tally {
        tally_of(&self.0.borrow().files)
    }
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        if old == new { vec![] } else { vec![Promise { text: format!("ensure gone: \"{}\"", old.dir.display()) }] }
    }
}

pub struct FakeBuild(pub Shared);
impl Build for FakeBuild {
    fn run(&self, _t: &Tree) -> Tests {
        tests_of(&self.0.borrow().files)
    }
    fn size(&self, _m: &Model, _t: &Tree) -> i64 {
        self.0.borrow().files.len() as i64
    }
}

pub struct FakeMachine(pub Shared);
impl Machine for FakeMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        let mut w = self.0.borrow_mut();
        w.probed_before_session = Some(w.briefs.is_empty() && cs.len() == 3);
        w.probe.clone().map(|_| f.clone()).map_err(|e| Log::of(&e))
    }
}

/// A coder playing its script; once it runs out, it changes nothing.
pub struct FakeCoder {
    pub world: Shared,
    pub role: Role,
    pub script: RefCell<VecDeque<Step>>,
}
impl Coder for FakeCoder {
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault> {
        self.world.borrow_mut().briefs.push((self.role, b.text.clone()));
        let step = self.script.borrow_mut().pop_front().unwrap_or_else(|| work(None, "nothing"));
        match step {
            Step::Fault { said, tokens, seconds } => Err(Fault { said: Log::of(&said), spent: Spent { tokens, seconds } }),
            Step::Work { files, done, focus, summary, tokens, seconds } => {
                let mut w = self.world.borrow_mut();
                if let Some(files) = files {
                    w.files = files;
                }
                Ok(Session {
                    model: model_of(&w.files),
                    tree: Tree { dir: f.root.clone() },
                    done,
                    focus: Focus { text: focus },
                    summary: Log::of(&summary),
                    spent: Spent { tokens, seconds },
                })
            }
        }
    }
}

pub fn budget() -> Budget {
    Budget { cycles: 8, tokens: 1_000_000, seconds: 100_000, stall: 2 }
}

pub fn folder() -> Folder {
    Folder { root: PathBuf::from("/work"), repository: "/repo.git".into(), entry: PathBuf::from("src/factory.mitra") }
}

pub fn request() -> Request {
    Request {
        model: model_of(""),
        ask: Prompt { text: "Build the model in Rust.".into() },
        at: Revision { hash: "base".into() },
        output: Location { name: "out".into() },
    }
}

/// A factory of fakes, each role playing its script.
pub fn factory(w: &Shared, b: Budget, intuition: Vec<Step>, search: Vec<Step>, compress: Vec<Step>) -> Factory {
    let agent = |role: Role, steps: Vec<Step>| Agent {
        coder: AnyCoder::new(FakeCoder { world: w.clone(), role, script: RefCell::new(steps.into()) }),
        prompt: Prompt { text: format!("You are the {}.", role.name()) },
    };
    Factory {
        folder: folder(),
        agents: Agents {
            intuition: agent(Role::Intuition, intuition),
            search: agent(Role::Search, search),
            compress: agent(Role::Compress, compress),
        },
        budget: b,
        git: Box::new(FakeGit(w.clone())),
        mitra: Box::new(FakeMitra(w.clone())),
        build: Box::new(FakeBuild(w.clone())),
        machine: Box::new(FakeMachine(w.clone())),
    }
}

/// A run state at a point, for the functions taken one by one.
pub fn state(files: &str, tip: &str, cycles: i64, stall: i64, spent: Spent) -> Run {
    Run {
        model: model_of(files),
        tree: Tree { dir: PathBuf::from("/work") },
        tip: Revision { hash: tip.into() },
        tests: tests_of(files),
        tally: tally_of(files),
        size: files.len() as i64,
        cycles,
        stall,
        spent,
        focus: Focus::default(),
        last: Diff::default(),
        stop: None,
        log: Log::of("before"),
    }
}
