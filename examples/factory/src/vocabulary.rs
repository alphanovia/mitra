//! The words of the factory (see vocabulary.mitra).

use mitra::Observe;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Files by path from the repository's root, as bytes.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The model and the code are opaque in the model: written so in rows.
macro_rules! opaque {
    ($($t:ident),*) => {$(
        impl Observe for $t {
            fn observe(&self) -> String {
                concat!(stringify!($t), " { .. }").to_string()
            }
        }
    )*};
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// A commit, by its hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision(pub String);

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// A folder of the repository, from its root ("" for the root itself).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root(pub String);

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// The branch the output goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location(pub String);

// mitra: implements Mode
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Mode {
    Scratch,
    Diff,
}

// mitra: implements Model
/// A Mitra model: its .mitra files and its mitra.toml, and the file Mitra
/// is pointed at (`entry`, from the repository's root).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub files: Files,
    pub entry: String,
}

// mitra: implements Tree
/// The code: every file under the build's root that git tracks or would
/// track (its ignore rules hold), the model's files aside.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tree {
    pub files: Files,
}

// mitra: implements Request
#[derive(Clone, Debug)]
pub struct Request {
    pub model: Model,
    pub at: Revision,
    pub build: Root,
    pub model_root: Root,
    pub output: Location,
    pub mode: Mode,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// The work folder: a clone of the repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder(pub PathBuf);

// mitra: implements Branch
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: Revision,
    pub tip: Revision,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// git's diff of the .mitra files.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ModelDiff(pub String);

// mitra: implements Tally
/// Mitra's verdicts, counted over the model's ensures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Observe)]
pub struct Tally {
    pub explained: i64,
    pub assumed: i64,
    pub contradicted: i64,
    pub unsupported: i64,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Diagnostics(pub String);

// mitra: implements Language
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Language {
    Rust,
}

// mitra: implements Capability
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Capability {
    RustUnit,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// A test, by its name: the file of its test binary, then its path in it
/// (`tests/scenarios.rs::a_model_alone…`); a doc test's line left out.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct TestName(pub String);

/// One promise of a model, as written: a claim, an ensure or a require
/// (whitespace and comments aside).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Promise(pub String);

// mitra: implements TestReport
/// `run`: tests run; `failed`: tests failed, a build that fails counting
/// one; `passed`: the name of each test that passed.
#[derive(Clone, Debug, PartialEq, Eq, Default, Observe)]
pub struct TestReport {
    pub run: i64,
    pub failed: i64,
    pub passed: Vec<TestName>,
    pub said: Diagnostics,
}

// mitra: implements CoderKind
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Observe)]
pub enum CoderKind {
    Fake,
    OpenCode,
    ClaudeCode,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Brief(pub String);

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// Lines of text, oldest first.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Log(pub Vec<String>);

impl Log {
    pub fn of(line: impl Into<String>) -> Log {
        Log(vec![line.into()])
    }
}

// mitra: implements Budget
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub struct Budget {
    pub steps: i64,
    pub turns: i64,
    pub tokens: i64,
    pub seconds: i64,
    pub stall: i64,
}

// mitra: implements Goal
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub struct Goal {
    pub accept_assumed: bool,
    pub reviewed: bool,
}

// mitra: implements Spent
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Observe)]
pub struct Spent {
    pub tokens: i64,
    pub seconds: i64,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Reviews(pub String);

// mitra: implements Round
/// One turn of an agent, as the factory reads it after the turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub model: Model,
    pub tree: Tree,
    pub reviews: Reviews,
    pub approved: bool,
    pub spent: Spent,
    pub reasoning: Log,
}

// Not tied: a tuple struct, which Mitra has no form for yet (R013).
/// The parts a step builds: the model's files, by path.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Focus(pub Vec<String>);

// mitra: implements Failure
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Failure {
    Coder,
    Git,
    Setup,
    ModelRefused,
}

// mitra: implements Stop
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Stop {
    Done,
    OutOfBudget,
    NoProgress,
    Failed(Failure),
}

// mitra: implements Remark
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub enum Remark {
    OldModelHolds,
    OldModelBroken,
    NewModelHeldBefore,
    TestsNotGrown,
}

// mitra: implements Report
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub mode: Mode,
    pub stop: Stop,
    pub steps: i64,
    pub turns: i64,
    pub spent: Spent,
    pub tally: Tally,
    pub tests: TestReport,
    pub old_model: Model,
    pub requested_model: Model,
    pub output_model: Model,
    pub model_change: ModelDiff,
    /// The requested model's promises the output no longer states.
    pub lost: Vec<Promise>,
    pub proposals: Vec<ModelDiff>,
    pub reviewed: bool,
    pub remarks: Vec<Remark>,
    pub reasoning: Log,
    pub log: Log,
    pub reviews: Reviews,
}

// mitra: implements Delivery
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub branch: Branch,
    pub report: Report,
}

// mitra: implements Run
/// A run as it goes: what each turn carries to the next.
#[derive(Clone, Debug, Observe)]
pub struct Run {
    pub model: Model,
    pub tree: Tree,
    pub tip: Revision,
    pub steps: i64,
    pub turns: i64,
    pub stall: i64,
    pub spent: Spent,
    pub tests: TestReport,
    pub floor: TestReport,
    pub tally: Tally,
    pub reviews: Reviews,
    pub reviewed: bool,
    pub proposals: Vec<ModelDiff>,
    pub failed: Option<Failure>,
    pub reasoning: Log,
    pub log: Log,
}

opaque!(Revision, Root, Location, Model, Tree, Folder, Branch, ModelDiff, Diagnostics, Brief, Log, Reviews, TestName, Focus, Promise);
