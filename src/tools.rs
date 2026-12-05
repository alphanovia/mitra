//! The real tools: git, mitra, cargo, the coding harnesses and the machine.

use crate::model::*;
use crate::world::{self, Build, Coder, Git, Machine, Mitra};
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

/// What a program did: whether it exited well, and what it printed.
pub struct Out {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

impl Out {
    pub fn both(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

/// Runs `program` in `dir`, `input` on its input.
pub fn run(dir: &Path, program: &str, args: &[&str], input: Option<&str>, envs: &[(&str, &str)]) -> Out {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    for (k, v) in envs {
        c.env(k, v);
    }
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => return Out { ok: false, out: String::new(), err: format!("cannot run `{program}`: {e}\n") },
    };
    if let (Some(text), Some(mut i)) = (input, child.stdin.take()) {
        let text = text.to_string();
        std::thread::spawn(move || {
            let _ = i.write_all(text.as_bytes());
        });
    }
    match child.wait_with_output() {
        Ok(o) => Out {
            ok: o.status.success(),
            out: String::from_utf8_lossy(&o.stdout).into_owned(),
            err: String::from_utf8_lossy(&o.stderr).into_owned(),
        },
        Err(e) => Out { ok: false, out: String::new(), err: format!("`{program}` failed: {e}\n") },
    }
}

/// A fresh folder under the system's temporary one.
pub fn scratch(what: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let p = std::env::temp_dir().join(format!("mitra-factory-{}-{what}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&p);
    let _ = std::fs::create_dir_all(&p);
    p
}

/// The last `n` lines of a text.
fn tail(text: &str, n: usize) -> String {
    let ls: Vec<&str> = text.lines().collect();
    ls[ls.len().saturating_sub(n)..].join("\n")
}

// ---- Git.

/// Git on the repository the run clones and pushes its branch to.
pub struct RealGit {
    pub repository: String,
}

impl RealGit {
    fn git(&self, f: &Folder, args: &[&str]) -> Result<String, Log> {
        let mut all = vec!["-c", "user.name=mitra-factory", "-c", "user.email=factory@localhost", "-c", "commit.gpgsign=false"];
        all.extend_from_slice(args);
        let o = run(&f.path, "git", &all, None, &[]);
        if o.ok {
            Ok(o.out.trim().to_string())
        } else {
            Err(Log::of(format!("git {}: {}", args.join(" "), o.both().trim())))
        }
    }
}

/// The build's sources: Cargo's files and every Rust file.
fn is_build_source(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    name.ends_with(".rs") || base == "Cargo.toml" || base == "Cargo.lock"
}

fn clear(root: &Path, dir: &Path, drop: &dyn Fn(&str) -> bool) {
    let Ok(es) = std::fs::read_dir(dir) else { return };
    for e in es.flatten() {
        let p = e.path();
        if e.file_name() == ".git" {
            continue;
        }
        if p.is_dir() {
            clear(root, &p, drop);
            let _ = std::fs::remove_dir(&p); // only when empty
        } else if drop(&p.strip_prefix(root).unwrap_or(&p).to_string_lossy()) {
            let _ = std::fs::remove_file(&p);
        }
    }
}

impl Git for RealGit {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log> {
        if f.path.exists() && std::fs::read_dir(&f.path).map(|mut d| d.next().is_some()).unwrap_or(true) {
            return Err(Log::of(format!("the work folder {} is not empty", f.path.display())));
        }
        let parent = f.path.parent().unwrap_or(Path::new("."));
        let _ = std::fs::create_dir_all(parent);
        let o = run(parent, "git", &["clone", "-q", &self.repository, &f.path.to_string_lossy()], None, &[]);
        if !o.ok {
            return Err(Log::of(format!("git clone {}: {}", self.repository, o.both().trim())));
        }
        self.git(f, &["checkout", "-q", "--detach", &q.at.hash])?;
        let _ = std::fs::write(f.path.join(".git/info/exclude"), "target/\n");
        clear(&f.path, &f.path, &|n| is_build_source(n) || world::is_model_file(n));
        for (name, text) in &q.model.files {
            let p = f.path.join(name);
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            std::fs::write(&p, text).map_err(|e| Log::of(format!("cannot write {name}: {e}")))?;
        }
        self.git(f, &["add", "-A"])?;
        self.git(f, &["commit", "-q", "--allow-empty", "-m", "factory: the request"])?;
        Ok(Revision { hash: self.git(f, &["rev-parse", "HEAD"])? })
    }

    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        self.git(f, &["add", "-A"])?;
        if self.git(f, &["status", "--porcelain"])?.is_empty() {
            return Ok(tip.clone());
        }
        let message = format!("factory: {k}: {}", summary.lines.join(" "));
        self.git(f, &["commit", "-q", "-m", &message])?;
        Ok(Revision { hash: self.git(f, &["rev-parse", "HEAD"])? })
    }

    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff {
        Diff { text: self.git(f, &["diff", &from.hash, &to.hash]).unwrap_or_default() }
    }

    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let from = Revision { hash: self.git(f, &["rev-parse", &format!("{}^{{commit}}", from.hash)])? };
        self.git(f, &["push", "-q", "origin", &format!("{}:refs/heads/{}", tip.hash, to.name)])?;
        Ok(Branch { name: to.name.clone(), from, tip: tip.clone() })
    }
}

// ---- Mitra.

/// The `mitra` program, run on the work folder.
pub struct RealMitra {
    pub program: String,
    pub folder: Folder,
}

/// Mitra's summary line: `explain: N propositions, E explained, A assumed
/// (...), C contradicted, U unsupported; ...`.
pub fn read_tally(out: &str) -> Option<Tally> {
    let l = out.lines().rev().find(|l| l.starts_with("explain:"))?;
    let num = |word: &str| -> Option<i64> {
        let i = l.find(&format!(" {word}"))?;
        l[..i].rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    };
    let said = out
        .lines()
        .filter(|l| ["unsupported", "contradicted", "assumed", "ask[", "finding[", " -->", "  = help"].iter().any(|w| l.starts_with(w)))
        .map(String::from)
        .collect();
    Some(Tally {
        explained: num("explained")?,
        assumed: num("assumed")?,
        contradicted: num("contradicted")?,
        unsupported: num("unsupported")?,
        said: Log { lines: said },
    })
}

impl Mitra for RealMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        let dir = scratch("check");
        for (name, text) in &m.files {
            let p = dir.join(name);
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&dir));
            let _ = std::fs::write(p, text);
        }
        let o = run(&dir, &self.program, &["check", &m.entry], None, &[]);
        let _ = std::fs::remove_dir_all(&dir);
        if !o.ok {
            Err(Log::of(o.both()))
        } else if world::promises(m).is_empty() {
            Err(Log::of("the model promises nothing: no ensure, require or claim, nothing to build"))
        } else {
            Ok(m.clone())
        }
    }

    fn explain(&self, m: &Model, _t: &Tree, r: &Tests) -> Tally {
        let dir = scratch("explain");
        let report = dir.join("report.txt");
        let _ = std::fs::write(&report, r.said.text());
        let mut args: Vec<String> = vec!["explain".into(), m.entry.clone()];
        for d in ["src", "tests"] {
            if self.folder.path.join(d).is_dir() {
                args.extend(["--code".into(), d.into()]);
            }
        }
        args.extend(["--report".into(), report.to_string_lossy().into_owned()]);
        if m.files.contains_key("evidence.mitra") {
            args.extend(["--store".into(), "evidence.mitra".into()]);
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = run(&self.folder.path, &self.program, &refs, None, &[]);
        let _ = std::fs::remove_dir_all(&dir);
        read_tally(&o.out).unwrap_or_else(|| Tally {
            unsupported: 1,
            said: Log::of(format!("mitra explain gave no verdict:\n{}", tail(&o.both(), 30))),
            ..Tally::default()
        })
    }
}

