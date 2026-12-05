//! What the factory uses and does not own (src/world.mitra): git, Mitra,
//! the build, the coding harnesses and the machine, each a trait whose
//! methods are all the factory uses of it; and what each session is told.

use crate::model::*;
use std::collections::BTreeSet;
use std::path::Path;

// mitra: implements Git
pub trait Git {
    // mitra: implements Git::start
    /// The request's state, committed on its revision before any session.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    // mitra: implements Git::commit
    /// A commit of the folder on `tip`; none (`tip` back) if unchanged.
    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log>;
    // mitra: implements Git::change
    /// What changed between two commits.
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    // mitra: implements Git::branch
    /// The output: a branch from the request's revision to the last commit.
    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log>;
    // mitra: implements Git::diff
    /// Each line that differs between two models, file by file.
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        diff(old, new)
    }
}

// mitra: implements Mitra
pub trait Mitra {
    // mitra: implements Mitra::check
    /// `mitra check`: the model alone, refused with its reasons.
    fn check(&self, m: &Model) -> Result<Model, Log>;
    // mitra: implements Mitra::explain
    /// `mitra explain`: a verdict for each thing it judges.
    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally;
    // mitra: implements Mitra::lost
    /// The promises of `old` that `new` no longer states as written.
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        lost(old, new)
    }
}

// mitra: implements Build
pub trait Build {
    // mitra: implements Build::run
    /// The build and every test it offers, run by the factory itself.
    fn run(&self, t: &Tree) -> Tests;
    // mitra: implements Build::size
    /// The code and model's lines, blank lines and comments aside.
    fn size(&self, m: &Model, t: &Tree) -> i64 {
        size(m, t)
    }
}

// mitra: implements Coder
pub trait Coder {
    // mitra: implements Coder::work
    /// One fresh session: the agent works in the folder from its brief.
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault>;
}

// mitra: implements Machine
pub trait Machine {
    // mitra: implements Machine::probe
    /// Before any session: the tools are there and each harness runs a
    /// shell command, bare; from then on the machine is kept awake.
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}

// ---- The pure verbs behind the defaults.

