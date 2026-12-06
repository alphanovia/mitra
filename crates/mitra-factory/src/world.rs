//! What the factory uses and does not own (see world.mitra): git, Mitra,
//! the build, the coding harnesses and the machine. Each is a trait whose
//! methods are all the factory uses of it; the real ones run programs
//! (git.rs, mitra.rs, build.rs, coder.rs, machine.rs), and the tests give
//! fakes (tests/fakes).

use crate::vocabulary::*;

// mitra: implements Git
pub trait Git {
    // mitra: implements Git::start
    /// The request's state, committed on its revision before any session.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    // mitra: implements Git::commit
    /// A commit of the folder on `tip`; none (`tip` back) if unchanged.
    fn commit(&self, f: &Folder, tip: &Revision, message: &Log) -> Result<Revision, Log>;
    // mitra: implements Git::change
    /// What changed between two commits.
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    // mitra: implements Git::diff
    /// What changed between two models.
    fn diff(&self, old: &Model, new: &Model) -> Diff;
    // mitra: implements Git::branch
    /// The output: a branch from the request's revision to the last commit.
    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log>;
}

// mitra: implements Mitra
pub trait Mitra {
    // mitra: implements Mitra::check
    /// `mitra check`: the model alone, refused with its reasons.
    fn check(&self, m: &Model) -> Result<Model, Log>;
    // mitra: implements Mitra::explain
    /// `mitra explain` and `mitra asks`: the verdicts and every ask.
    fn explain(&self, f: &Folder, m: &Model, t: &Tree, r: &Tests) -> Tally;
    // mitra: implements Mitra::lost
    /// The promises of `old` that `new` no longer states as written.
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        crate::mitra::lost(old, new)
    }
}

// mitra: implements Build
pub trait Build {
    // mitra: implements Build::run
    /// The build, its static checks and every test, run by the factory.
    fn run(&self, f: &Folder, t: &Tree) -> Tests;
    // mitra: implements Build::size
    /// The code and model's lines, blank lines and comments aside.
    fn size(&self, m: &Model, t: &Tree) -> i64 {
        crate::build::size(m, t)
    }
}

// mitra: implements Coder
pub trait Coder {
    // mitra: implements Coder::work
    /// One fresh session: the agent works in the folder from its brief;
    /// the model (from `entry`) and the code it left are read after it.
    fn work(&self, b: &Brief, f: &Folder, entry: &str) -> Result<Session, Fault>;
    /// Its name, for the probe's messages.
    fn name(&self) -> String;
    /// Whether it runs a model, which the probe then checks. A script a
    /// test wrote calls none.
    fn calls_a_model(&self) -> bool {
        true
    }
}

// mitra: implements Machine
pub trait Machine {
    // mitra: implements Machine::probe
    /// Before any session: the tools are there and each harness runs a
    /// shell command; from then on the machine is kept awake.
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}
