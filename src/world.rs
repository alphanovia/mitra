//! What the factory uses and does not own, as traits (`src/world.mitra`
//! environments), and what each session is told (`Briefing`).

use crate::model::*;

// mitra: implements Git
pub trait Git {
    /// A fresh clone at the request's revision, the build's sources
    /// cleared, the requested model written, committed.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    /// A commit of the folder as it is, on `tip`; none if nothing changed.
    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log>;
    /// What changed between two commits.
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    /// What changed between two models, file by file.
    fn diff(&self, old: &Model, new: &Model) -> Diff;
    /// The output branch, from the request's revision to the tip.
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
    /// One fresh session in the folder, from the brief alone.
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault>;
}

// mitra: implements Coder
/// The coder an agent holds: any harness behind the trait, as one type.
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
    /// work; the machine is kept awake from then until it is dropped.
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}

/// What each session is told.
pub struct Briefing;

impl Briefing {
    // mitra: implements Briefing::intuition
    pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
        let mut s = header(p, Role::Intuition, ask, f, w);
        s.push_str("\n### The last cycle\n");
        s.push_str(&last_cycle(&w.log));
        s.push_str(
            "\n## What you do\n\
             Read the model, the code and the state, and recognise what matters most. \
             You may review in the store, in your own voice `agent:factory/intuition`, what you \
             checked yourself: a tie against its test (`review X holds by \"agent:factory/intuition\" seeing \"test:name\";`), \
             a link against what it rests on (`review X from holds by …;`), a claim against the code. \
             Write no code.\n\n\
             ## How to end\n\
             End your answer with three lines: `VERDICT: done` if nothing is left to explain and every test passes, \
             else `VERDICT: go on`; then `FOCUS: ` and where the search should look next, the increment to build \
             or the fix to make; then `SUMMARY: ` and what you did, in a few words: it names the commit.\n",
        );
        Brief { text: s }
    }

    // mitra: implements Briefing::search
    pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
        let mut s = header(p, Role::Search, ask, f, w);
        s.push_str("\n## Your focus\n");
        s.push_str(if focus.text.trim().is_empty() { "(none given: make the failing tests pass, then explain what Mitra does not)" } else { focus.text.trim() });
        s.push_str(
            "\n\n## What you do\n\
             Work on that focus: the code, its tests, and the model where it is wrong or unclear (say why in your summary). \
             Tie the code to the model (`// mitra: implements Part::f` above an item, `// mitra: supports Part::ensure` above a test) \
             and let the tests print what they saw (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.\n\n\
             ## How to end\n\
             End your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.\n",
        );
        Brief { text: s }
    }

    // mitra: implements Briefing::compress
    pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
        let mut s = header(p, Role::Compress, ask, f, w);
        s.push_str("\n## What the search changed\n```diff\n");
        s.push_str(&capped(last.text.lines(), 400));
        s.push_str(
            "\n```\n\n## What you do\n\
             Make the code and the model simpler, nudged by what the search just changed, without losing what \
             they promise: every test still passes and Mitra explains at least as much. Write no review.\n\n\
             ## How to end\n\
             End your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.\n",
        );
        Brief { text: s }
    }
}

/// The role, the ask, where things are, and the state.
fn header(p: &Prompt, k: Role, ask: &Prompt, f: &Folder, w: &Run) -> String {
    let entry = f.entry.display();
    let store = crate::tools::STORE;
    format!(
        "{prompt}\n\n# Your role: {role}\n\n## The ask\n{ask}\n\n## Where things are\n\
         You work in a git repository, at its root. The Mitra model starts at `{entry}`, its store of reviews is `{store}`. \
         The build goes at the root: a Cargo crate, the factory's build. If the model's comments ask for another language \
         or tool, build in Rust all the same and say so in your summary. The model may be changed where it is wrong or \
         unclear: say so, and why, in your summary. Read the git log: each session before yours is a commit, its summary \
         in the message. You remember nothing else.\n\n\
         After you, the factory itself builds, runs the tests (`cargo test`), asks Mitra (`mitra explain`) and commits \
         what you left: do not commit. The run is done only when every test passes and Mitra explains everything it \
         judges: every ensure, require, claim, rule, link and tie.\n\n\
         ## The state\nTests: {tests_counts}.\nMitra: {mitra_counts}.\n\n\
         ### What the tests said\n{tests}\n\n### What Mitra says is not explained\n{mitra}\n",
        prompt = p.text.trim(),
        role = k.name(),
        ask = ask.text.trim(),
        tests_counts = w.tests.counts(),
        mitra_counts = w.tally.counts(),
        tests = tests_said(&w.tests),
        mitra = mitra_said(&w.tally),
    )
}

/// What the tests said that matters: not the passing lines nor the rows.
fn tests_said(t: &Tests) -> String {
    let keep = t.said.lines.iter().map(String::as_str).filter(|l| {
        let l = l.trim();
        !(l.is_empty()
            || (l.starts_with("test ") && l.ends_with("... ok"))
            || l.starts_with("mitra: ")
            || l.starts_with("Compiling")
            || l.starts_with("Running")
            || l.starts_with("Doc-tests")
            || l.starts_with("Finished"))
    });
    let kept: Vec<&str> = keep.collect();
    let skip = kept.len().saturating_sub(80);
    or_nothing(capped(kept[skip..].iter().copied(), 80))
}

/// What Mitra says, but for the lines that are explained.
fn mitra_said(y: &Tally) -> String {
    or_nothing(capped(
        y.said.lines.iter().map(String::as_str).filter(|l| !l.starts_with("explained") && !l.trim().is_empty()),
        200,
    ))
}

fn or_nothing(text: String) -> String {
    if text.is_empty() { "(nothing)".into() } else { text }
}

fn last_cycle(log: &Log) -> String {
    let n = log.lines.len();
    let text = capped(log.lines[n.saturating_sub(6)..].iter().map(String::as_str), 6);
    if text.is_empty() { "(none yet: this is the first session)\n".into() } else { text + "\n" }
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
