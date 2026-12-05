//! What the factory uses and does not own (world.mitra): each environment
//! is a trait, its verbs all the factory uses of it.

use crate::model::*;

// mitra: implements Git
pub trait Git {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    /// A folder unchanged since `tip` makes no commit: `tip` is returned.
    fn commit(&self, f: &Folder, tip: &Revision, message: &Log) -> Result<Revision, Log>;
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    fn diff(&self, old: &Model, new: &Model) -> Diff;
    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log>;
}

// mitra: implements Mitra
pub trait Mitra {
    fn check(&self, m: &Model) -> Result<Model, Log>;
    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally;
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise>;
}

// mitra: implements Build
pub trait Build {
    fn run(&self, t: &Tree) -> Tests;
    fn size(&self, m: &Model, t: &Tree) -> u64;
}

// mitra: implements Coder
pub trait Coder {
    /// One fresh session; an Err: the harness failed.
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault>;
}

// mitra: implements Machine
pub trait Machine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}

/// What each session is told: text.
// mitra: implements Briefing
pub mod briefing {
    use crate::model::*;

    fn state(w: &Run) -> String {
        format!(
            "Tests: {} run, {} failed.\n{}\nMitra: {} explained, {} assumed, {} contradicted, {} unsupported.\n{}\nLast log:\n{}",
            w.tests.run, w.tests.failed, w.tests.said.0,
            w.tally.explained, w.tally.assumed, w.tally.contradicted, w.tally.unsupported,
            w.tally.said.0, w.log.0
        )
    }

    fn common(role: &str, p: &Prompt, ask: &Prompt, f: &Folder) -> String {
        format!(
            "# Your role: {role}\n{}\n\n## The ask\n{}\n\n## Where things are\nThe work folder is {}. The build is the factory's: a Cargo crate at its root. What the model's comments ask of another language or tool is not followed; say so in your summary. Change the model where it is wrong and say so in your summary.\n",
            p.0, ask.0, f.path.display()
        )
    }

    // mitra: implements Briefing::intuition
    pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n## The state\n{}\n\nEnd with `VERDICT: done` or `VERDICT: go on`, then `FOCUS:` and where to look.\n",
            common("Intuition", p, ask, f), state(w)
        ))
    }

    // mitra: implements Briefing::search
    pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n## The state\n{}\n\n## Your focus\n{}\n",
            common("Search", p, ask, f), state(w), focus.0
        ))
    }

    // mitra: implements Briefing::compress
    pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
        let _ = w;
        Brief(format!(
            "{}\n## What the last search changed\n{}\n",
            common("Compress", p, ask, f), last.0
        ))
    }
}