// ---- The build.

/// `cargo test` in the work folder.
pub struct Cargo {
    pub program: String,
    pub folder: Folder,
}

/// The tests a `cargo test` output counts: each `test result:` line's
/// passed and failed; a run that failed with no failed test is one.
pub fn read_tests(ok: bool, out: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for l in out.lines().filter(|l| l.starts_with("test result:")) {
        let num = |word: &str| -> i64 {
            l.find(&format!(" {word}"))
                .and_then(|i| l[..i].rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
                .unwrap_or(0)
        };
        run += num("passed") + num("failed");
        failed += num("failed");
    }
    if !ok && failed == 0 {
        failed = 1;
    }
    Tests { run, failed, said: Log::of(out) }
}

impl Build for Cargo {
    fn run(&self, _t: &Tree) -> Tests {
        if !self.folder.path.join("Cargo.toml").exists() {
            return Tests { run: 0, failed: 1, said: Log::of("there is no Cargo.toml to build") };
        }
        let o = run(&self.folder.path, &self.program, &["test", "--no-fail-fast", "--", "--show-output"], None, &[]);
        read_tests(o.ok, &format!("{}\n{}", o.err, o.out))
    }
}

// ---- The coding harnesses.

/// Which harness: Claude Code, opencode, or any program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Claude,
    Opencode,
    Command,
}

