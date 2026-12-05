//! What the factory uses and does not own (world.mitra): each environment
//! is a trait, its verbs all the factory uses of it.

use crate::model::*;

// mitra: implements Git
pub trait Git {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    /// A folder unchanged since `tip` makes no commit: `tip` is returned.
    /// The message: the role and the summary.
    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log>;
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
pub mod briefing {
    use crate::model::*;

    fn state(w: &Run) -> String {
        format!(
            "Tests: {} run, {} failed.\n{}\nMitra: {} explained, {} assumed, {} contradicted, {} unsupported.\n{}\n\n### The last cycle's log\n{}",
            w.tests.run, w.tests.failed, w.tests.said.0,
            w.tally.explained, w.tally.assumed, w.tally.contradicted, w.tally.unsupported,
            w.tally.said.0, w.log.0
        )
    }

    fn common(role: &str, p: &Prompt, ask: &Prompt, f: &Folder) -> String {
        format!(
            "# Your role: {role}\n{}\n\n## The ask\n{}\n\n## Where things are\nYou work in the folder {}, a git repository, at its root. The Mitra model starts at `{}`, its store of reviews is `evidence.mitra`. The build goes at the root: a Cargo crate, the factory's build. If the model's comments ask for another language or tool, build in Rust all the same and say so in your summary. Read the git log: each session before yours is a commit, its summary in the message. You remember nothing else.\n\nAfter you, the factory itself builds, runs the tests (`cargo test`), asks Mitra (`mitra explain`) and commits what you left: do not commit. Change the model where it is wrong or unclear, and say why in your summary.\n",
            p.0, ask.0, f.path.display(), f.entry.display()
        )
    }

    const SUMMARY: &str = "End your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.";

    // mitra: implements Briefing::intuition
    pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n## The state\n{}\n\n## What you do\nRead the model, the code and the state. You may review in the store, as `agent:factory/intuition`, only what you checked yourself: a tie against its test, a link against what it rests on, a claim against the code.\n\n## How to end\nEnd with `VERDICT: done` or `VERDICT: go on`, then a line `FOCUS:` and where to look next: the increment to build or the fix to make. {SUMMARY}\n",
            common("Intuition", p, ask, f), state(w)
        ))
    }

    // mitra: implements Briefing::search
    pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n## The state\n{}\n\n## Your focus\n{}\n\n## What you do\nWork on that focus: the code, its tests, and the model where it is wrong or unclear. Tie the code to the model (`// mitra: implements Part::f` above an item, `// mitra: supports Part::ensure` above a test) and let the tests print what they saw (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.\n\n## How to end\n{SUMMARY}\n",
            common("Search", p, ask, f), state(w), focus.0
        ))
    }

    // mitra: implements Briefing::compress
    pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, _w: &Run) -> Brief {
        Brief(format!(
            "{}\n## What the last search changed\n{}\n\n## What you do\nMake the code and the model simpler without losing what they promise, nudged by what the search changed; keep the tests passing. Write no review.\n\n## How to end\n{SUMMARY}\n",
            common("Compress", p, ask, f), last.0
        ))
    }
}