/// Each line that differs between two models, file by file: `-` lines
/// gone, `+` lines new, from a longest common subsequence.
pub fn diff(old: &Model, new: &Model) -> Diff {
    let names: BTreeSet<&String> = old.files.keys().chain(new.files.keys()).collect();
    let lines = |m: &Model, n: &String| -> Vec<String> { m.files.get(n).map(|s| s.lines().map(String::from).collect()).unwrap_or_default() };
    let mut out = String::new();
    for n in names {
        let (a, b) = (lines(old, n), lines(new, n));
        if a == b {
            continue;
        }
        out += &format!("--- {n}\n+++ {n}\n");
        let mut l = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                l[i][j] = if a[i] == b[j] { l[i + 1][j + 1] + 1 } else { l[i + 1][j].max(l[i][j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                i += 1;
                j += 1;
            } else if j < b.len() && (i == a.len() || l[i][j + 1] >= l[i + 1][j]) {
                out += &format!("+{}\n", b[j]);
                j += 1;
            } else {
                out += &format!("-{}\n", a[i]);
                i += 1;
            }
        }
    }
    Diff { text: out }
}

/// A line without its `//` comment, strings kept whole.
fn uncommented(line: &str) -> &str {
    let mut in_str = false;
    let b = line.as_bytes();
    for i in 0..b.len() {
        match b[i] {
            b'"' => in_str = !in_str,
            b'/' if !in_str && b.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Each promise of a model as written: every `ensure`, `require` and
/// `claim` statement up to its `;`, spaces made single (the store and
/// comments aside).
pub fn promises(m: &Model) -> BTreeSet<Promise> {
    let mut out = BTreeSet::new();
    for (_, text) in m.files.iter().filter(|(n, _)| n.ends_with(".mitra") && !n.ends_with("evidence.mitra")) {
        let words: Vec<&str> = text.lines().flat_map(|l| uncommented(l).split_whitespace()).collect();
        let mut i = 0;
        while i < words.len() {
            if !["ensure", "require", "claim"].contains(&words[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < words.len() && !words[i].ends_with(';') {
                i += 1;
            }
            i = (i + 1).min(words.len());
            out.insert(Promise { text: words[start..i].join(" ") });
        }
    }
    out
}

/// The promises of `old` that `new` no longer states as written.
pub fn lost(old: &Model, new: &Model) -> Vec<Promise> {
    let kept = promises(new);
    promises(old).into_iter().filter(|p| !kept.contains(p)).collect()
}

/// The model's `.mitra` lines and the code's `.rs` lines, blank lines and
/// `//` comment lines aside.
pub fn size(m: &Model, t: &Tree) -> i64 {
    let count = |files: &Files, ext: &str| -> i64 {
        files
            .iter()
            .filter(|(n, _)| n.ends_with(ext))
            .flat_map(|(_, s)| s.lines())
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"))
            .count() as i64
    };
    count(&m.files, ".mitra") + count(&t.files, ".rs")
}

/// A file of the model: a `.mitra` file or `mitra.toml`.
pub fn is_model_file(name: &str) -> bool {
    name.ends_with(".mitra") || name.rsplit('/').next() == Some("mitra.toml")
}

/// What a folder holds: its model and its code, `.git` and `target` aside.
pub fn read_folder(f: &Folder) -> (Model, Tree) {
    let mut model = Model { entry: f.entry.clone(), ..Model::default() };
    let mut tree = Tree::default();
    let mut all = Files::new();
    walk(&f.path, &f.path, &mut all);
    for (name, text) in all {
        if is_model_file(&name) {
            model.files.insert(name, text);
        } else {
            tree.files.insert(name, text);
        }
    }
    (model, tree)
}

fn walk(root: &Path, dir: &Path, out: &mut Files) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if e.file_name() != ".git" && e.file_name() != "target" {
                walk(root, &p, out);
            }
        } else if let Ok(text) = std::fs::read_to_string(&p) {
            out.insert(p.strip_prefix(root).unwrap_or(&p).to_string_lossy().into_owned(), text);
        }
    }
}

// ---- What each session is told (Briefing).

/// What every brief says first: the prompt, the role, the ask, and where
/// things are in the folder.
fn opening(p: &Prompt, k: Role, ask: &Prompt, f: &Folder, w: &Run) -> String {
    let store = if w.model.files.contains_key("evidence.mitra") { "`evidence.mitra`" } else { "`evidence.mitra` (none yet)" };
    format!(
        "{}\n\n# Your role: {k}\n\n## The ask\n{}\n\n## Where things are\n\
         You work in a git repository, at its root ({}). The Mitra model starts at `{}`, its store of reviews is {store}. \
         The build goes at the root: a Cargo crate, the factory's build. If the model's comments ask for another language or tool, \
         build in Rust all the same and say so in your summary. You may change the model where it is wrong or unclear: say why in your summary. \
         Read the git log: each session before yours is a commit, its summary in the message. You remember nothing else.\n\n\
         After you, the factory itself builds, runs the tests (`cargo test`), asks Mitra (`mitra explain`) and commits what you left: do not commit. \
         The run is done only when every test passes and Mitra explains everything it judges: every ensure, require, claim, rule, link and tie.\n",
        p.text,
        ask.text,
        f.path.display(),
        f.entry
    )
}

/// The tests and Mitra's verdicts as the factory last saw them: all the
/// tests said, or only their failures.
fn state(w: &Run, all: bool) -> String {
    let (t, y) = (&w.tests, &w.tally);
    let mut s = format!(
        "\n## The state\nTests: {} run, {} failed.\nMitra: {} explained, {} assumed, {} contradicted, {} unsupported.\n",
        t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported
    );
    let failing = |l: &&String| all || ["FAILED", "panicked", "error", "no Cargo.toml"].iter().any(|w| l.contains(w));
    let said: Vec<&String> = t.said.lines.iter().filter(failing).collect();
    if !said.is_empty() {
        s += "\n### What the tests said\n";
        for l in &said[said.len().saturating_sub(200)..] {
            s += &format!("{l}\n");
        }
    }
    if !y.said.lines.is_empty() {
        s += &format!("\n### What Mitra says is not explained\n{}\n", y.said.text());
    }
    s
}

const ENDING: &str = "\n## How to end\nEnd your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.\n";

// mitra: implements Briefing::intuition
/// Intuition: the whole state, the last cycle's log, how to review, and
/// the verdict and focus to end with.
pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
    let mut s = opening(p, Role::Intuition, ask, f, w) + &state(w, true);
    if !w.log.lines.is_empty() {
        s += "\n### The last cycle's log\n";
        for l in &w.log.lines[w.log.lines.len().saturating_sub(3)..] {
            s += &format!("{l}\n");
        }
    }
    s += "\n## What you do\nRead the state, the model, the code and the tests. You may write reviews in the store, in your own voice \
          (`agent:factory/intuition`), of what you checked yourself: a tie against its test (`seeing \"test:<name>\"`), a link against what it \
          rests on (`review Part::ensure from holds by ...;`), a claim against the code. Then say whether the run is done and, if not, where to look \
          next: the increment to build or the fix to make.\n\n## How to end\nEnd your answer with three lines: `VERDICT: done` or `VERDICT: go on`, \
          then `FOCUS: ` and where to look next, then `SUMMARY: ` and what you did, in a few words.\n";
    Brief { text: s }
}

// mitra: implements Briefing::search
/// Search: its focus, the failing tests and what Mitra says.
pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
    let s = opening(p, Role::Search, ask, f, w)
        + &state(w, false)
        + &format!(
            "\n## Your focus\n{}\n\n## What you do\nWork on that focus: the code, its tests, and the model where it is wrong or unclear (say why in your summary). \
             Tie the code to the model (`// mitra: implements Part::f` above an item, `// mitra: supports Part::ensure` above a test) \
             and let the tests print what they saw (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.\n",
            focus.text
        )
        + ENDING;
    Brief { text: s }
}

// mitra: implements Briefing::compress
/// Compress: what the last search changed.
pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
    let change: Vec<&str> = last.text.lines().take(1500).collect();
    let s = opening(p, Role::Compress, ask, f, w)
        + &state(w, false)
        + &format!(
            "\n## What the last search changed\n```diff\n{}\n```\n\n## What you do\nMake the code and the model simpler without losing what they promise: \
             keep every test passing and every explained item explained. Write no review: Intuition does.\n",
            change.join("\n")
        )
        + ENDING;
    Brief { text: s }
}