/// A coding harness, run bare in the folder.
pub struct Harness {
    pub kind: Kind,
    /// The program: `claude`, `opencode`, or the command's path.
    pub program: String,
    /// The model it runs; by default, the harness's own.
    pub model: Option<String>,
}

/// From an agent's answer: whether it says done, its focus, its summary.
pub fn answer(text: &str) -> (bool, Focus, Log) {
    let mut done = false;
    let mut focus = vec![];
    let mut summary = vec![];
    let mut at: Option<&str> = None;
    for l in text.lines() {
        let t = l.trim().trim_start_matches(['*', '#', ' ']);
        if let Some(v) = t.strip_prefix("VERDICT:") {
            done = v.trim().trim_matches('*').trim().eq_ignore_ascii_case("done");
            at = None;
        } else if let Some(v) = t.strip_prefix("FOCUS:") {
            focus = vec![v.trim().to_string()];
            at = Some("focus");
        } else if let Some(v) = t.strip_prefix("SUMMARY:") {
            summary = vec![v.trim().to_string()];
            at = Some("summary");
        } else if at == Some("focus") {
            focus.push(l.to_string());
        } else if at == Some("summary") && !l.trim().is_empty() {
            summary.push(l.trim().to_string());
        }
    }
    let focus = focus.join("\n").trim().to_string();
    if summary.is_empty() {
        summary = text.lines().rev().find(|l| !l.trim().is_empty()).map(|l| vec![l.trim().to_string()]).unwrap_or_default();
    }
    (done, Focus { text: focus }, Log { lines: vec![summary.join(" ")] })
}

