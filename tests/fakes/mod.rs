//! Fake tools for the factory's loop: one shared world, scripted sessions.
//! The folder's content is a string; a session that leaves "code
//! explained" in it builds, passes its tests and is explained by Mitra.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use mitra_factory::*;

pub type Shared = Rc<RefCell<World>>;

pub struct World {
    /// The folder's content, as the last session left it.
    pub files: String,
    /// Each commit and the content it holds; the first is the request's.
    pub commits: Vec<(Revision, String)>,
    pub messages: Vec<String>,
    /// Failures to inject: the tool then says this.
    pub check: Result<(), String>,
    pub probe: Result<(), String>,
    pub start: Result<(), String>,
    pub branch: Result<(), String>,
    pub commit: Result<(), String>,
    /// Each brief, by role, as told.
    pub briefs: Vec<(Role, String)>,
    /// Whether the probe came before any session.
    pub probed_before_session: Option<bool>,
}

pub fn world() -> Shared {
    Rc::new(RefCell::new(World {
        files: String::new(),
        commits: vec![],
        messages: vec![],
        check: Ok(()),
        probe: Ok(()),
        start: Ok(()),
        branch: Ok(()),
        commit: Ok(()),
        briefs: vec![],
        probed_before_session: None,
    }))
}

pub fn spent(tokens: i64, seconds: i64) -> Spent {
    Spent { tokens, seconds }
}

/// What one session does: write the folder (or not), say done and a
/// focus, a summary, at a cost; or fail.
pub type Step = Result<Act, Fault>;

#[derive(Clone)]
pub struct Act {
    pub writes: Option<String>,
    pub done: bool,
    pub focus: String,
    pub summary: String,
    pub spent: Spent,
}

/// Intuition's answer: done or not, and a focus. It changes nothing.
pub fn says(done: bool, focus: &str) -> Step {
    Ok(Act { writes: None, done, focus: focus.into(), summary: "read the state".into(), spent: spent(10, 1) })
}

/// A session that writes the folder (or not) and says what it did.
pub fn work(writes: Option<&str>, summary: &str) -> Step {
    Ok(Act { writes: writes.map(str::to_string), done: false, focus: String::new(), summary: summary.into(), spent: spent(10, 1) })
}

/// A harness that fails.
pub fn fault(said: &str) -> Step {
    Err(Fault { said: Log::of(said), spent: spent(5, 1) })
}

pub fn input_model() -> Model {
    Model { dir: PathBuf::from("/in"), entry: PathBuf::from("src/factory.mitra") }
}
pub fn work_model() -> Model {
    Model { dir: PathBuf::from("/work"), entry: PathBuf::from("src/factory.mitra") }
}

pub fn request() -> Request {
    Request {
        model: input_model(),
        ask: Prompt { text: "build it in Rust".into() },
        at: Revision::of("base"),
        output: Location { name: "out".into() },
    }
}

pub fn budget() -> Budget {
    Budget { cycles: 8, tokens: 10_000, seconds: 10_000, stall: 2 }
}

/// A scripted harness: its steps in turn, then sessions that change nothing.
pub struct FakeCoder {
    pub role: Role,
    pub w: Shared,
    pub steps: RefCell<VecDeque<Step>>,
}

impl Coder for FakeCoder {
    fn work(&self, b: &Brief, _f: &Folder) -> Result<Session, Fault> {
        self.w.borrow_mut().briefs.push((self.role, b.text.clone()));
        let step = self.steps.borrow_mut().pop_front().unwrap_or_else(|| work(None, "nothing to do"));
        let a = step?;
        if let Some(files) = &a.writes {
            self.w.borrow_mut().files = files.clone();
        }
        Ok(Session {
            model: work_model(),
            tree: Tree { dir: PathBuf::from("/work") },
            done: a.done,
            focus: Focus { text: a.focus },
            summary: Log::of(&a.summary),
            spent: a.spent,
        })
    }
}

pub struct FakeGit(pub Shared);

