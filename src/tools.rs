//! The real tools: git, Mitra, cargo, the coding harnesses and the machine.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::model::*;
use crate::world::{Build, Coder, Git, Machine, Mitra};

/// The model's store, at the model's root.
pub const STORE: &str = "evidence.mitra";

// ---- Shared helpers.

/// A fresh, empty folder of the factory's own, under the system's temp.
pub fn scratch(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("mitra-factory-{}-{name}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

/// A command's exit, and its output and errors as one text.
fn output(cmd: &mut Command) -> Result<(bool, String), String> {
    let o = cmd.stdin(Stdio::null()).output().map_err(|e| format!("cannot run {:?}: {e}", cmd.get_program()))?;
    let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&o.stderr));
    Ok((o.status.success(), s))
}

/// A command that must succeed: its output, or why it did not.
fn ok(cmd: &mut Command) -> Result<String, Log> {
    let what = format!("{:?} {:?}", cmd.get_program(), cmd.get_args().collect::<Vec<_>>());
    match output(cmd) {
        Ok((true, s)) => Ok(s),
        Ok((false, s)) => Err(Log::of(&format!("{what} failed: {}", s.trim()))),
        Err(e) => Err(Log::of(&e)),
    }
}

/// Every file under `dir` but `.git` and `target`, relative to it.
fn files(dir: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(at) else { return };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() {
                if name != ".git" && name != "target" {
                    walk(root, &p, out);
                }
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out
}

/// A model's own files: its `.mitra` files and `mitra.toml`.
pub fn model_files(dir: &Path) -> Vec<PathBuf> {
    files(dir).into_iter().filter(|p| is_model_file(p)).collect()
}

fn is_model_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "mitra") || p.file_name().is_some_and(|n| n == "mitra.toml")
}

fn copy_model(from: &Path, to: &Path) -> std::io::Result<()> {
    for rel in model_files(from) {
        let dest = to.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from.join(&rel), dest)?;
    }
    Ok(())
}

// ---- Git.

/// Git, run on the work folder.
pub struct RealGit;

impl RealGit {
    fn git(f: &Folder) -> Command {
        let mut c = Command::new("git");
        c.arg("-C").arg(&f.root);
        c
    }
    fn head(f: &Folder) -> Result<Revision, Log> {
        Ok(Revision { hash: ok(Self::git(f).args(["rev-parse", "HEAD"]))?.trim().to_string() })
    }
}

impl Git for RealGit {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log> {
        if f.root.exists() && fs::read_dir(&f.root).map(|mut d| d.next().is_some()).unwrap_or(true) {
            return Err(Log::of(&format!("the work folder {} is not empty", f.root.display())));
        }
        ok(Command::new("git").args(["clone", "-q", &f.repository]).arg(&f.root))?;
        ok(Self::git(f).args(["checkout", "-q", "--detach", &q.at.hash]))?;
        ok(Self::git(f).args(["config", "user.name", "mitra-factory"]))?;
        ok(Self::git(f).args(["config", "user.email", "factory@localhost"]))?;
        let exclude = f.root.join(".git/info/exclude");
        let mut ex = fs::read_to_string(&exclude).unwrap_or_default();
        ex.push_str("\ntarget/\n");
        fs::write(&exclude, ex).map_err(|e| Log::of(&e.to_string()))?;
        // The build from scratch: the build's sources cleared, the old model
        // replaced by the requested one.
        for rel in files(&f.root) {
            let name = rel.to_string_lossy();
            let build = name == "Cargo.toml" || name == "Cargo.lock" || name == "build.rs";
            if build || rel.extension().is_some_and(|e| e == "rs") || is_model_file(&rel) {
                fs::remove_file(f.root.join(&rel)).map_err(|e| Log::of(&e.to_string()))?;
            }
        }
        copy_model(&q.model.dir, &f.root).map_err(|e| Log::of(&format!("cannot write the model: {e}")))?;
        ok(Self::git(f).args(["add", "-A"]))?;
        ok(Self::git(f).args(["commit", "-q", "--allow-empty", "-m", "factory: the request"]))?;
        Self::head(f)
    }

    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        ok(Self::git(f).args(["add", "-A"]))?;
        if ok(Self::git(f).args(["status", "--porcelain"]))?.trim().is_empty() && Self::head(f)? == *tip {
            return Ok(tip.clone());
        }
        let said = summary.lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        let said = if said.is_empty() { "(no summary)".to_string() } else { said };
        ok(Self::git(f).args(["commit", "-q", "--allow-empty", "-m", &format!("factory: {}: {said}", k.name())]))?;
        Self::head(f)
    }

    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff {
        match ok(Self::git(f).args(["diff", "--no-color", &from.hash, &to.hash])) {
            Ok(text) => Diff { text },
            Err(l) => Diff { text: l.text() },
        }
    }

    fn diff(&self, old: &Model, new: &Model) -> Diff {
        let dir = scratch("diff");
        let copied = copy_model(&old.dir, &dir.join("a")).and_then(|_| copy_model(&new.dir, &dir.join("b")));
        let _ = fs::create_dir_all(dir.join("a"));
        let _ = fs::create_dir_all(dir.join("b"));
        let text = match copied {
            Err(e) => format!("cannot read a model: {e}"),
            Ok(()) => match output(Command::new("git").current_dir(&dir).args(["diff", "--no-index", "--no-color", "a", "b"])) {
                Ok((_, s)) => s,
                Err(e) => e,
            },
        };
        let _ = fs::remove_dir_all(&dir);
        Diff { text }
    }

    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        ok(Self::git(f).args(["branch", "-f", &to.name, &tip.hash]))?;
        ok(Self::git(f).args(["push", "-q", "origin", &format!("{}:refs/heads/{}", tip.hash, to.name)]))?;
        Ok(Branch { name: to.name.clone(), from: from.clone(), tip: tip.clone() })
    }
}

