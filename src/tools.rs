//! The real tools: git, mitra and cargo as programs, the coding harnesses
//! and the machine.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use crate::model::*;
use crate::world::{Build, Coder, Git, Machine, Mitra};

// ---- Programs.

/// What a program did: whether it exited 0, and its output.
pub struct Ran {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

impl Ran {
    /// Its output and errors, together.
    pub fn said(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

/// Runs `program` in `dir`, `input` on its input; extra variables set
/// (Some) or removed (None).
pub fn sh(dir: &Path, program: &str, args: &[&str], input: Option<&str>, env: &[(&str, Option<&str>)]) -> Ran {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    for (k, v) in env {
        match v {
            Some(v) => c.env(k, v),
            None => c.env_remove(k),
        };
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => return Ran { ok: false, out: String::new(), err: format!("{program}: {e}\n") },
    };
    if let (Some(text), Some(mut i)) = (input, child.stdin.take()) {
        let text = text.to_string();
        std::thread::spawn(move || {
            let _ = i.write_all(text.as_bytes());
        });
    }
    match child.wait_with_output() {
        Ok(o) => Ran {
            ok: o.status.success(),
            out: String::from_utf8_lossy(&o.stdout).into_owned(),
            err: String::from_utf8_lossy(&o.stderr).into_owned(),
        },
        Err(e) => Ran { ok: false, out: String::new(), err: format!("{program}: {e}\n") },
    }
}

/// A fresh, empty folder of the system's temporary ones.
pub fn scratch(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let p = std::env::temp_dir().join(format!("mitra-factory-{}-{name}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    let _ = fs::create_dir_all(&p);
    p
}

/// `act` in a fresh scratch folder, removed after.
pub fn in_scratch<T>(name: &str, act: impl FnOnce(&Path) -> T) -> T {
    let s = scratch(name);
    let r = act(&s);
    let _ = fs::remove_dir_all(&s);
    r
}

/// Owned strings.
pub fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| a.to_string()).collect()
}

/// The number just before `key` in a line of counts (`3 passed; 1 failed`).
fn count(line: &str, key: &str) -> Option<u64> {
    let words: Vec<&str> = line.split(|c: char| ",.:;()".contains(c) || c.is_whitespace()).filter(|w| !w.is_empty()).collect();
    words.windows(2).find(|w| w[1] == key).and_then(|w| w[0].parse().ok())
}

/// The files under `root` that `keep` keeps, relative to it, sorted;
/// `.git` and `target` aside.
pub fn files(root: &Path, keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    fn walk(root: &Path, d: &Path, keep: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
        let Ok(es) = fs::read_dir(d) else { return };
        for e in es.flatten() {
            let p = e.path();
            let name = e.file_name();
            if p.is_dir() {
                if name != ".git" && name != "target" {
                    walk(root, &p, keep, out);
                }
            } else if let Ok(r) = p.strip_prefix(root) {
                if keep(r) {
                    out.push(r.to_path_buf());
                }
            }
        }
    }
    let mut out = vec![];
    walk(root, root, keep, &mut out);
    out.sort();
    out
}

/// A file of the model: a .mitra file (its store among them) or mitra.toml.
pub fn is_model_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "mitra") || p.file_name().is_some_and(|n| n == "mitra.toml")
}

/// A file of the build: the crate's manifest and lock, Rust sources, and
/// whatever else is in src, tests, benches or examples but the model's.
pub fn is_build_file(p: &Path) -> bool {
    if is_model_file(p) {
        return false;
    }
    let top = p.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    p.extension().is_some_and(|e| e == "rs")
        || ["Cargo.toml", "Cargo.lock"].contains(&top.as_str())
        || ["src", "tests", "benches", "examples"].contains(&top.as_str())
}

fn copy_files(from: &Path, to: &Path, which: &[PathBuf]) -> Result<(), Log> {
    for r in which {
        let dest = to.join(r);
        if let Some(d) = dest.parent() {
            fs::create_dir_all(d).map_err(|e| Log(format!("{}: {e}", d.display())))?;
        }
        fs::copy(from.join(r), &dest).map_err(|e| Log(format!("{}: {e}", r.display())))?;
    }
    Ok(())
}

// ---- Git.

/// Git, its repository the one the requests name revisions of.
// mitra: implements Git
pub struct ProcGit {
    pub repository: String,
}

const AUTHOR: [(&str, Option<&str>); 4] = [
    ("GIT_AUTHOR_NAME", Some("mitra-factory")),
    ("GIT_AUTHOR_EMAIL", Some("factory@localhost")),
    ("GIT_COMMITTER_NAME", Some("mitra-factory")),
    ("GIT_COMMITTER_EMAIL", Some("factory@localhost")),
];

fn git(dir: &Path, args: &[&str]) -> Result<String, Log> {
    let r = sh(dir, "git", args, None, &AUTHOR);
    if r.ok {
        Ok(r.out)
    } else {
        Err(Log(format!("git {}: {}", args.join(" "), r.said().trim())))
    }
}

fn head(dir: &Path) -> Result<Revision, Log> {
    git(dir, &["rev-parse", "HEAD"]).map(|s| Revision(s.trim().to_string()))
}

impl Git for ProcGit {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log> {
        let root = &f.root;
        if fs::read_dir(root).is_ok_and(|mut d| d.next().is_some()) {
            return Err(Log(format!("git: the work folder {} is not empty", root.display())));
        }
        let parent = root.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|e| Log(format!("{}: {e}", parent.display())))?;
        let dest = root.display().to_string();
        git(parent, &["clone", "--quiet", &self.repository, &dest])?;
        git(root, &["checkout", "--quiet", "--detach", &q.at.0])?;
        // The build is never committed.
        let exclude = root.join(".git/info/exclude");
        let mut ex = fs::read_to_string(&exclude).unwrap_or_default();
        ex.push_str("\ntarget/\n");
        fs::write(&exclude, ex).map_err(|e| Log(format!("{}: {e}", exclude.display())))?;
        // A build from scratch, and the requested model in place of the old.
        for r in files(root, &|p| is_build_file(p) || is_model_file(p)) {
            fs::remove_file(root.join(&r)).map_err(|e| Log(format!("{}: {e}", r.display())))?;
        }
        copy_files(&q.model.root, root, &files(&q.model.root, &is_model_file))?;
        git(root, &["add", "-A"])?;
        git(root, &["commit", "--quiet", "--allow-empty", "-m", "factory: the request"])?;
        head(root)
    }

    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        git(&f.root, &["add", "-A"])?;
        if git(&f.root, &["status", "--porcelain"])?.trim().is_empty() && head(&f.root)? == *tip {
            return Ok(tip.clone());
        }
        let message = format!("factory: {k:?}: {}", summary.0.trim());
        git(&f.root, &["commit", "--quiet", "--allow-empty", "-m", &message])?;
        head(&f.root)
    }

    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff(git(&f.root, &["diff", &from.0, &to.0]).unwrap_or_else(|l| l.0))
    }

    fn diff(&self, old: &Model, new: &Model) -> Diff {
        Diff(in_scratch("diff", |s| {
            let copy = |m: &Model, side: &str| copy_files(&m.root, &s.join(side), &files(&m.root, &is_model_file));
            match copy(old, "old").and_then(|_| copy(new, "new")) {
                Ok(()) => {
                    let _ = fs::create_dir_all(s.join("old"));
                    let _ = fs::create_dir_all(s.join("new"));
                    sh(s, "git", &["diff", "--no-index", "old", "new"], None, &[]).out
                }
                Err(l) => l.0,
            }
        }))
    }

    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        git(&f.root, &["merge-base", "--is-ancestor", &from.0, &tip.0])
            .map_err(|_| Log(format!("git: {} does not come from {}", tip.0, from.0)))?;
        git(&f.root, &["push", "--quiet", "origin", &format!("{}:refs/heads/{}", tip.0, to.0)])?;
        Ok(Branch { name: to.0.clone(), from: from.clone(), tip: tip.clone() })
    }
}

