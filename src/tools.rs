//! The real tools behind world.mitra's environments: git, `mitra`,
//! `cargo` and the coding harnesses, each run as a process.

use crate::model::*;
use crate::world::{Build, Coder, Git, Machine, Mitra};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

/// A program's exit, and what it said on its outputs.
pub struct Ran {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

impl Ran {
    pub fn said(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

/// Runs `program args` in `dir`, `input` on its standard input.
pub fn sh(dir: &Path, program: &str, args: &[&str], input: Option<&str>) -> Ran {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => return Ran { ok: false, out: String::new(), err: format!("{program}: {e}\n") },
    };
    run_child(child, input)
}

fn run_child(mut child: Child, input: Option<&str>) -> Ran {
    if let (Some(i), Some(mut stdin)) = (input, child.stdin.take()) {
        let i = i.to_string();
        // Written beside the wait, so that a large brief cannot block.
        std::thread::spawn(move || {
            let _ = stdin.write_all(i.as_bytes());
        });
    }
    match child.wait_with_output() {
        Ok(o) => Ran {
            ok: o.status.success(),
            out: String::from_utf8_lossy(&o.stdout).into_owned(),
            err: String::from_utf8_lossy(&o.stderr).into_owned(),
        },
        Err(e) => Ran { ok: false, out: String::new(), err: format!("{e}\n") },
    }
}

/// A fresh path in the temporary folder, unique in this process.
pub fn scratch(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("mitra-factory-{name}-{}-{n}", std::process::id()))
}

/// The folder that holds a model: the nearest one above its entry with a
/// `mitra.toml`, else the entry's own folder.
pub fn model_root(m: &Model) -> PathBuf {
    let entry = Path::new(m.as_str());
    let mut d = entry.parent();
    while let Some(p) = d {
        if p.join("mitra.toml").is_file() {
            return p.to_path_buf();
        }
        d = p.parent();
    }
    entry.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Files under `root` (relative paths, sorted) that `keep` keeps, `.git`
/// and `target` aside.
pub fn files(root: &Path, keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    fn walk(root: &Path, d: &Path, keep: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name();
            if p.is_dir() {
                if name != ".git" && name != "target" {
                    walk(root, &p, keep, out);
                }
            } else if let Ok(rel) = p.strip_prefix(root) {
                if keep(rel) {
                    out.push(rel.to_path_buf());
                }
            }
        }
    }
    let mut out = vec![];
    walk(root, root, keep, &mut out);
    out.sort();
    out
}

/// A model's files: its `.mitra` files and `mitra.toml`.
pub fn is_model_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "mitra") || p.file_name().is_some_and(|n| n == "mitra.toml")
}

fn is_build_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "rs") || matches!(p.to_str(), Some("Cargo.toml" | "Cargo.lock"))
}

// ---- Git.

/// Git, on the work folder, a clone of `repository`.
pub struct ProcGit {
    pub repository: PathBuf,
}

const AUTHOR: [&str; 4] = ["-c", "user.name=mitra-factory", "-c", "user.email=factory@localhost"];

fn git(dir: &Path, args: &[&str]) -> Result<String, Log> {
    let r = sh(dir, "git", args, None);
    if r.ok { Ok(r.out.trim().to_string()) } else { Err(Log(format!("git {}: {}", args.join(" "), r.said().trim()))) }
}

fn commit_all(dir: &Path, message: &str, allow_empty: bool) -> Result<(), Log> {
    git(dir, &["add", "-A"])?;
    let mut args: Vec<&str> = AUTHOR.to_vec();
    args.extend(["commit", "-q", "-m", message]);
    if allow_empty {
        args.push("--allow-empty");
    }
    git(dir, &args).map(|_| ())
}