// ---- Mitra.

/// The `mitra` program; the promises a model lost, read here.
pub struct RealMitra {
    pub program: PathBuf,
}

impl Mitra for RealMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        let mut texts = String::new();
        for rel in model_files(&m.dir) {
            texts.push_str(&fs::read_to_string(m.dir.join(rel)).unwrap_or_default());
            texts.push('\n');
        }
        if promises(&texts).is_empty() {
            return Err(Log::of("the model promises nothing (no ensure, require or claim): there is nothing to build"));
        }
        ok(Command::new(&self.program).current_dir(&m.dir).arg("check").arg(&m.entry))?;
        Ok(m.clone())
    }

    fn explain(&self, m: &Model, t: &Tree, r: &Tests) -> Tally {
        let mut cmd = Command::new(&self.program);
        cmd.current_dir(&m.dir).arg("explain").arg(&m.entry);
        for code in ["src", "tests"] {
            if t.dir.join(code).is_dir() {
                cmd.arg("--code").arg(t.dir.join(code));
            }
        }
        let scratch_dir = scratch("report");
        if r.run > 0 {
            let report = scratch_dir.join("report.txt");
            let _ = fs::write(&report, r.said.text());
            cmd.arg("--report").arg(report);
        } else {
            cmd.arg("--no-test");
        }
        if m.dir.join(STORE).is_file() {
            cmd.arg("--store").arg(m.dir.join(STORE));
        }
        let said = match output(&mut cmd) {
            Ok((_, s)) => s,
            Err(e) => e,
        };
        let _ = fs::remove_dir_all(&scratch_dir);
        tally(&said)
    }

    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        let read = |m: &Model| {
            let mut all = String::new();
            for rel in model_files(&m.dir) {
                all.push_str(&fs::read_to_string(m.dir.join(rel)).unwrap_or_default());
                all.push('\n');
            }
            promises(&all)
        };
        let now = read(new);
        read(old).into_iter().filter(|p| !now.contains(p)).collect()
    }
}

/// Mitra's verdicts, from its line `explain: N propositions, E explained,
/// A assumed (…), C contradicted, U unsupported; …`. A model Mitra
/// cannot read explains nothing, and is itself unsupported: it is never
/// done.
pub fn tally(said: &str) -> Tally {
    let number = |line: &str, word: &str| -> Option<i64> {
        line.split([',', ';', '(']).find_map(|part| {
            let mut w = part.split_whitespace();
            let n = w.next()?.parse().ok()?;
            (w.next()? == word).then_some(n)
        })
    };
    for line in said.lines().rev() {
        if let Some(rest) = line.strip_prefix("explain: ") {
            if let (Some(e), Some(a), Some(c), Some(u)) =
                (number(rest, "explained"), number(rest, "assumed"), number(rest, "contradicted"), number(rest, "unsupported"))
            {
                return Tally { explained: e, assumed: a, contradicted: c, unsupported: u, said: Log::of(said) };
            }
        }
    }
    Tally { explained: 0, assumed: 0, contradicted: 0, unsupported: 1, said: Log::of(said) }
}