// ---- Mitra.

/// `mitra`, the program.
// mitra: implements Mitra
pub struct ProcMitra {
    pub program: PathBuf,
}

/// The promises of a model: each `ensure`, `require` and `claim`
/// statement of its .mitra files, its store aside, comments dropped and
/// spaces collapsed.
pub fn promises(m: &Model) -> Vec<Promise> {
    let mut out = vec![];
    for r in files(&m.root, &|p| p.extension().is_some_and(|e| e == "mitra") && p != Path::new("evidence.mitra")) {
        let text = fs::read_to_string(m.root.join(&r)).unwrap_or_default();
        out.extend(statements(&text).into_iter().map(Promise));
    }
    out
}

/// The `ensure`, `require` and `claim` statements of a text, up to their `;`.
fn statements(text: &str) -> Vec<String> {
    // The text without comments, strings kept whole.
    let mut code = String::new();
    let mut cs = text.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '"' => {
                code.push(c);
                while let Some(d) = cs.next() {
                    code.push(d);
                    if d == '\\' {
                        if let Some(e) = cs.next() {
                            code.push(e);
                        }
                    } else if d == '"' {
                        break;
                    }
                }
            }
            '/' if cs.peek() == Some(&'/') => {
                for d in cs.by_ref() {
                    if d == '\n' {
                        code.push('\n');
                        break;
                    }
                }
            }
            _ => code.push(c),
        }
    }
    let words: Vec<&str> = code.split_whitespace().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < words.len() {
        if ["ensure", "require", "claim"].contains(&words[i]) {
            let mut s = vec![];
            let mut quoted = false;
            while i < words.len() {
                let w = words[i];
                s.push(w);
                i += 1;
                quoted ^= w.matches('"').count() % 2 == 1;
                if !quoted && w.ends_with(';') {
                    break;
                }
            }
            out.push(s.join(" "));
        } else {
            i += 1;
        }
    }
    out
}

