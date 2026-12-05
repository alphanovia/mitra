//! The model's types (vocabulary.mitra, factory.mitra).

use std::path::PathBuf;

macro_rules! opaque {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {$(
        $(#[$m])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
        pub struct $name(pub String);
        impl $name {
            pub fn new(s: impl Into<String>) -> Self { $name(s.into()) }
            pub fn as_str(&self) -> &str { &self.0 }
        }
    )*};
}

opaque!(
    /// A Mitra model: in code, the folder that holds its .mitra files.
    Model,
    /// The code: in code, what names the build's files.
    Tree,
    /// A commit: its hash.
    Revision,
    /// A branch name: where the output goes.
    Location,
    /// Text for an agent: the ask, or a role's instructions.
    Prompt,
    /// Where Intuition says to look next.
    Focus,
    /// Text the factory and the agents leave.
    Log,
    /// What a session is told.
    Brief,
    /// Git's diff.
    Diff,
    /// One promise of a model, as written.
    Promise,
);

impl Log {
    /// The log with more lines after it.
    // mitra: implements Factory::noted
    pub fn noted(&self, more: &Log) -> Log {
        match (self.0.is_empty(), more.0.is_empty()) {
            (_, true) => self.clone(),
            (true, false) => more.clone(),
            (false, false) => Log(format!("{}\n{}", self.0, more.0)),
        }
    }
    pub fn lines(&self) -> Vec<&str> {
        if self.0.is_empty() { vec![] } else { self.0.lines().collect() }
    }
}

/// The work folder, and where the model starts in it (relative), with its
/// store `evidence.mitra` at the folder's root.
// mitra: implements Folder
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub entry: PathBuf,
}

impl Folder {
    /// The model as it stands in the folder.
    pub fn model(&self) -> Model {
        Model(self.path.join(&self.entry).display().to_string())
    }
}

// mitra: implements Branch
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: Revision,
    pub tip: Revision,
}

// mitra: implements Request
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub model: Model,
    pub ask: Prompt,
    pub at: Revision,
    pub output: Location,
}

// mitra: implements Tests
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tests {
    pub run: u64,
    pub failed: u64,
    pub said: Log,
}

// mitra: implements Tally
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub explained: u64,
    pub assumed: u64,
    pub contradicted: u64,
    pub unsupported: u64,
    pub said: Log,
}

// mitra: implements Role
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Intuition,
    Search,
    Compress,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Intuition, Role::Search, Role::Compress];
}

// mitra: implements Spent
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    pub tokens: u64,
    pub seconds: u64,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub cycles: u64,
    pub tokens: u64,
    pub seconds: u64,
    pub stall: u64,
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

// mitra: implements Run
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub model: Model,
    pub tree: Tree,
    pub tip: Revision,
    pub tests: Tests,
    pub tally: Tally,
    pub size: u64,
    pub cycles: u64,
    pub stall: u64,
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
    pub cycles: u64,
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
