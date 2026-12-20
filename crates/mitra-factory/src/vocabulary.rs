//! The words of the factory (see vocabulary.mitra). The model's opaque
//! records (`{ .. }`) are, here, files, text and paths.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Files by path, as bytes.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The opaque records print as the model writes them, in rows.
#[cfg(test)]
macro_rules! opaque {
    ($($t:ident),*) => {$(
        impl mitra::Observe for $t {
            fn observe(&self) -> String {
                concat!(stringify!($t), " { .. }").to_string()
            }
        }
    )*};
}
#[cfg(test)]
opaque!(Log, Model, Tree, Focus, Diff);

// mitra: implements Model
/// A model: its files by path from the model's root (its .mitra files,
/// mitra.toml and its store), and the file to start from.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Model {
    pub files: Files,
    pub entry: String,
}

// mitra: implements Tree
/// The code: the build's files by path from the build's root, the
/// model's files left out.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tree {
    pub files: Files,
}

/// A commit, by its hash.
// mitra: implements Revision
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Revision(pub String);

/// The branch the output goes to.
// mitra: implements Location
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location(pub String);

// mitra: implements Folder
/// The work folder, a clone of `repository`; the model is under
/// `model_root` in it, the build under `build_root` (both from the
/// repository's root, "" for the root itself).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub repository: String,
    pub model_root: String,
    pub build_root: String,
}

// mitra: implements Branch
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: Revision,
    pub tip: Revision,
}

/// Text for an agent.
// mitra: implements Prompt
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Prompt(pub String);

// mitra: implements Request
#[derive(Clone, Debug)]
pub struct Request {
    pub model: Model,
    pub ask: Prompt,
    pub at: Revision,
    pub output: Location,
}

// mitra: implements Tests
/// The build and its tests as the factory ran them; `lint`, the static
/// checks that failed; `output` is the run's whole output, for `mitra
/// explain --report`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tests {
    pub run: i64,
    pub failed: i64,
    pub lint: i64,
    pub said: Log,
    pub output: String,
}

#[cfg(test)]
impl mitra::Observe for Tests {
    fn observe(&self) -> String {
        format!("Tests {{ run: {}, failed: {}, lint: {}, said: Log {{ .. }}, .. }}", self.run, self.failed, self.lint)
    }
}

// mitra: implements Tally
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(test, derive(mitra::Observe))]
pub struct Tally {
    pub explained: i64,
    pub assumed: i64,
    pub contradicted: i64,
    pub unsupported: i64,
    pub unmeasured: i64,
    pub said: Log,
}

/// One promise of a model, as written (whitespace and comments aside).
// mitra: implements Promise
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Promise(pub String);

/// Git's diff, as text.
// mitra: implements Diff
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Diff(pub String);

// mitra: implements Role
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(mitra::Observe))]
pub enum Role {
    Intuition,
    Search,
    Compress,
}

/// Where Intuition says to look next.
// mitra: implements Focus
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Focus(pub String);

/// Lines of text.
// mitra: implements Log
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Log(pub Vec<String>);

impl Log {
    pub fn of(line: impl Into<String>) -> Log {
        Log(vec![line.into()])
    }
    pub fn text(&self) -> String {
        self.0.join("\n")
    }
}

/// What a session is told.
// mitra: implements Brief
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brief(pub String);

// mitra: implements Fault
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub said: Log,
    pub spent: Spent,
}

// mitra: implements Spent
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(test, derive(mitra::Observe))]
pub struct Spent {
    pub tokens: i64,
    pub seconds: i64,
}

// mitra: implements Session
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub model: Model,
    pub tree: Tree,
    pub done: bool,
    pub focus: Focus,
    pub summary: Log,
    pub spent: Spent,
}

// mitra: implements Budget
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(mitra::Observe))]
pub struct Budget {
    pub cycles: i64,
    pub tokens: i64,
    pub seconds: i64,
    pub stall: i64,
}

// mitra: implements Failure
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(mitra::Observe))]
pub enum Failure {
    Harness,
    Environment,
    Git,
    ModelRefused,
}

// mitra: implements Stop
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(mitra::Observe))]
pub enum Stop {
    Done,
    OutOfBudget,
    Stalled,
    Failed(Failure),
}

// mitra: implements Run
#[derive(Clone, Debug)]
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
#[derive(Clone, Debug)]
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
#[derive(Clone, Debug)]
pub struct Delivery {
    pub branch: Branch,
    pub report: Report,
}