/// The counts of `mitra explain`'s output: its `N explained, N assumed,
/// N contradicted, N unsupported` line.
pub fn tally_of(said: &str) -> Option<Tally> {
    let l = said.lines().rev().find(|l| l.contains(" explained") && l.contains(" unsupported"))?;
    Some(Tally {
        explained: count(l, "explained")?,
        assumed: count(l, "assumed")?,
        contradicted: count(l, "contradicted")?,
        unsupported: count(l, "unsupported")?,
        said: Log(said.to_string()),
    })
}

impl Mitra for ProcMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        let entry = m.entry.display().to_string();
        let r = sh(&m.root, &self.program.display().to_string(), &["check", &entry], None, &[]);
        if !r.ok {
            return Err(Log(format!("mitra check: {}", r.said().trim())));
        }
        if promises(m).is_empty() {
            return Err(Log("mitra check: the model promises nothing: there is nothing to build".into()));
        }
        Ok(m.clone())
    }

    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally {
        let ran = in_scratch("explain", |s| {
            let report = s.join("report.txt");
            let _ = fs::write(&report, &r.said.0);
            let entry = m.entry.display().to_string();
            let report = report.display().to_string();
            let code: Vec<String> = ["src", "tests"]
                .iter()
                .map(|d| t.0.join(d))
                .filter(|d| !t.0.as_os_str().is_empty() && d.is_dir())
                .map(|d| fs::canonicalize(&d).unwrap_or(d).display().to_string())
                .collect();
            let mut args = vec!["explain", &entry, "--report", &report];
            for d in &code {
                args.extend(["--code", d]);
            }
            if m.root.join("evidence.mitra").is_file() {
                args.extend(["--store", "evidence.mitra"]);
            }
            sh(&m.root, &self.program.display().to_string(), &args, None, &[])
        });
        // A model Mitra cannot read explains nothing.
        tally_of(&ran.said()).unwrap_or(Tally { unsupported: 1, said: Log(ran.said()), ..Tally::default() })
    }

    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        let kept = promises(new);
        promises(old).into_iter().filter(|p| !kept.contains(p)).collect()
    }
}

// ---- The build.

/// Cargo: `cargo test` in the code's folder, `MITRA` naming the factory's
/// mitra for the tests that run it.
// mitra: implements Build
pub struct Cargo {
    pub mitra: Option<PathBuf>,
}

/// The tests of `cargo test`'s output: the `test result` lines summed; a
/// build that fails, or exits with no failed test, a failed test.
pub fn tests_of(ok: bool, said: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for l in said.lines().filter(|l| l.starts_with("test result:")) {
        let n = |key| count(l, key).unwrap_or(0);
        run += n("passed") + n("failed");
        failed += n("failed");
    }
    if !ok && failed == 0 {
        failed = 1;
    }
    Tests { run, failed, said: Log(said.to_string()) }
}

impl Build for Cargo {
    fn run(&self, t: &Tree) -> Tests {
        if t.0.as_os_str().is_empty() || !t.0.join("Cargo.toml").is_file() {
            return Tests { run: 0, failed: 1, said: Log("there is no Cargo.toml to build".into()) };
        }
        let mitra = self.mitra.as_ref().map(|m| m.display().to_string());
        let r = sh(&t.0, "cargo", &["test", "--color", "never", "--no-fail-fast", "--", "--show-output"], None, &[("MITRA", mitra.as_deref())]);
        tests_of(r.ok, &r.said())
    }