impl Git for ProcGit {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log> {
        if f.path.exists() && fs::read_dir(&f.path).map(|mut d| d.next().is_some()).unwrap_or(true) {
            return Err(Log(format!("git: the work folder {} is not empty", f.path.display())));
        }
        let parent = f.path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|e| Log(format!("git: {e}")))?;
        let (repo, dest) = (self.repository.display().to_string(), f.path.display().to_string());
        git(parent, &["clone", "-q", &repo, &dest])?;
        git(&f.path, &["checkout", "-q", "--detach", q.at.as_str()])?;
        let exclude = f.path.join(".git/info/exclude");
        let mut ex = fs::read_to_string(&exclude).unwrap_or_default();
        ex.push_str("\ntarget/\n");
        fs::write(&exclude, ex).map_err(|e| Log(format!("git: {e}")))?;
        // The build from scratch, the requested model in place of the old.
        for p in files(&f.path, &|p| is_build_file(p) || is_model_file(p)) {
            fs::remove_file(f.path.join(p)).map_err(|e| Log(format!("git: {e}")))?;
        }
        let root = model_root(&q.model);
        for p in files(&root, &is_model_file) {
            let to = f.path.join(&p);
            if let Some(d) = to.parent() {
                fs::create_dir_all(d).map_err(|e| Log(format!("git: {e}")))?;
            }
            fs::copy(root.join(&p), &to).map_err(|e| Log(format!("git: {e}")))?;
        }
        commit_all(&f.path, "factory: the request", true)?;
        git(&f.path, &["rev-parse", "HEAD"]).map(Revision)
    }

    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        git(&f.path, &["add", "-A"])?;
        if git(&f.path, &["status", "--porcelain"])?.is_empty() {
            return Ok(tip.clone());
        }
        commit_all(&f.path, &format!("factory: {}: {}", format!("{k:?}").to_lowercase(), summary.0), false)?;
        git(&f.path, &["rev-parse", "HEAD"]).map(Revision)
    }

    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff {
        match git(&f.path, &["diff", from.as_str(), to.as_str()]) {
            Ok(d) => Diff(d),
            Err(l) => Diff(l.0),
        }
    }

    fn diff(&self, old: &Model, new: &Model) -> Diff {
        let (a, b) = (model_root(old), model_root(new));
        let mut names = files(&a, &is_model_file);
        names.extend(files(&b, &is_model_file));
        names.sort();
        names.dedup();
        let mut d = String::new();
        for n in names {
            let side = |r: &Path| {
                let p = r.join(&n);
                if p.is_file() { p.display().to_string() } else { "/dev/null".into() }
            };
            let r = sh(Path::new("/"), "git", &["diff", "--no-index", "--", &side(&a), &side(&b)], None);
            d.push_str(&r.out);
        }
        Diff(d)
    }

    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        git(&f.path, &["merge-base", "--is-ancestor", from.as_str(), tip.as_str()])?;
        git(&f.path, &["push", "-q", "origin", &format!("{}:refs/heads/{}", tip.0, to.0)])?;
        Ok(Branch { name: to.0.clone(), from: from.clone(), tip: tip.clone() })
    }
}

// ---- Mitra.

/// The `mitra` program; the store is `evidence.mitra` beside the model's
/// `mitra.toml`.
pub struct ProcMitra {
    pub program: PathBuf,
}

/// The promises a model states, as written: each `ensure`, `require` and
/// `claim`, whitespace collapsed, after the subject it is in.
pub fn promises(m: &Model) -> Vec<Promise> {
    let root = model_root(m);
    let mut out = vec![];
    for p in files(&root, &|p| p.extension().is_some_and(|e| e == "mitra")) {
        let text = fs::read_to_string(root.join(&p)).unwrap_or_default();
        let code: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        let mut subject = String::new();
        for stmt in code.split_inclusive([';', '{', '}']) {
            let words: Vec<&str> = stmt.split_whitespace().collect();
            let Some(i) = words.iter().position(|w| matches!(*w, "ensure" | "require" | "claim" | "subject" | "environment")) else { continue };
            match words[i] {
                "subject" | "environment" => {
                    let name = words[i + 1..].iter().find(|w| !matches!(**w, "record" | "enum"));
                    if let Some(n) = name {
                        subject = n.trim_end_matches('{').to_string();
                    }
                }
                _ if stmt.ends_with(';') => out.push(Promise(format!("{subject}: {}", words[i..].join(" ")))),
                _ => {}
            }
        }
    }
    out
}

