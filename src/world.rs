//! What the factory uses and does not own (`src/world.mitra`): each
//! environment is a trait, its verbs all the factory uses of it; and what
//! each session is told (`Briefing`).

use crate::model::*;

/// The model's store, beside its entry, at the model's root.
pub const STORE: &str = "evidence.mitra";

// mitra: implements Git
pub trait Git {
    /// A fresh clone at the request's revision, the build's sources
    /// cleared, the requested model written, committed.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    /// A commit of the folder as it is, on `tip`; none if nothing changed.
    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log>;
    /// What changed between two commits.
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    /// Each line that differs between two models, file by file.
    fn diff(&self, old: &Model, new: &Model) -> Diff;
    /// The output: a branch from the request's revision to the tip.
    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log>;
}

// mitra: implements Mitra
pub trait Mitra {
    /// `mitra check`; a model that promises nothing is refused too.
    fn check(&self, m: &Model) -> Result<Model, Log>;
    /// `mitra explain`, from the code and its tests as the factory ran them.
    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally;
    /// The promises of `old` that `new` no longer states as written.
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise>;
}

// mitra: implements Build
pub trait Build {
    /// The build and every test it offers.
    fn run(&self, t: &Tree) -> Tests;
    /// The code and model's lines, blank lines and comments aside.
    fn size(&self, m: &Model, t: &Tree) -> i64;
}

// mitra: implements Coder
pub trait Coder {
    /// One fresh session in the folder, from its brief alone.
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault>;
}

// mitra: implements Coder
/// The coder an agent holds: any harness, as one type.
pub struct AnyCoder {
    pub coder: Box<dyn Coder>,
}

impl AnyCoder {
    pub fn new(c: impl Coder + 'static) -> AnyCoder {
        AnyCoder { coder: Box::new(c) }
    }
}

impl Coder for AnyCoder {
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault> {
        self.coder.work(b, f)
    }
}

// mitra: implements Machine
pub trait Machine {
    /// Before any session: git, the build, mitra and each harness's shell
    /// work; from then until it is dropped, the machine is kept awake.
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}

/// What each session is told.
pub struct Briefing;

impl Briefing {
    // mitra: implements Briefing::intuition
    /// The role's prompt, the ask, the whole state and the last cycle's log.
    pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
        let n = w.log.lines.len();
        let last = w.log.lines[n.saturating_sub(6)..].join("\n");
        let last = if last.is_empty() { "(none yet: this is the first session)".to_string() } else { last };
        Brief {
            text: format!(
                "{}\n### The last cycle\n{last}\n\n## What you do\n\
                 Read the model, the code and the state, and recognise what matters most. \
                 You may review in the store, in your own voice `agent:factory/intuition`, what you checked \
                 yourself: a tie against its test (`review X holds by \"agent:factory/intuition\" seeing \"test:name\";`), \
                 a link against what it rests on (`review X from holds by \"agent:factory/intuition\";`), a claim \
                 against the code. Write no code.\n\n## How to end\n\
                 End your answer with three lines: `VERDICT: done` if nothing is left to explain and every test \
                 passes, else `VERDICT: go on`; then `FOCUS: ` and where the search should look next, the increment \
                 to build or the fix to make; then `SUMMARY: ` and what you did, in a few words: it names the commit.\n",
                header(p, Role::Intuition, ask, f, w)
            ),
        }
    }

    // mitra: implements Briefing::search
    /// The role's prompt, the ask, the state and the focus.
    pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
        let focus = focus.text.trim();
        let focus = if focus.is_empty() { "(none given: make the failing tests pass, then explain what Mitra does not)" } else { focus };
        Brief {
            text: format!(
                "{}\n## Your focus\n{focus}\n\n## What you do\n\
                 Work on that focus: the code, its tests, and the model where it is wrong or unclear (say why in \
                 your summary). Tie the code to the model (`// mitra: implements Part::f` above an item, \
                 `// mitra: supports Part::ensure` above a test) and let the tests print what they saw \
                 (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.\n\n## How to end\n{END}",
                header(p, Role::Search, ask, f, w)
            ),
        }
    }

    // mitra: implements Briefing::compress
    /// The role's prompt, the ask, the state and what the search changed.
    pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
        Brief {
            text: format!(
                "{}\n## What the search changed\n```diff\n{}\n```\n\n## What you do\n\
                 Make the code and the model simpler, nudged by what the search just changed, without losing what \
                 they promise: every test still passes and Mitra explains at least as much. Write no review.\n\n\
                 ## How to end\n{END}",
                header(p, Role::Compress, ask, f, w),
                capped(last.text.lines(), 400)
            ),
        }
    }
}

const END: &str = "End your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.\n";

/// The role, the ask, where things are, and the state.
fn header(p: &Prompt, k: Role, ask: &Prompt, f: &Folder, w: &Run) -> String {
    // What the tests said that matters: not the passing lines, the rows or cargo's progress.
    let tests: Vec<&str> = w
        .tests
        .said
        .lines
        .iter()
        .map(String::as_str)
        .filter(|l| {
            let l = l.trim();
            !(l.is_empty()
                || (l.starts_with("test ") && l.ends_with("... ok"))
                || ["mitra: ", "Compiling", "Running", "Doc-tests", "Finished"].iter().any(|s| l.starts_with(s)))
        })
        .collect();
    let tests = capped(tests[tests.len().saturating_sub(80)..].iter().copied(), 80);
    let mitra = capped(w.tally.said.lines.iter().map(String::as_str).filter(|l| !l.starts_with("explained") && !l.trim().is_empty()), 200);
    let or_nothing = |s: String| if s.is_empty() { "(nothing)".to_string() } else { s };
    format!(
        "{prompt}\n\n# Your role: {role}\n\n## The ask\n{ask}\n\n## Where things are\n\
         You work in a git repository, at its root. The Mitra model starts at `{entry}`, its store of reviews is \
         `{STORE}`. The build goes at the root: a Cargo crate, the factory's build. If the model's comments ask for \
         another language or tool, build in Rust all the same and say so in your summary. The model may be changed \
         where it is wrong or unclear: say so, and why, in your summary. Read the git log: each session before yours \
         is a commit, its summary in the message. You remember nothing else.\n\n\
         After you, the factory itself builds, runs the tests (`cargo test`), asks Mitra (`mitra explain`) and \
         commits what you left: do not commit. The run is done only when every test passes and Mitra explains \
         everything it judges: every ensure, require, claim, rule, link and tie.\n\n\
         ## The state\nTests: {tc}.\nMitra: {mc}.\n\n### What the tests said\n{tests}\n\n\
         ### What Mitra says is not explained\n{mitra}\n",
        prompt = p.text.trim(),
        role = k.name(),
        ask = ask.text.trim(),
        entry = f.entry.display(),
        tc = w.tests.counts(),
        mc = w.tally.counts(),
        tests = or_nothing(tests),
        mitra = or_nothing(mitra),
    )
}

/// At most `n` lines, then how many were left out.
fn capped<'a>(lines: impl Iterator<Item = &'a str>, n: usize) -> String {
    let all: Vec<&str> = lines.collect();
    let mut s = all.iter().take(n).copied().collect::<Vec<_>>().join("\n");
    if all.len() > n {
        s.push_str(&format!("\n… ({} more lines)", all.len() - n));
    }
    s
}
