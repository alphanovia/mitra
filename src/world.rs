//! What the factory uses and does not own (src/world.mitra): git, Mitra,
//! the build, the coding harnesses and the machine, each a trait whose
//! methods are all the factory uses of it; and the briefs.

use crate::model::*;
use std::collections::BTreeSet;
use std::path::Path;

// mitra: implements Git
pub trait Git {
    /// The request's state, committed on its revision before any session.
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log>;
    /// A commit of the folder on `tip`; none (`tip` back) if unchanged.
    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log>;
    /// What changed between two commits.
    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff;
    /// The output: a branch from the request's revision to the last commit.
    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log>;
    /// What changed between two models: each line that differs, file by file.
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        diff(old, new)
    }
}

// mitra: implements Mitra
pub trait Mitra {
    /// `mitra check`: the model alone, refused with its reasons.
    fn check(&self, m: &Model) -> Result<Model, Log>;
    /// `mitra explain`: a verdict for each thing it judges.
    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally;
    /// The promises of `old` that `new` no longer states as written.
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        lost(old, new)
    }
}

// mitra: implements Build
pub trait Build {
    /// The build and every test it offers, run by the factory itself.
    fn run(&self, t: &Tree) -> Tests;
    /// The code and model's lines, blank lines and comments aside.
    fn size(&self, m: &Model, t: &Tree) -> i64 {
        size(m, t)
    }
}

// mitra: implements Coder
pub trait Coder {
    /// One fresh session: the agent works in the folder from its brief.
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault>;
}

// mitra: implements Machine
pub trait Machine {
    /// Before any session: the tools are there and each harness runs a
    /// shell command; from then on the machine is kept awake.
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log>;
}

// ---- Pure helpers behind the default verbs.

/// Each line that differs between two models, file by file.
pub fn diff(old: &Model, new: &Model) -> Diff {
    let names: BTreeSet<&String> = old.files.keys().chain(new.files.keys()).collect();
    let mut out = String::new();
    for n in names {
        let a: Vec<&str> = old.files.get(n).map(|s| s.lines().collect()).unwrap_or_default();
        let b: Vec<&str> = new.files.get(n).map(|s| s.lines().collect()).unwrap_or_default();
        if a == b {
            continue;
        }
        out.push_str(&format!("--- {n}\n+++ {n}\n"));
        for l in line_diff(&a, &b) {
            out.push_str(&l);
            out.push('\n');
        }
    }
    Diff { text: out }
}

/// `-` and `+` lines from a longest common subsequence.
fn line_diff(a: &[&str], b: &[&str]) -> Vec<String> {
    let (n, m) = (a.len(), b.len());
    let mut l = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i][j] = if a[i] == b[j] { l[i + 1][j + 1] + 1 } else { l[i + 1][j].max(l[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if j < m && (i == n || l[i][j + 1] >= l[i + 1][j]) {
            out.push(format!("+{}", b[j]));
            j += 1;
        } else {
            out.push(format!("-{}", a[i]));
            i += 1;
        }
    }
    out
}

/// The model's text with `//` comments dropped (strings kept).
fn uncommented(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut in_str = false;
        let cs: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            if cs[i] == '"' {
                in_str = !in_str;
            } else if !in_str && cs[i] == '/' && cs.get(i + 1) == Some(&'/') {
                break;
            }
            out.push(cs[i]);
            i += 1;
        }
        out.push('\n');
    }
    out
}

