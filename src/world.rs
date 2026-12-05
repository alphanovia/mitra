//! What the factory uses and does not own (world.mitra): each tool is a
//! trait, its methods all the factory uses of it; and the briefs.

use crate::model::*;

// mitra: implements Git
pub trait Git {
    /// The request's state, committed on its revision: a fresh clone, the
    /// build's sources cleared, the requested model written.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    /// A commit of the folder on `tip`; none if nothing changed.
    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log>;
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    fn diff(&self, old: &Model, new: &Model) -> Diff;
    /// The output branch, from the request's revision to `tip`.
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
    /// One fresh session in the folder, from the brief alone.
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault>;
}

// mitra: implements Machine
pub trait Machine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}

/// What each session is told (Briefing).
pub mod briefing {
    use crate::model::*;

    const END: &str = "## How to end\nEnd your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.\n";

    /// The role, its prompt, the ask and where things are in the folder.
    fn head(k: Role, p: &Prompt, ask: &Prompt, f: &Folder) -> String {
        let entry = f.entry.display();
        format!(
            "{}\n\n# Your role: {k:?}\n\n## The ask\n{}\n\n## Where things are\n\
             You work in a git repository, at its root. The Mitra model starts at `{entry}`, its store of reviews is `evidence.mitra`. \
             The build goes in the root: a Cargo crate, the factory's build. If the model's comments ask for another language or tool, \
             build in Rust all the same and say so in your summary. The model may be changed where it is wrong: say how in your summary. \
             Read the git log: each session before yours is a commit, its summary in the message. You remember nothing else.\n\n\
             After you, the factory itself builds, runs the tests (`cargo test`), asks Mitra (`mitra explain`) and commits what you left: do not commit. \
             The run is done only when every test passes and Mitra explains everything it judges: every ensure, require, claim, rule, link and tie.\n",
            p.0, ask.0
        )
    }

    /// The tests and Mitra's verdicts, with what they said.
    fn state(w: &Run, all: bool) -> String {
        let t = &w.tests;
        let y = &w.tally;
        let said = |l: &Log| {
            if all {
                l.0.trim().to_string()
            } else {
                l.0.lines().filter(|x| !x.trim().is_empty()).rev().take(60).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
            }
        };
        format!(
            "## The state\nTests: {} run, {} failed.\nMitra: {} explained, {} assumed, {} contradicted, {} unsupported.\n\n\
             ### What the tests said\n{}\n\n### What Mitra says is not explained\n{}\n",
            t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported,
            if t.failed == 0 && !all { "all passed".to_string() } else { said(&t.said) },
            said(&y.said)
        )
    }

    // mitra: implements Briefing::intuition
    pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n{}\n## The last cycle's log\n{}\n\n## What you do\n\
             Read the state, the model and the code. You may review in the store, in your own voice (`agent:factory/intuition`), \
             what you checked yourself: a tie against its test, a link against what it rests on, a claim against the code. \
             Then say whether the run is done, with a line `VERDICT: done` or `VERDICT: go on`, then a line `FOCUS: ` and where to look next: \
             the increment to build or the fix to make.\n\n{END}",
            head(Role::Intuition, p, ask, f),
            state(w, true),
            if w.log.0.is_empty() { "(no cycle yet)" } else { w.log.0.trim() }
        ))
    }

    // mitra: implements Briefing::search
    pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n{}\n## Your focus\n{}\n\n## What you do\n\
             Work on that focus: the code, its tests, and the model where it is wrong or unclear (say why in your summary). \
             Tie the code to the model (`// mitra: implements Part::f` above an item, `// mitra: supports Part::ensure` above a test) \
             and let the tests print what they saw (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.\n\n{END}",
            head(Role::Search, p, ask, f),
            state(w, false),
            focus.0
        ))
    }

    // mitra: implements Briefing::compress
    pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n{}\n## What the last search changed\n```diff\n{}\n```\n\n## What you do\n\
             Make the code and the model simpler, nudged by what the search just changed, without losing what they promise: \
             the tests still pass and Mitra explains no less. Write no review: Intuition does.\n\n{END}",
            head(Role::Compress, p, ask, f),
            state(w, false),
            match last.0.trim() {
                "" => "(nothing)".to_string(),
                d if d.len() > 60_000 => format!("{}\n... (cut: `git log -p` shows the rest)", &d[..d.floor_char_boundary(60_000)]),
                d => d.to_string(),
            }
        ))
    }
}