/// The promises of a model's text, as written: each `ensure`, `require`
/// and `claim` to its `;`, comments dropped and whitespace folded.
pub fn promises(text: &str) -> Vec<Promise> {
    // The text without comments, strings kept whole.
    let mut code = String::new();
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            code.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    code.push(n);
                }
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            for n in chars.by_ref() {
                if n == '\n' {
                    code.push('\n');
                    break;
                }
            }
        } else {
            in_string = c == '"';
            code.push(c);
        }
    }
    let words: Vec<char> = code.chars().collect();
    let mut out: Vec<Promise> = vec![];
    let mut i = 0;
    while i < words.len() {
        let starts = ["ensure", "require", "claim"].iter().find(|w| {
            let w: Vec<char> = w.chars().collect();
            words[i..].starts_with(&w)
                && (i == 0 || !(words[i - 1].is_alphanumeric() || words[i - 1] == '_' || words[i - 1] == ':'))
                && words.get(i + w.len()).is_some_and(|c| c.is_whitespace())
        });
        if starts.is_none() {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut quoted = false;
        while j < words.len() && (quoted || words[j] != ';') {
            if words[j] == '"' {
                quoted = !quoted;
            }
            j += 1;
        }
        let text = words[i..j].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        let p = Promise { text };
        if !out.contains(&p) {
            out.push(p);
        }
        i = j;
    }
    out
}

// ---- The build.

/// `cargo test`, run by the factory itself.
pub struct CargoBuild;

impl Build for CargoBuild {
    fn run(&self, t: &Tree) -> Tests {
        if !t.dir.join("Cargo.toml").is_file() {
            return Tests { run: 0, failed: 1, said: Log::of("there is no Cargo.toml to build") };
        }
        let (success, said) = match output(
            Command::new("sh").current_dir(&t.dir).args(["-c", "exec cargo test --no-fail-fast -- --show-output 2>&1"]),
        ) {
            Ok(x) => x,
            Err(e) => return Tests { run: 0, failed: 1, said: Log::of(&e) },
        };
        tests(success, &said)
    }

    fn size(&self, m: &Model, t: &Tree) -> i64 {
        let count = |dir: &Path, keep: &dyn Fn(&Path) -> bool| -> i64 {
            files(dir)
                .into_iter()
                .filter(|p| keep(p))
                .map(|p| {
                    fs::read_to_string(dir.join(p))
                        .unwrap_or_default()
                        .lines()
                        .filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//"))
                        .count() as i64
                })
                .sum()
        };
        count(&m.dir, &|p| is_model_file(p)) + count(&t.dir, &|p| p.extension().is_some_and(|e| e == "rs"))
    }
}

/// The tests from cargo's output: each `test result:` line's passed and
/// failed. A build that failed is a failed test.
pub fn tests(success: bool, said: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for line in said.lines().filter(|l| l.starts_with("test result:")) {
        for part in line.split([';', '.']) {
            let mut w = part.split_whitespace();
            if let (Some(n), Some(word)) = (w.next().and_then(|n| n.parse::<i64>().ok()), w.next()) {
                match word {
                    "passed" => run += n,
                    "failed" => {
                        run += n;
                        failed += n
                    }
                    _ => {}
                }
            }
        }
    }
    if !success && failed == 0 {
        failed = 1;
    }
    Tests { run, failed, said: Log::of(said) }
}

// ---- The coding harnesses.

/// Which harness runs a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Harness {
    Claude,
    Opencode,
    /// Any program: the brief on its input, its answer on its output.
    Command(PathBuf),
}

/// A harness, and the model it runs (its own by default).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessCoder {
    pub harness: Harness,
    pub model: Option<String>,
}

