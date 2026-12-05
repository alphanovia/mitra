//! The model's records and enums (src/vocabulary.mitra), as Rust values.

use std::collections::BTreeMap;
use std::fmt;

/// Files by their path from the folder's root, and their text.
pub type Files = BTreeMap<String, String>;

// mitra: implements Model
/// A Mitra model: its `.mitra` files, `mitra.toml` and its store, with
/// the file Mitra reads first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub entry: String,
    pub files: Files,
}

// mitra: implements Tree
/// The code: every file of the folder that is not the model's, `.git`
/// or the build's output aside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub files: Files,
}

// mitra: implements Revision
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revision {
    pub hash: String,
}

// mitra: implements Location
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Location {
    pub name: String,
}

// mitra: implements Folder
/// The work folder, a clone of the repository: the model and the build
/// both sit at its root, the model's entry at `entry` in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    pub path: std::path::PathBuf,
    pub entry: String,
}

// mitra: implements Branch
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: Revision,
    pub tip: Revision,
}

// mitra: implements Prompt
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub text: String,
}

// mitra: implements Request
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub model: Model,
    pub ask: Prompt,
    pub at: Revision,
    pub output: Location,
}

// mitra: implements Log
/// Lines of text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Log {
    pub lines: Vec<String>,
}

impl Log {
    pub fn of(text: impl Into<String>) -> Log {
        Log { lines: text.into().lines().map(String::from).collect() }
    }
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

// mitra: implements Tests
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tests {
    pub run: i64,
    pub failed: i64,
    pub said: Log,
}

// mitra: implements Tally
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub explained: i64,
    pub assumed: i64,
    pub contradicted: i64,
    pub unsupported: i64,
    pub said: Log,
}

// mitra: implements Promise
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Promise {
    pub text: String,
}

// mitra: implements Diff
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

// mitra: implements Focus
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Focus {
    pub text: String,
}

// mitra: implements Brief
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brief {
    pub text: String,
}

// mitra: implements Spent
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    pub tokens: i64,
    pub seconds: i64,
}

// mitra: implements Session
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub model: Model,
    pub tree: Tree,
    pub done: bool,
    pub focus: Focus,
    pub summary: Log,
    pub spent: Spent,
}

// mitra: implements Fault
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fault {
    pub said: Log,
    pub spent: Spent,
}

// mitra: implements Budget
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Stop::Failed(c) => write!(f, "Failed({c:?})"),
            s => write!(f, "{s:?}"),
        }
    }
}

// mitra: implements Run
/// The state a run carries from session to session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
