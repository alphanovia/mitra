//! The model's values (vocabulary.mitra): what goes in and comes out,
//! what the factory reads after a session, and how a run ends.

use std::path::PathBuf;

/// Text the factory and the agents leave: summaries, logs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Log(pub String);

/// A Mitra model: the folder that holds its .mitra files, mitra.toml and
/// its store, and its entry file in that folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub root: PathBuf,
    pub entry: PathBuf,
}

/// The code: the folder of the build, its tests among them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree(pub PathBuf);

/// A commit: its hash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revision(pub String);

/// A branch name: where the output goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Location(pub String);

/// The work folder, and where the model's entry goes in it: the model,
/// its store and the build all live at its root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    pub root: PathBuf,
    pub entry: PathBuf,
}

impl Folder {
    /// The model as it is in the folder.
    pub fn model(&self) -> Model {
        Model { root: self.root.clone(), entry: self.entry.clone() }
    }
    /// The code as it is in the folder.
    pub fn tree(&self) -> Tree {
        Tree(self.root.clone())
    }
}

/// The output branch: its name, the request's revision and its tip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: Revision,
    pub tip: Revision,
}

/// Text for an agent: the ask of a request, or a role's instructions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt(pub String);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub model: Model,
    pub ask: Prompt,
    pub at: Revision,
    pub output: Location,
}

/// The build and its tests as the factory ran them; `said`, their output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tests {
    pub run: u64,
    pub failed: u64,
    pub said: Log,
}

/// Mitra's verdicts, and what it says is not explained.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub explained: u64,
    pub assumed: u64,
    pub contradicted: u64,
    pub unsupported: u64,
    pub said: Log,
}

/// One promise of a model, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Promise(pub String);

/// Git's diff.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Intuition,
    Search,
    Compress,
}

/// Where Intuition says to look next, in its words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Focus(pub String);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brief(pub String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    pub tokens: u64,
    pub seconds: u64,
}

/// What a session leaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub model: Model,
    pub tree: Tree,
    pub done: bool,
    pub focus: Focus,
    pub summary: Log,
    pub spent: Spent,
}

/// A harness that failed: what it said, and what it cost.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fault {
    pub said: Log,
    pub spent: Spent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub cycles: u64,
    pub tokens: u64,
    pub seconds: u64,
    pub stall: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Harness,
    Environment,
    Git,
    ModelRefused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Done,
    OutOfBudget,
    Stalled,
    Failed(Failure),
}

/// The state a run carries from session to session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub branch: Branch,
    pub report: Report,
}