    fn size(&self, m: &Model, t: &Tree) -> u64 {
        let count = |root: &Path, which: Vec<PathBuf>| -> u64 {
            which
                .iter()
                .map(|r| fs::read_to_string(root.join(r)).unwrap_or_default())
                .map(|s| s.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//")).count() as u64)
                .sum()
        };
        let code = if t.0.as_os_str().is_empty() { 0 } else { count(&t.0, files(&t.0, &|p| p.extension().is_some_and(|e| e == "rs"))) };
        code + count(&m.root, files(&m.root, &|p| p.extension().is_some_and(|e| e == "mitra")))
    }
}

// ---- The harnesses.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Harness {
    Claude,
    Opencode,
    /// Any program: the brief on its input, its answer on its output.
    Command(PathBuf),
}

/// A harness and the model it runs (None: the harness's own); `mitra`,
/// put on the session's PATH.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcCoder {
    pub harness: Harness,
    pub model: Option<String>,
    pub mitra: Option<PathBuf>,
}

/// How a harness is run: program, arguments, the brief on its input or
/// not, and the variables set (Some) or removed (None).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub input: Option<String>,
    pub env: Vec<(String, Option<String>)>,
}

/// opencode's own configuration, which a bare run removes.
pub const OPENCODE_OWN: [&str; 3] = ["OPENCODE_CONFIG", "OPENCODE_CONFIG_DIR", "OPENCODE_CONFIG_CONTENT"];

/// What an answer says: whether `VERDICT: done`, its `FOCUS:` (up to
/// `SUMMARY:`) and its `SUMMARY:` (else its last line).
pub fn answer(text: &str) -> (bool, Focus, Log) {
    let clean = |l: &str| l.trim().trim_matches(|c| c == '*' || c == '`').trim().to_string();
    let done = text.lines().any(|l| clean(l) == "VERDICT: done");
    let after = |key: &str| text.rfind(key).map(|i| text[i + key.len()..].to_string());
    let focus = after("FOCUS:").map(|f| clean(f.split("SUMMARY:").next().unwrap_or(""))).unwrap_or_default();
    let summary = after("SUMMARY:").map(|s| clean(&s)).unwrap_or_else(|| clean(text.trim().lines().last().unwrap_or("")));
    (done, Focus(focus), Log(summary))
}

impl ProcCoder {
    /// The harness's command line, bare: Claude Code with no user
    /// settings, hooks, memory or MCP servers, and no session kept;
    /// opencode with an empty config folder `bare` and none of its
    /// config variables.
    pub fn call(&self, b: &Brief, bare: &Path) -> Call {
        let mut c = self.bare_call(b, bare);
        if let Some(d) = self.mitra.as_ref().and_then(|m| m.parent()) {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let dirs = std::iter::once(d.to_path_buf()).chain(std::env::split_paths(&path));
            let joined = std::env::join_paths(dirs).map(|p| p.to_string_lossy().into_owned()).ok();
            c.env.push(("PATH".into(), joined));
            c.env.push(("MITRA".into(), self.mitra.as_ref().map(|m| m.display().to_string())));
        }
        c
    }

    fn bare_call(&self, b: &Brief, bare: &Path) -> Call {
        let model = |flag: &str| self.model.iter().flat_map(|m| [flag.to_string(), m.clone()]).collect::<Vec<_>>();
        match &self.harness {
            Harness::Command(p) => Call { program: p.display().to_string(), args: vec![], input: Some(b.0.clone()), env: vec![] },
            Harness::Claude => {
                let mut args = strings(&[
                    "-p",
                    "--output-format",
                    "json",
                    "--dangerously-skip-permissions",
                    "--setting-sources",
                    "project",
                    "--strict-mcp-config",
                    "--no-session-persistence",
                ]);
                args.extend(model("--model"));
                Call { program: "claude".into(), args, input: Some(b.0.clone()), env: vec![] }
            }
            Harness::Opencode => {
                let mut args = strings(&["run"]);
                args.extend(model("-m"));
                args.push(b.0.clone());
                let mut env = vec![("XDG_CONFIG_HOME".to_string(), Some(bare.display().to_string()))];
                env.extend(OPENCODE_OWN.iter().map(|k| (k.to_string(), None)));
                Call { program: "opencode".into(), args, input: None, env }
            }
        }
    }