/// The counts of `mitra explain`'s last line; None if it has none.
pub fn tally_of(said: &str) -> Option<Tally> {
    let line = said.lines().rev().find(|l| l.starts_with("explain:"))?;
    let count = |word: &str| -> Option<u64> {
        let i = line.find(&format!(" {word}"))?;
        line[..i].rsplit([' ', ',']).next()?.parse().ok()
    };
    Some(Tally {
        explained: count("explained")?,
        assumed: count("assumed")?,
        contradicted: count("contradicted")?,
        unsupported: count("unsupported")?,
        said: Log(said.to_string()),
    })
}

impl Mitra for ProcMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        let r = sh(Path::new("."), &self.program.display().to_string(), &["check", m.as_str()], None);
        if !r.ok {
            return Err(Log(format!("mitra check: {}", r.said().trim())));
        }
        if promises(m).is_empty() {
            return Err(Log("mitra check: the model promises nothing: there is nothing to build".into()));
        }
        Ok(m.clone())
    }

    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally {
        let tree = Path::new(t.as_str());
        let report = scratch("tests");
        let _ = fs::write(&report, &r.said.0);
        let mut args = vec!["explain".to_string(), m.0.clone()];
        for d in ["src", "tests"] {
            if !t.0.is_empty() && tree.join(d).is_dir() {
                args.extend(["--code".into(), tree.join(d).display().to_string()]);
            }
        }
        args.extend(["--report".into(), report.display().to_string()]);
        let store = model_root(m).join("evidence.mitra");
        if store.is_file() {
            args.extend(["--store".into(), store.display().to_string()]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = sh(&model_root(m), &self.program.display().to_string(), &args, None);
        let _ = fs::remove_file(&report);
        // A model Mitra cannot read explains nothing: one thing unsupported.
        tally_of(&ran.said()).unwrap_or(Tally { unsupported: 1, said: Log(ran.said()), ..Tally::default() })
    }

    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        let now = promises(new);
        promises(old).into_iter().filter(|p| !now.contains(p)).collect()
    }
}

// ---- The build.

/// `cargo test`, run by the factory in the tree's folder.
pub struct ProcBuild;

/// The tests `cargo test` ran and failed; a build that fails is a failed test.
pub fn tests_of(ok: bool, said: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for l in said.lines().filter(|l| l.starts_with("test result:")) {
        let count = |word: &str| -> u64 {
            l.find(&format!(" {word}")).and_then(|i| l[..i].rsplit(' ').next()?.parse().ok()).unwrap_or(0)
        };
        run += count("passed") + count("failed");
        failed += count("failed");
    }
    if !ok && failed == 0 {
        failed = 1;
    }
    Tests { run, failed, said: Log(said.to_string()) }
}

impl Build for ProcBuild {
    fn run(&self, t: &Tree) -> Tests {
        let dir = Path::new(t.as_str());
        if t.0.is_empty() || !dir.join("Cargo.toml").is_file() {
            return Tests { run: 0, failed: 1, said: Log("no crate".into()) };
        }
        let r = sh(dir, "cargo", &["test", "--color", "never"], None);
        tests_of(r.ok, &r.said())
    }

    fn size(&self, m: &Model, t: &Tree) -> u64 {
        let lines = |root: &Path, keep: &dyn Fn(&Path) -> bool| -> u64 {
            files(root, keep)
                .iter()
                .map(|p| {
                    let text = fs::read_to_string(root.join(p)).unwrap_or_default();
                    text.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//")).count() as u64
                })
                .sum()
        };
        let code = if t.0.is_empty() { 0 } else { lines(Path::new(t.as_str()), &|p| p.extension().is_some_and(|e| e == "rs")) };
        code + lines(&model_root(m), &|p| p.extension().is_some_and(|e| e == "mitra"))
    }
}

// ---- The harnesses.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Harness {
    /// Claude Code, `claude -p`, bare of the user's settings.
    Claude,
    /// `opencode run`.
    Opencode,
    /// Any program: the brief on its input, its answer on its output.
    Command(PathBuf),
}

/// A harness and the model it runs (None: the harness's own).
// mitra: implements Coder
#[derive(Clone, Debug)]
pub struct ProcCoder {
    pub harness: Harness,
    pub model: Option<String>,
}