impl Harness {
    /// The program, its arguments and environment: bare, with none of the
    /// user's own settings, memory, hooks or tools; the brief on its input.
    pub fn command_line(&self) -> (String, Vec<String>, Vec<(String, String)>) {
        let mut args: Vec<String> = match self.kind {
            Kind::Claude => [
                "-p",
                "--output-format",
                "json",
                "--dangerously-skip-permissions",
                "--setting-sources",
                "project",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
            ]
            .map(String::from)
            .to_vec(),
            Kind::Opencode => vec!["run".into()],
            Kind::Command => vec![],
        };
        if let (Some(m), false) = (&self.model, self.kind == Kind::Command) {
            args.extend(["--model".into(), m.clone()]);
        }
        let envs = match self.kind {
            Kind::Claude => vec![("CLAUDE_CODE_DISABLE_AUTO_MEMORY".into(), "1".into())],
            Kind::Opencode => vec![("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into()), ("OPENCODE_CONFIG_CONTENT".into(), "{}".into())],
            Kind::Command => vec![],
        };
        (self.program.clone(), args, envs)
    }
}

/// Claude's JSON answer: its text, and the tokens it used.
fn claude_answer(out: &str) -> (String, i64) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(out.trim()) else { return (out.to_string(), 0) };
    let u = &v["usage"];
    let tokens = ["input_tokens", "output_tokens", "cache_creation_input_tokens"].iter().map(|k| u[k].as_i64().unwrap_or(0)).sum();
    (v["result"].as_str().unwrap_or_default().to_string(), tokens)
}

impl Coder for Harness {
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault> {
        let start = Instant::now();
        let (program, args, envs) = self.command_line();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let envs: Vec<(&str, &str)> = envs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let o = run(&f.path, &program, &args, Some(&b.text), &envs);
        let seconds = start.elapsed().as_secs() as i64;
        let (text, tokens) = if self.kind == Kind::Claude { claude_answer(&o.out) } else { (o.out.clone(), 0) };
        let spent = Spent { tokens, seconds };
        if !o.ok {
            return Err(Fault { said: Log::of(format!("{program} failed: {}", tail(&o.both(), 20))), spent });
        }
        let (done, focus, summary) = answer(&text);
        let (model, tree) = world::read_folder(f);
        Ok(Session { model, tree, done, focus, summary, spent })
    }
}

// ---- The machine.

/// The machine the sessions run on.
pub struct RealMachine {
    pub cargo: String,
    pub mitra: String,
    /// What keeps the machine awake while it runs; none where no such
    /// program is found.
    pub awake: Option<Vec<String>>,
    pub held: RefCell<Option<Child>>,
}

impl RealMachine {
    pub fn new(cargo: &str, mitra: &str) -> RealMachine {
        let has = |p: &str| run(Path::new("."), "sh", &["-c", &format!("command -v {p}")], None, &[]).ok;
        let awake = if has("systemd-inhibit") {
            Some(["systemd-inhibit", "--what=idle:sleep", "--why=mitra-factory run", "sleep", "infinity"].map(String::from).to_vec())
        } else if has("caffeinate") {
            Some(["caffeinate", "-i"].map(String::from).to_vec())
        } else {
            None
        };
        RealMachine { cargo: cargo.into(), mitra: mitra.into(), awake, held: RefCell::new(None) }
    }

    /// Whether something keeps the machine awake now.
    pub fn awake_now(&self) -> bool {
        self.held.borrow_mut().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    /// The run ended: the machine may sleep again.
    pub fn release(&self) {
        if let Some(mut c) = self.held.borrow_mut().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for RealMachine {
    fn drop(&mut self) {
        self.release();
    }
}

impl Machine for RealMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        let here = scratch("probe");
        let fail = |what: String| {
            let _ = std::fs::remove_dir_all(&here);
            Err(Log::of(what))
        };
        let g = run(&here, "git", &["--version"], None, &[]);
        if !g.ok {
            return fail(format!("git is not there: {}", g.both().trim()));
        }
        if let Err(e) = Command::new(&self.mitra).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status() {
            return fail(format!("mitra is not there ({}): {e}", self.mitra));
        }
        let krate = here.join("crate");
        let _ = std::fs::create_dir_all(krate.join("src"));
        let _ = std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
        let _ = std::fs::write(krate.join("src/lib.rs"), "#[test]\nfn probe() {\n    assert_eq!(1 + 1, 2);\n}\n");
        let t = run(&krate, &self.cargo, &["test"], None, &[]);
        if !(t.ok && read_tests(true, &t.both()).run == 1) {
            return fail(format!("the build does not test a crate of one test: {}", tail(&t.both(), 20)));
        }
        for (i, c) in cs.iter().enumerate() {
            let own = Folder { path: here.join(format!("harness{i}")), entry: f.entry.clone() };
            let _ = std::fs::create_dir_all(&own.path);
            let b = Brief {
                text: "This is a check that your shell works. Run this shell command in the folder you are in: `echo ok > probe.txt`. \
                       Then answer with one line: `SUMMARY: probed`."
                    .into(),
            };
            let r = c.work(&b, &own);
            let made = std::fs::read_to_string(own.path.join("probe.txt")).unwrap_or_default();
            if let Err(e) = r {
                return fail(format!("harness {} failed: {}", i + 1, e.said.text()));
            }
            if made.trim() != "ok" {
                return fail(format!("harness {} ran no shell command: no probe.txt", i + 1));
            }
        }
        let _ = std::fs::remove_dir_all(&here);
        if let Some(a) = &self.awake {
            if self.held.borrow().is_none() {
                let c = Command::new(&a[0]).args(&a[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                *self.held.borrow_mut() = c.ok();
            }
        }
        Ok(f.clone())
    }
}