/// Each promise of a model as written: every `ensure`, `require` and
/// `claim` statement, up to its `;`, its spaces made single.
pub fn promises(m: &Model) -> BTreeSet<Promise> {
    let mut out = BTreeSet::new();
    for (name, text) in &m.files {
        if !name.ends_with(".mitra") || name.ends_with("evidence.mitra") {
            continue;
        }
        let words: Vec<String> = uncommented(text).split_whitespace().map(String::from).collect();
        let mut i = 0;
        while i < words.len() {
            if ["ensure", "require", "claim"].contains(&words[i].as_str()) {
                let mut s = vec![];
                while i < words.len() {
                    s.push(words[i].clone());
                    i += 1;
                    if s.last().is_some_and(|w| w.ends_with(';')) {
                        break;
                    }
                }
                out.insert(Promise { text: s.join(" ") });
            } else {
                i += 1;
            }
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
/// `//` comments aside.
pub fn size(m: &Model, t: &Tree) -> i64 {
    let count = |text: &String| {
        text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//")).count() as i64
    };
    let model: i64 = m.files.iter().filter(|(n, _)| n.ends_with(".mitra")).map(|(_, s)| count(s)).sum();
    let code: i64 = t.files.iter().filter(|(n, _)| n.ends_with(".rs")).map(|(_, s)| count(s)).sum();
    model + code
}

/// What a folder holds: its model (`.mitra` files and `mitra.toml`) and
/// its code (the rest), `.git` and `target` aside.
pub fn read_folder(f: &Folder) -> (Model, Tree) {
    let mut model = Model { entry: f.entry.clone(), ..Model::default() };
    let mut tree = Tree::default();
    walk(&f.path, &f.path, &mut |name, text| {
        if is_model_file(&name) {
            model.files.insert(name, text);
        } else {
            tree.files.insert(name, text);
        }
    });
    (model, tree)
}

/// A file of the model: a `.mitra` file or `mitra.toml`.
pub fn is_model_file(name: &str) -> bool {
    name.ends_with(".mitra") || name == "mitra.toml" || name.ends_with("/mitra.toml")
}

fn walk(root: &Path, dir: &Path, each: &mut dyn FnMut(String, String)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if name != ".git" && name != "target" {
                walk(root, &p, each);
            }
        } else if let Ok(text) = std::fs::read_to_string(&p) {
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().into_owned();
            each(rel, text);
        }
    }
}

// ---- What each session is told (Briefing).

/// What every brief says first: the role, its prompt, the ask, and where
/// things are in the folder.
fn opening(p: &Prompt, role: Role, ask: &Prompt, f: &Folder, w: &Run) -> String {
    let store = if w.model.files.contains_key("evidence.mitra") { "`evidence.mitra`" } else { "`evidence.mitra` (none yet)" };
    format!(
        "{}\n\n# Your role: {role}\n\n## The ask\n{}\n\n## Where things are\n\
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

/// The tests and Mitra's verdicts, as the factory last saw them.
fn state(w: &Run, all: bool) -> String {
    let t = &w.tests;
    let y = &w.tally;
    let mut s = format!(
        "\n## The state\nTests: {} run, {} failed.\nMitra: {} explained, {} assumed, {} contradicted, {} unsupported.\n",
        t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported
    );
    let said: Vec<&String> = if all {
        t.said.lines.iter().collect()
    } else {
        t.said.lines.iter().filter(|l| l.contains("FAILED") || l.contains("panicked") || l.starts_with("error") || l.contains("no Cargo.toml")).collect()
    };
    if !said.is_empty() {
        s.push_str("\n### What the tests said\n");
        for l in said.iter().rev().take(200).rev() {
            s.push_str(l);
            s.push('\n');
        }
    }
    if !y.said.lines.is_empty() {
        s.push_str("\n### What Mitra says is not explained\n");
        s.push_str(&y.said.text());
        s.push('\n');
    }
    s
}

const OWN_WORK: &str = "Work on that focus: the code, its tests, and the model where it is wrong or unclear (say why in your summary). \
Tie the code to the model (`// mitra: implements Part::f` above an item, `// mitra: supports Part::ensure` above a test) \
and let the tests print what they saw (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.";

const ENDING: &str = "\n## How to end\nEnd your answer with a line `SUMMARY: ` and what you did, in a few words: it names the commit.\n";

// mitra: implements Briefing::intuition
/// Intuition: the whole state, the last cycle's log, how to review, and
/// the verdict and focus to end with.
pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
    let mut s = opening(p, Role::Intuition, ask, f, w);
    s.push_str(&state(w, true));
    if !w.log.lines.is_empty() {
        s.push_str("\n### The last cycle's log\n");
        for l in w.log.lines.iter().rev().take(3).rev() {
            s.push_str(l);
            s.push('\n');
        }
    }
    s.push_str(
        "\n## What you do\nRead the state, the model, the code and the tests. You may write reviews in the store, in your own voice \
         (`agent:factory/intuition`), of what you checked yourself: a tie against its test (`seeing \"test:<name>\"`), a link against what it \
         rests on (`review Part::ensure from holds by ...;`), a claim against the code. Then say whether the run is done and, if not, where to look \
         next: the increment to build or the fix to make.\n\n## How to end\nEnd your answer with three lines: `VERDICT: done` or `VERDICT: go on`, \
         then `FOCUS: ` and where to look next, then `SUMMARY: ` and what you did, in a few words.\n",
    );
    Brief { text: s }
}

// mitra: implements Briefing::search
/// Search: its focus, the failing tests and what Mitra says.
pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
    let mut s = opening(p, Role::Search, ask, f, w);
    s.push_str(&state(w, false));
    s.push_str(&format!("\n## Your focus\n{}\n\n## What you do\n{OWN_WORK}\n", focus.text));
    s.push_str(ENDING);
    Brief { text: s }
}

// mitra: implements Briefing::compress
/// Compress: what the last search changed.
pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
    let mut s = opening(p, Role::Compress, ask, f, w);
    s.push_str(&state(w, false));
    let change: String = last.text.lines().take(1500).collect::<Vec<_>>().join("\n");
    s.push_str(&format!(
        "\n## What the last search changed\n```diff\n{change}\n```\n\n## What you do\nMake the code and the model simpler without losing what they promise: \
         keep every test passing and every explained item explained. Write no review: Intuition does.\n"
    ));
    s.push_str(ENDING);
    Brief { text: s }
}