impl HarnessCoder {
    /// The program, its arguments and environment: bare, with none of the
    /// user's own instructions, memory, hooks or tools. Claude Code runs
    /// `--bare` where an API key is its auth; with a login instead, it
    /// reads only the project's settings and no MCP server of the user's.
    pub fn command(&self, api_key: bool) -> (PathBuf, Vec<String>, Vec<(String, String)>) {
        let mut args: Vec<String> = vec![];
        let mut env: Vec<(String, String)> = vec![];
        let program = match &self.harness {
            Harness::Claude => {
                args.extend(
                    ["-p", "--output-format", "json", "--dangerously-skip-permissions", "--no-session-persistence"]
                        .map(String::from),
                );
                if api_key {
                    args.push("--bare".into());
                }
                args.extend(["--setting-sources", "project", "--strict-mcp-config"].map(String::from));
                if let Some(m) = &self.model {
                    args.extend(["--model".into(), m.clone()]);
                }
                PathBuf::from("claude")
            }
            Harness::Opencode => {
                args.push("run".into());
                if let Some(m) = &self.model {
                    args.extend(["--model".into(), m.clone()]);
                }
                env.push(("OPENCODE_CONFIG_CONTENT".into(), "{}".into()));
                PathBuf::from("opencode")
            }
            Harness::Command(p) => p.clone(),
        };
        (program, args, env)
    }
}

impl Coder for HarnessCoder {
    fn work(&self, b: &Brief, f: &Folder) -> Result<Session, Fault> {
        let started = Instant::now();
        let (program, mut args, env) = self.command(std::env::var_os("ANTHROPIC_API_KEY").is_some());
        let by_argument = self.harness == Harness::Opencode;
        if by_argument {
            args.push(b.text.clone());
        }
        let spent = |tokens| Spent { tokens, seconds: started.elapsed().as_secs() as i64 };
        let fault = |said: String| Fault { said: Log::of(&said), spent: spent(0) };
        let mut child = Command::new(&program)
            .args(&args)
            .envs(env)
            .current_dir(&f.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| fault(format!("cannot start the harness {}: {e}", program.display())))?;
        if let Some(mut input) = child.stdin.take() {
            if !by_argument {
                let _ = input.write_all(b.text.as_bytes());
            }
        }
        let out = child.wait_with_output().map_err(|e| fault(format!("the harness {} failed: {e}", program.display())))?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let tail: String = format!("{stdout}\n{stderr}").lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
            return Err(fault(format!("the harness {} failed ({}): {}", program.display(), out.status, tail.trim())));
        }
        let (answer, tokens) = match self.harness {
            Harness::Claude => match claude_answer(&stdout) {
                Ok(x) => x,
                Err(e) => return Err(fault(e)),
            },
            _ => (stdout, 0),
        };
        let (done, focus, summary) = answer_parts(&answer);
        Ok(Session {
            model: Model { dir: f.root.clone(), entry: f.entry.clone() },
            tree: Tree { dir: f.root.clone() },
            done,
            focus,
            summary,
            spent: spent(tokens),
        })
    }
}

/// Claude Code's JSON: its answer, and its tokens (cache reads aside: they
/// are the same context read again).
pub fn claude_answer(json: &str) -> Result<(String, i64), String> {
    let v: serde_json::Value = serde_json::from_str(json.trim()).map_err(|e| format!("the harness said no JSON ({e}): {json}"))?;
    let usage = &v["usage"];
    let tokens = ["input_tokens", "output_tokens", "cache_creation_input_tokens"]
        .iter()
        .map(|k| usage[k].as_i64().unwrap_or(0))
        .sum();
    let result = v["result"].as_str().unwrap_or("").to_string();
    if v["is_error"].as_bool() == Some(true) {
        return Err(format!("the harness said an error: {result}"));
    }
    Ok((result, tokens))
}

/// The answer's `VERDICT:`, `FOCUS:` (to `SUMMARY:` or the end) and
/// `SUMMARY:` lines; with no summary line, its last line.
pub fn answer_parts(answer: &str) -> (bool, Focus, Log) {
    let lines: Vec<&str> = answer.lines().collect();
    let clean = |l: &str| l.trim().trim_start_matches(['*', '#', '`', ' ']).to_string();
    let starting = |word: &str| lines.iter().rposition(|l| clean(l).starts_with(word));
    let done = starting("VERDICT:").is_some_and(|i| {
        let v = clean(lines[i])["VERDICT:".len()..].trim().to_lowercase();
        v.starts_with("done")
    });
    let summary_at = starting("SUMMARY:");
    let focus = starting("FOCUS:")
        .map(|i| {
            let end = summary_at.filter(|&s| s > i).unwrap_or(lines.len());
            let first = clean(lines[i])["FOCUS:".len()..].trim().to_string();
            std::iter::once(first.as_str()).chain(lines[i + 1..end].iter().copied()).collect::<Vec<_>>().join("\n").trim().to_string()
        })
        .unwrap_or_default();
    let summary = match summary_at {
        Some(i) => clean(lines[i])["SUMMARY:".len()..].trim().trim_end_matches(['*', '`']).trim().to_string(),
        None => lines.iter().rev().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("").chars().take(200).collect(),
    };
    (done, Focus { text: focus }, Log::of(&summary))
}

