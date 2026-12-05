//! The values a run reads and writes (`src/vocabulary.mitra`).

use std::path::PathBuf;

// mitra: implements Model
/// A Mitra model: the folder of its `.mitra` files, `mitra.toml` and
/// store, and its entry file relative to that folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub dir: PathBuf,
    pub entry: PathBuf,
}

// mitra: implements Tree
/// The code: the folder holding the build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub dir: PathBuf,
}

// mitra: implements Revision
/// A commit, by its hash.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Revision {
    pub hash: String,
}

impl Revision {
    pub fn of(hash: &str) -> Revision {
        Revision { hash: hash.to_string() }
    }
}

// mitra: implements Location
/// A branch name: where the output goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub name: String,
}

// mitra: implements Folder
/// The work folder: the clone's root, the repository it comes from, and
/// the model's entry file in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub root: PathBuf,
    pub repository: String,
    pub entry: PathBuf,
}

// mitra: implements Branch
/// The output branch: its name, the request's revision and its tip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: Revision,
    pub tip: Revision,
}

// mitra: implements Prompt
/// Text for an agent.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Prompt {
    pub text: String,
}

// mitra: implements Request
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub model: Model,
    pub ask: Prompt,
    pub at: Revision,
    pub output: Location,
}

// mitra: implements Log
/// Text the factory and the agents leave, line by line.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Log {
    pub lines: Vec<String>,
}

impl Log {
    pub fn of(text: &str) -> Log {
        Log { lines: text.lines().map(str::to_string).collect() }
    }
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    /// Its non-blank lines, trimmed, joined on one line.
    pub fn one_line(&self) -> String {
        self.lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

// mitra: implements Tests
/// The build and its tests as the factory ran them, and all they printed.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tests {
    pub run: i64,
    pub failed: i64,
    pub said: Log,
}

impl Tests {
    pub fn counts(&self) -> String {
        format!("{} run, {} failed", self.run, self.failed)
    }
}

// mitra: implements Tally
/// Mitra's verdicts, and all it said.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tally {
    pub explained: i64,
    pub assumed: i64,
    pub contradicted: i64,
    pub unsupported: i64,
    pub said: Log,
}

impl Tally {
    pub fn counts(&self) -> String {
        format!(
            "{} explained, {} assumed, {} contradicted, {} unsupported",
            self.explained, self.assumed, self.contradicted, self.unsupported
        )
    }
}

// mitra: implements Promise
/// One promise of a model, as written (whitespace folded).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Promise {
    pub text: String,
}

// mitra: implements Diff
/// Git's diff, as text.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Diff {
    pub text: String,
}

// mitra: implements Role
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Intuition,
    Search,
    Compress,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Intuition => "Intuition",
            Role::Search => "Search",
            Role::Compress => "Compress",
        }
    }
}

// mitra: implements Focus
/// Where Intuition says to look next, in its words.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Focus {
    pub text: String,
}

// mitra: implements Brief
/// What a session is told.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Brief {
    pub text: String,
}

// mitra: implements Spent
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Spent {
    pub tokens: i64,
    pub seconds: i64,
}

// mitra: implements Session
/// What a session leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub model: Model,
    pub tree: Tree,
    pub done: bool,
    pub focus: Focus,
    pub summary: Log,
    pub spent: Spent,
}

// mitra: implements Fault
/// A harness that failed: what it said, and what it cost.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Fault {
    pub said: Log,
    pub spent: Spent,
}

// mitra: implements Budget
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub cycles: i64,
    pub tokens: i64,
    pub seconds: i64,
    pub stall: i64,
}

// mitra: implements Failure
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Harness,
    Environment,
    Git,
    ModelRefused,
}

// mitra: implements Stop
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Done,
    OutOfBudget,
    Stalled,
    Failed(Failure),
}

impl Stop {
    /// As the report writes it: `Done`, `OutOfBudget`, `Stalled` or
    /// `Failed(Cause)`.
    pub fn name(self) -> String {
        match self {
            Stop::Done => "Done".into(),
            Stop::OutOfBudget => "OutOfBudget".into(),
            Stop::Stalled => "Stalled".into(),
            Stop::Failed(f) => format!("Failed({f:?})"),
        }
    }
}

// mitra: implements Run
/// The state a run carries from session to session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub model: Model,
    pub tree: Tree,
    pub tip: Revision,
    pub tests: Tests,
    pub tally: Tally,
    pub size: i64,
    pub cycles: i64,
    pub stall: i64,
    pub spent: Spent,
    pub focus: Focus,
    pub last: Diff,
    pub stop: Option<Stop>,
    pub log: Log,
}

// mitra: implements Report
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub stop: Stop,
    pub cycles: i64,
    pub spent: Spent,
    pub tests: Tests,
    pub tally: Tally,
    pub input: Model,
    pub output: Model,
    pub change: Diff,
    pub lost: Vec<Promise>,
    pub log: Log,
}

// mitra: implements Delivery
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub branch: Branch,
    pub report: Report,
}