    /// The answer and the tokens told, or what the harness said.
    fn ask(&self, b: &Brief, f: &Folder) -> Result<(String, u64), String> {
        let r = in_scratch("bare", |bare| {
            let c = self.call(b, bare);
            let args: Vec<&str> = c.args.iter().map(String::as_str).collect();
            let env: Vec<(&str, Option<&str>)> = c.env.iter().map(|(k, v)| (k.as_str(), v.as_deref())).collect();
            sh(&f.root, &c.program, &args, c.input.as_deref(), &env)
        });
        if self.harness != Harness::Claude {
            return if r.ok { Ok((r.out, 0)) } else { Err(r.said()) };
        }
        let v: serde_json::Value = serde_json::from_str(r.out.trim()).map_err(|_| r.said())?;
        if !r.ok || v["is_error"].as_bool() == Some(true) {
            return Err(r.said());
        }
        let u = &v["usage"];
        let tokens = ["input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
            .iter()
            .map(|k| u[k].as_u64().unwrap_or(0))
            .sum();
        Ok((v["result"].as_str().unwrap_or("").to_string(), tokens))
    }
}

impl Coder for ProcCoder {
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault> {
        let t0 = Instant::now();
        let r = self.ask(b, f);
        let seconds = t0.elapsed().as_secs();
        match r {
            Err(said) => Err(Fault { said: Log(format!("harness {:?}: {}", self.harness, said.trim())), spent: Spent { tokens: 0, seconds } }),
            Ok((text, tokens)) => {
                let (done, focus, summary) = answer(&text);
                Ok(Session { model: f.model(), tree: f.tree(), done, focus, summary, spent: Spent { tokens, seconds } })
            }
        }
    }
}

// ---- The machine.

/// The machine: git, mitra and cargo checked, each harness asked to run a
/// shell command; then kept awake until it is dropped, at the run's end.
// mitra: implements Machine
pub struct ProcMachine {
    pub mitra: PathBuf,
    /// What keeps the machine awake, tried in order: the first that starts
    /// runs until the run ends.
    pub keep: Vec<Vec<String>>,
    awake: Mutex<Option<Child>>,
}

/// Linux's `systemd-inhibit`, else macOS's `caffeinate`.
pub fn keep_awake() -> Vec<Vec<String>> {
    let l: [&[&str]; 2] = [
        &["systemd-inhibit", "--what=idle:sleep", "--who=mitra-factory", "--why=a run", "sleep", "infinity"],
        &["caffeinate", "-i"],
    ];
    l.iter().map(|l| strings(l)).collect()
}

impl ProcMachine {
    pub fn new(mitra: PathBuf) -> Self {
        ProcMachine { mitra, keep: keep_awake(), awake: Mutex::new(None) }
    }

    /// The process keeping the machine awake, if one is.
    pub fn awake(&self) -> Option<u32> {
        self.awake.lock().ok()?.as_ref().map(Child::id)
    }

    fn ready(&self, f: &Folder, cs: &[&dyn Coder], s: &Path) -> Result<(), Log> {
        let e = |what: String| Log(format!("machine: {what}"));
        let r = sh(s, "git", &["--version"], None, &[]);
        if !r.ok {
            return Err(e(format!("no git: {}", r.said().trim())));
        }
        if Command::new(&self.mitra).stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
            return Err(e(format!("no mitra at {}", self.mitra.display())));
        }
        let krate = s.join("crate");
        let write = |p: &str, text: &str| -> Result<(), Log> {
            let p = krate.join(p);
            fs::create_dir_all(p.parent().unwrap_or(&krate)).and_then(|_| fs::write(&p, text)).map_err(|x| e(x.to_string()))
        };
        write("Cargo.toml", "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")?;
        write("src/lib.rs", "")?;
        write("tests/one.rs", "#[test]\nfn one() {}\n")?;
        let r = sh(&krate, "cargo", &["test", "--color", "never"], None, &[]);
        let t = tests_of(r.ok, &r.said());
        if t.run != 1 || t.failed != 0 {
            return Err(e(format!("cargo does not test a crate of one test: {}", r.said().trim())));
        }
        for (i, c) in cs.iter().enumerate() {
            let own = Folder { root: s.join(format!("harness{i}")), entry: f.entry.clone() };
            fs::create_dir_all(&own.root).map_err(|x| e(x.to_string()))?;
            let b = Brief("Run this shell command in your folder, then answer `SUMMARY: probed`: echo probed > probe.txt".into());
            if let Err(x) = c.work(&b, &own) {
                return Err(e(format!("harness {i} fails: {}", x.said.0)));
            }
            if !own.root.join("probe.txt").is_file() {
                return Err(e(format!("harness {i} runs no shell command")));
            }
        }
        Ok(())
    }
}

impl Drop for ProcMachine {
    fn drop(&mut self) {
        if let Some(mut c) = self.awake.lock().ok().and_then(|mut a| a.take()) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Machine for ProcMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        in_scratch("probe", |s| self.ready(f, cs, s))?;
        let keep = self.keep.iter().find_map(|l| {
            Command::new(&l[0]).args(&l[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
        });
        if let (Some(c), Ok(mut a)) = (keep, self.awake.lock()) {
            *a = Some(c);
        }
        Ok(f.clone())
    }
}