// ---- The machine.

/// The machine the sessions run on: its programs, and what keeps it awake.
pub struct RealMachine {
    pub mitra: PathBuf,
    /// The program and arguments that keep the machine awake while they
    /// run, `{pid}` the factory's own; none where nothing can.
    pub awake: Option<Vec<String>>,
    child: Mutex<Option<Child>>,
}

impl RealMachine {
    pub fn new(mitra: PathBuf, awake: Option<Vec<String>>) -> RealMachine {
        RealMachine { mitra, awake, child: Mutex::new(None) }
    }

    /// The machine's own way to stay awake: `caffeinate` on a Mac,
    /// `systemd-inhibit` on Linux.
    pub fn default_awake() -> Option<Vec<String>> {
        let has = |p: &str| Command::new("sh").args(["-c", &format!("command -v {p}")]).output().is_ok_and(|o| o.status.success());
        if has("caffeinate") {
            Some(["caffeinate", "-i", "-w", "{pid}"].map(String::from).to_vec())
        } else if has("systemd-inhibit") {
            Some(
                ["systemd-inhibit", "--what=sleep:idle", "--who=mitra-factory", "--why=a factory run", "sleep", "infinity"]
                    .map(String::from)
                    .to_vec(),
            )
        } else {
            None
        }
    }

    /// The process keeping the machine awake, while it does.
    pub fn awake_pid(&self) -> Option<u32> {
        let mut child = self.child.lock().unwrap();
        let c = child.as_mut()?;
        matches!(c.try_wait(), Ok(None)).then(|| c.id())
    }

    /// Kept awake from now until dropped. An inhibitor that stops at once
    /// (no session bus: a server, a container) has nothing to keep.
    fn keep_awake(&self) {
        let Some(cmd) = &self.awake else { return };
        let pid = std::process::id().to_string();
        let args: Vec<String> = cmd.iter().map(|a| a.replace("{pid}", &pid)).collect();
        let Ok(mut child) =
            Command::new(&args[0]).args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        else {
            return;
        };
        std::thread::sleep(Duration::from_millis(300));
        if matches!(child.try_wait(), Ok(None)) {
            *self.child.lock().unwrap() = Some(child);
        }
    }

    fn check_harness(c: &dyn Coder, f: &Folder) -> Result<(), Log> {
        let dir = scratch("harness");
        let token = format!("probe-{}", std::process::id());
        let brief = Brief {
            text: format!(
                "This is a check of the machine before a run. Run this shell command in the current folder, change \
                 nothing else, then end your answer with `SUMMARY: probed`.\nCOMMAND: echo {token} > probe.txt\n"
            ),
        };
        let here = Folder { root: dir.clone(), ..f.clone() };
        let result = match c.work(&brief, &here) {
            Err(e) => Err(Log::of(&format!("a harness cannot work: {}", e.said.text()))),
            Ok(_) if fs::read_to_string(dir.join("probe.txt")).is_ok_and(|s| s.contains(&token)) => Ok(()),
            Ok(_) => Err(Log::of("a harness did not run a shell command in its folder")),
        };
        let _ = fs::remove_dir_all(&dir);
        result
    }
}

impl Drop for RealMachine {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Machine for RealMachine {
    fn probe(&self, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
        ok(Command::new("git").arg("--version")).map_err(|_| Log::of("git is not there"))?;
        Command::new(&self.mitra)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| Log::of(&format!("mitra is not there ({}): {e}", self.mitra.display())))?;
        let krate = scratch("probe-crate");
        let made = fs::create_dir_all(krate.join("src")).and_then(|_| {
            fs::write(krate.join("Cargo.toml"), "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n")?;
            fs::write(krate.join("src/lib.rs"), "#[test]\nfn one() {}\n")
        });
        let t = CargoBuild.run(&Tree { dir: krate.clone() });
        let _ = fs::remove_dir_all(&krate);
        if made.is_err() || t.run != 1 || t.failed != 0 {
            return Err(Log::of(&format!("the build cannot test a crate of one test: {}", t.said.text())));
        }
        for c in cs {
            Self::check_harness(*c, f)?;
        }
        self.keep_awake();
        Ok(f.clone())
    }
}