/// What an answer says: `VERDICT: done`, `FOCUS:` up to `SUMMARY:` or
/// the end, and `SUMMARY:` (else the answer's last line).
pub fn answer(text: &str) -> (bool, Focus, Log) {
    let done = text.lines().any(|l| l.trim().trim_matches('*').trim() == "VERDICT: done");
    let after = |key: &str| text.rfind(key).map(|i| text[i + key.len()..].to_string());
    let focus = after("FOCUS:").map(|f| f.split("SUMMARY:").next().unwrap_or("").trim().to_string()).unwrap_or_default();
    let summary = after("SUMMARY:")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| text.trim().lines().last().unwrap_or("").to_string());
    (done, Focus(focus), Log(summary))
}

/// How a harness is run: its program and arguments, the brief on its
/// input or not, and its environment: each variable set, or removed (None).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub input: Option<String>,
    pub env: Vec<(String, Option<String>)>,
}

impl Call {
    /// Runs the call in `dir`.
    pub fn run(&self, dir: &Path) -> Ran {
        let mut c = Command::new(&self.program);
        c.args(&self.args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
        c.stdin(if self.input.is_some() { Stdio::piped() } else { Stdio::null() });
        for (k, v) in &self.env {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        match c.spawn() {
            Ok(ch) => run_child(ch, self.input.as_deref()),
            Err(e) => Ran { ok: false, out: String::new(), err: format!("{}: {e}\n", self.program) },
        }
    }
}

/// opencode's own settings, which a bare run hides: its config folder is
/// an empty one (`XDG_CONFIG_HOME`), these variables removed.
pub const OPENCODE_OWN: [&str; 3] = ["OPENCODE_CONFIG", "OPENCODE_CONFIG_DIR", "OPENCODE_CONFIG_CONTENT"];

impl ProcCoder {
    /// The harness's command line, bare: Claude Code with the project's
    /// settings only (no user settings, hooks or memory), no MCP servers
    /// but those given (none), no session kept; opencode with an empty
    /// config folder (`bare`) and none of its config variables.
    pub fn call(&self, b: &Brief, bare: &Path) -> Call {
        let own = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        match &self.harness {
            Harness::Command(p) => Call { program: p.display().to_string(), args: vec![], input: Some(b.0.clone()), env: vec![] },
            Harness::Claude => {
                let mut args = own(&[
                    "-p", "--output-format", "json", "--dangerously-skip-permissions", "--setting-sources", "project",
                    "--strict-mcp-config", "--no-session-persistence",
                ]);
                if let Some(m) = &self.model {
                    args.extend(["--model".to_string(), m.clone()]);
                }
                Call { program: "claude".into(), args, input: Some(b.0.clone()), env: vec![] }
            }
            Harness::Opencode => {
                let mut args = own(&["run"]);
                if let Some(m) = &self.model {
                    args.extend(["-m".to_string(), m.clone()]);
                }
                args.push(b.0.clone());
                let mut env = vec![("XDG_CONFIG_HOME".to_string(), Some(bare.display().to_string()))];
                env.extend(OPENCODE_OWN.iter().map(|k| (k.to_string(), None)));
                Call { program: "opencode".into(), args, input: None, env }
            }
        }
    }

    /// The harness's answer and the tokens it told.
    fn ask(&self, b: &Brief, f: &Folder) -> Result<(String, u64), String> {
        let bare = scratch("bare");
        let _ = fs::create_dir_all(&bare);
        let r = self.call(b, &bare).run(&f.path);
        let _ = fs::remove_dir_all(&bare);
        match &self.harness {
            Harness::Command(_) | Harness::Opencode => {
                if r.ok { Ok((r.out, 0)) } else { Err(r.said()) }
            }
            Harness::Claude => {
                let v: serde_json::Value = serde_json::from_str(r.out.trim()).map_err(|_| r.said())?;
                let u = &v["usage"];
                let tokens = ["input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
                    .iter()
                    .map(|k| u[k].as_u64().unwrap_or(0))
                    .sum();
                if !r.ok || v["is_error"].as_bool() == Some(true) {
                    return Err(r.said());
                }
                Ok((v["result"].as_str().unwrap_or("").to_string(), tokens))
            }
        }
    }
}

impl Coder for ProcCoder {
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault> {
        let t0 = Instant::now();
        let r = self.ask(b, f);
        let seconds = t0.elapsed().as_secs();
        match r {
            Err(said) => Err(Fault {
                said: Log(format!("harness {:?}: {}", self.harness, said.trim())),
                spent: Spent { tokens: 0, seconds },
            }),
            Ok((text, tokens)) => {
                let (done, focus, summary) = answer(&text);
                Ok(Session { model: f.model(), tree: Tree(f.path.display().to_string()), done, focus, summary, spent: Spent { tokens, seconds } })
            }
        }
    }
}

// ---- The machine.

/// The machine: `git`, `mitra` and `cargo` checked, each harness asked to
/// run a shell command, the machine then kept awake while it lives.
pub struct ProcMachine {
    pub mitra: PathBuf,
    /// What keeps the machine awake, tried in order: the first that starts
    /// runs until the run ends.
    pub keep: Vec<Vec<String>>,
    awake: Mutex<Option<Child>>,
}

/// Linux's `systemd-inhibit`, else macOS's `caffeinate`.
pub fn keep_awake() -> Vec<Vec<String>> {
    [
        &["systemd-inhibit", "--what=idle:sleep", "--who=mitra-factory", "--why=a run", "sleep", "infinity"][..],
        &["caffeinate", "-i"][..],
    ]
    .iter()
    .map(|l| l.iter().map(|a| a.to_string()).collect())
    .collect()
}

impl ProcMachine {
    pub fn new(mitra: PathBuf) -> Self {
        ProcMachine { mitra, keep: keep_awake(), awake: Mutex::new(None) }
    }

    /// The process keeping the machine awake, if one is.
    pub fn awake(&self) -> Option<u32> {
        self.awake.lock().ok()?.as_ref().map(Child::id)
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

const ONE_TEST: &str = "#[test]\nfn one() {}\n";

impl Machine for ProcMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        let scratch = scratch("probe");
        let _ = fs::remove_dir_all(&scratch);
        let result = (|| {
            let fail = |what: &str, r: Ran| Err(Log(format!("machine: {what}: {}", r.said().trim())));
            let r = sh(Path::new("."), "git", &["--version"], None);
            if !r.ok {
                return fail("no git", r);
            }
            if !self.mitra.is_file() {
                return Err(Log(format!("machine: no mitra at {}", self.mitra.display())));
            }
            let krate = scratch.join("crate");
            fs::create_dir_all(krate.join("tests")).map_err(|e| Log(format!("machine: {e}")))?;
            fs::write(krate.join("Cargo.toml"), "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
                .and_then(|_| fs::create_dir_all(krate.join("src")))
                .and_then(|_| fs::write(krate.join("src/lib.rs"), ""))
                .and_then(|_| fs::write(krate.join("tests/one.rs"), ONE_TEST))
                .map_err(|e| Log(format!("machine: {e}")))?;
            let r = sh(&krate, "cargo", &["test", "--color", "never"], None);
            let t = tests_of(r.ok, &r.said());
            if t.run != 1 || t.failed != 0 {
                return fail("the build does not test a crate of one test", r);
            }
            for (i, c) in cs.iter().enumerate() {
                let own = Folder { path: scratch.join(format!("harness{i}")), entry: f.entry.clone() };
                fs::create_dir_all(&own.path).map_err(|e| Log(format!("machine: {e}")))?;
                let b = Brief("Run this shell command in your folder, then answer `SUMMARY: probed`: echo probed > probe.txt".into());
                if let Err(e) = c.work(&b, &own) {
                    return Err(Log(format!("machine: harness {i} fails: {}", e.said.0)));
                }
                if !own.path.join("probe.txt").is_file() {
                    return Err(Log(format!("machine: harness {i} runs no shell command")));
                }
            }
            Ok(f.clone())
        })();
        let _ = fs::remove_dir_all(&scratch);
        if result.is_ok() {
            // Kept awake until the run ends, where the machine says how.
            let keep = self.keep.iter().find_map(|l| {
                Command::new(&l[0]).args(&l[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
            });
            if let (Some(c), Ok(mut a)) = (keep, self.awake.lock()) {
                *a = Some(c);
            }
        }
        result
    }
}