impl Git for FakeGit {
    fn start(&self, _f: &Folder, _q: &Request) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        w.start.clone().map_err(|e| Log::of(&e))?;
        let files = w.files.clone();
        w.commits.push((Revision::of("r0"), files));
        w.messages.push("factory: the request".into());
        Ok(Revision::of("r0"))
    }
    fn commit(&self, _f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        let mut w = self.0.borrow_mut();
        w.commit.clone().map_err(|e| Log::of(&e))?;
        let at_tip = w.commits.iter().find(|(r, _)| r == tip).map(|(_, files)| files.clone());
        if at_tip.as_ref() == Some(&w.files) {
            return Ok(tip.clone());
        }
        let r = Revision::of(&format!("r{}", w.commits.len()));
        let files = w.files.clone();
        w.commits.push((r.clone(), files));
        w.messages.push(format!("factory: {}: {}", k.name(), summary.one_line()));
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

fn explained(w: &Shared) -> bool {
    w.borrow().files.contains("code explained")
}

pub struct FakeMitra(pub Shared);

impl Mitra for FakeMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        self.0.borrow().check.clone().map_err(|e| Log::of(&e))?;
        Ok(m.clone())
    }
    fn explain(&self, _m: &Model, _t: &Tree, _r: &Tests) -> Tally {
        let u = if explained(&self.0) { 0 } else { 3 };
        Tally { explained: 5 - u, assumed: 0, contradicted: 0, unsupported: u, said: Log::of("explain: …") }
    }
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        vec![Promise { text: format!("lost from {} in {}", old.dir.display(), new.dir.display()) }]
    }
}

pub struct FakeBuild(pub Shared);

impl Build for FakeBuild {
    fn run(&self, _t: &Tree) -> Tests {
        let files = self.0.borrow().files.clone();
        if files.contains("code explained") {
            Tests { run: 3, failed: 0, said: Log::of("3 passed") }
        } else if files.contains("failing") {
            Tests { run: 3, failed: 1, said: Log::of("1 failed") }
        } else {
            Tests { run: 0, failed: 1, said: Log::of("there is no Cargo.toml to build") }
        }
    }
    fn size(&self, _m: &Model, _t: &Tree) -> i64 {
        self.0.borrow().files.len() as i64
    }
}

pub struct FakeMachine(pub Shared);

impl Machine for FakeMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        assert_eq!(cs.len(), 3, "every role's harness is probed");
        let mut w = self.0.borrow_mut();
        w.probe.clone().map_err(|e| Log::of(&e))?;
        w.probed_before_session = Some(w.briefs.is_empty());
        Ok(f.clone())
    }
}

/// A factory on the fake tools, each role's sessions scripted.
pub fn factory(w: &Shared, budget: Budget, intuition: Vec<Step>, search: Vec<Step>, compress: Vec<Step>) -> Factory {
    let agent = |role: Role, steps: Vec<Step>| Agent {
        coder: AnyCoder::new(FakeCoder { role, w: w.clone(), steps: RefCell::new(steps.into()) }),
        prompt: Prompt { text: format!("You are the {} of a build team.", role.name()) },
    };
    Factory {
        folder: Folder { root: PathBuf::from("/work"), repository: "/repo.git".into(), entry: PathBuf::from("src/factory.mitra") },
        agents: Agents {
            intuition: agent(Role::Intuition, intuition),
            search: agent(Role::Search, search),
            compress: agent(Role::Compress, compress),
        },
        budget,
        git: Box::new(FakeGit(w.clone())),
        mitra: Box::new(FakeMitra(w.clone())),
        build: Box::new(FakeBuild(w.clone())),
        machine: Box::new(FakeMachine(w.clone())),
    }
}

/// The run's state right after the request's commit, as `Factory::cycles` starts it.
pub fn first_run() -> Run {
    Run {
        model: input_model(),
        tree: Tree { dir: PathBuf::from("/work") },
        tip: Revision::of("r0"),
        tests: Tests { run: 0, failed: 1, said: Log::default() },
        tally: Tally { explained: 2, assumed: 0, contradicted: 0, unsupported: 3, said: Log::default() },
        size: 0,
        cycles: 0,
        stall: 0,
        spent: Spent::default(),
        focus: Focus::default(),
        last: Diff::default(),
        stop: None,
        log: Log::default(),
    }
}

/// A world whose request commit `r0` holds nothing yet, for calling a
/// cycle or a session on `first_run()` directly.
pub fn seeded() -> Shared {
    let w = world();
    w.borrow_mut().commits.push((Revision::of("r0"), String::new()));
    w
}
