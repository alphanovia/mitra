//! The real tools: git, Mitra, cargo, the coding harnesses and the machine.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::model::*;
use crate::world::{Build, Coder, Git, Machine, Mitra, STORE};

// ---- Helpers.

/// A fresh, empty folder of the factory's own, under the system's temp.
pub fn scratch(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("mitra-factory-{}-{name}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

/// A command's success, and its output and errors as one text.
fn output(cmd: &mut Command) -> Result<(bool, String), String> {
    let o = cmd.stdin(Stdio::null()).output().map_err(|e| format!("cannot run {:?}: {e}", cmd.get_program()))?;
    Ok((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)))
}

/// A command that must succeed: its output, or what it said.
fn ok(cmd: &mut Command) -> Result<String, Log> {
    let what = format!("{:?} {:?}", cmd.get_program(), cmd.get_args().collect::<Vec<_>>());
    match output(cmd) {
        Ok((true, s)) => Ok(s),
        Ok((false, s)) => Err(Log::of(&format!("{what} failed: {}", s.trim()))),
        Err(e) => Err(Log::of(&e)),
    }
}

/// Every file under `dir` but in `.git` and `target`, relative to it, sorted.
fn files(dir: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(at) else { return };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                if !p.ends_with(".git") && !p.ends_with("target") {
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

fn is_model_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "mitra") || p.file_name().is_some_and(|n| n == "mitra.toml")
}

/// A model's own files: its `.mitra` files (the store among them) and `mitra.toml`.
pub fn model_files(dir: &Path) -> Vec<PathBuf> {
    files(dir).into_iter().filter(|p| is_model_file(p)).collect()
}

fn model_text(m: &Model) -> String {
    model_files(&m.dir).iter().map(|rel| fs::read_to_string(m.dir.join(rel)).unwrap_or_default() + "\n").collect()
}

fn copy_model(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for rel in model_files(from) {
        let dest = to.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from.join(&rel), dest)?;
    }
    Ok(())
}

fn io(e: std::io::Error) -> Log {
    Log::of(&e.to_string())
}

// ---- Git.

/// Git, on the work folder and the repository it clones.
pub struct RealGit;

fn git(f: &Folder) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(&f.root);
    c
}

fn head(f: &Folder) -> Result<Revision, Log> {
    Ok(Revision::of(ok(git(f).args(["rev-parse", "HEAD"]))?.trim()))
}

impl Git for RealGit {
    fn start(&self, f: &Folder, q: &Request) -> Result<Revision, Log> {
        if fs::read_dir(&f.root).is_ok_and(|mut d| d.next().is_some()) {
            return Err(Log::of(&format!("the work folder {} is not empty", f.root.display())));
        }
        ok(Command::new("git").args(["clone", "-q", &f.repository]).arg(&f.root))?;
        ok(git(f).args(["checkout", "-q", "--detach", &q.at.hash]))?;
        ok(git(f).args(["config", "user.name", "mitra-factory"]))?;
        ok(git(f).args(["config", "user.email", "factory@localhost"]))?;
        let exclude = f.root.join(".git/info/exclude");
        let ex = fs::read_to_string(&exclude).unwrap_or_default() + "\ntarget/\n";
        fs::write(&exclude, ex).map_err(io)?;
        // A build from scratch: the build's sources and the old model cleared.
        for rel in files(&f.root) {
            let build = ["Cargo.toml", "Cargo.lock", "build.rs"].iter().any(|n| rel == Path::new(n));
            if build || rel.extension().is_some_and(|e| e == "rs") || is_model_file(&rel) {
                fs::remove_file(f.root.join(&rel)).map_err(io)?;
            }
        }
        copy_model(&q.model.dir, &f.root).map_err(|e| Log::of(&format!("cannot write the model: {e}")))?;
        ok(git(f).args(["add", "-A"]))?;
        ok(git(f).args(["commit", "-q", "--allow-empty", "-m", "factory: the request"]))?;
        head(f)
    }

    fn commit(&self, f: &Folder, tip: &Revision, k: Role, summary: &Log) -> Result<Revision, Log> {
        ok(git(f).args(["add", "-A"]))?;
        if ok(git(f).args(["status", "--porcelain"]))?.trim().is_empty() && head(f)? == *tip {
            return Ok(tip.clone());
        }
        let said = summary.one_line();
        let said = if said.is_empty() { "(no summary)".to_string() } else { said };
        ok(git(f).args(["commit", "-q", "--allow-empty", "-m", &format!("factory: {}: {said}", k.name())]))?;
        head(f)
    }

    fn change(&self, f: &Folder, from: &Revision, to: &Revision) -> Diff {
        let text = ok(git(f).args(["diff", "--no-color", &from.hash, &to.hash])).unwrap_or_else(|l| l.text());
        Diff { text }
    }

    fn diff(&self, old: &Model, new: &Model) -> Diff {
        let dir = scratch("diff");
        let text = match copy_model(&old.dir, &dir.join("a")).and_then(|_| copy_model(&new.dir, &dir.join("b"))) {
            Err(e) => format!("cannot read a model: {e}"),
            // `git diff --no-index` exits 1 when the models differ: its output is the diff.
            Ok(()) => output(Command::new("git").current_dir(&dir).args(["diff", "--no-index", "--no-color", "a", "b"]))
                .map_or_else(|e| e, |(_, s)| s),
        };
        let _ = fs::remove_dir_all(&dir);
        Diff { text }
    }

    fn branch(&self, f: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        ok(git(f).args(["branch", "-f", &to.name, &tip.hash]))?;
        ok(git(f).args(["push", "-q", "origin", &format!("{}:refs/heads/{}", tip.hash, to.name)]))?;
        Ok(Branch { name: to.name.clone(), from: from.clone(), tip: tip.clone() })
    }
}

// ---- Mitra.

/// The `mitra` program; the promises a model lost are read here.
pub struct RealMitra {
    pub program: PathBuf,
}

impl Mitra for RealMitra {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        if promises(&model_text(m)).is_empty() {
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
        let dir = scratch("report");
        if r.run > 0 {
            let report = dir.join("report.txt");
            let _ = fs::write(&report, r.said.text());
            cmd.arg("--report").arg(report);
        } else {
            cmd.arg("--no-test");
        }
        if m.dir.join(STORE).is_file() {
            cmd.arg("--store").arg(m.dir.join(STORE));
        }
        let said = output(&mut cmd).map_or_else(|e| e, |(_, s)| s);
        let _ = fs::remove_dir_all(&dir);
        tally(&said)
    }

    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        let now = promises(&model_text(new));
        promises(&model_text(old)).into_iter().filter(|p| !now.contains(p)).collect()
    }
}

/// Mitra's verdicts, from its last line `explain: N propositions, E
/// explained, A assumed (…), C contradicted, U unsupported; …`. What
/// Mitra cannot read explains nothing and is itself unsupported.
pub fn tally(said: &str) -> Tally {
    let number = |line: &str, word: &str| {
        line.split([',', ';', '(']).find_map(|part| {
            let mut w = part.split_whitespace();
            let n = w.next()?.parse::<i64>().ok()?;
            (w.next()? == word).then_some(n)
        })
    };
    let found = said.lines().rev().filter_map(|l| l.strip_prefix("explain: ")).find_map(|l| {
        Some((number(l, "explained")?, number(l, "assumed")?, number(l, "contradicted")?, number(l, "unsupported")?))
    });
    let (explained, assumed, contradicted, unsupported) = found.unwrap_or((0, 0, 0, 1));
    Tally { explained, assumed, contradicted, unsupported, said: Log::of(said) }
}

/// The promises of a model's text as written: each `ensure`, `require`
/// and `claim` to its `;`, comments dropped and whitespace folded.
pub fn promises(text: &str) -> Vec<Promise> {
    // The text without its `//` comments, strings kept whole.
    let mut code = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !quoted && c == '/' && chars.peek() == Some(&'/') {
            while chars.peek().is_some_and(|&n| n != '\n') {
                chars.next();
            }
            continue;
        }
        if c == '"' {
            quoted = !quoted;
        }
        code.push(c);
    }
    let cs: Vec<char> = code.chars().collect();
    let mut out: Vec<Promise> = vec![];
    let mut i = 0;
    while i < cs.len() {
        let word = |w: &str| {
            let w: Vec<char> = w.chars().collect();
            cs[i..].starts_with(&w)
                && (i == 0 || !(cs[i - 1].is_alphanumeric() || cs[i - 1] == '_' || cs[i - 1] == ':'))
                && cs.get(i + w.len()).is_some_and(|c| c.is_whitespace())
        };
        if !["ensure", "require", "claim"].iter().any(|w| word(w)) {
            i += 1;
            continue;
        }
        let (mut j, mut quoted) = (i, false);
        while j < cs.len() && (quoted || cs[j] != ';') {
            quoted ^= cs[j] == '"';
            j += 1;
        }
        let p = Promise { text: cs[i..j].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") };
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
        let cmd = "exec cargo test --no-fail-fast -- --show-output 2>&1";
        match output(Command::new("sh").current_dir(&t.dir).args(["-c", cmd])) {
            Ok((success, said)) => tests(success, &said),
            Err(e) => Tests { run: 0, failed: 1, said: Log::of(&e) },
        }
    }

    fn size(&self, m: &Model, t: &Tree) -> i64 {
        let lines = |dir: &Path, keep: fn(&Path) -> bool| -> i64 {
            let text = |p: &PathBuf| fs::read_to_string(dir.join(p)).unwrap_or_default();
            let count = |s: String| s.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//")).count() as i64;
            files(dir).iter().filter(|p| keep(p)).map(|p| count(text(p))).sum()
        };
        lines(&m.dir, is_model_file) + lines(&t.dir, |p| p.extension().is_some_and(|e| e == "rs"))
    }
}

/// The tests from cargo's output: each `test result:` line's passed and
/// failed. A build that failed is a failed test.
pub fn tests(success: bool, said: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for line in said.lines().filter(|l| l.starts_with("test result:")) {
        for part in line.split([';', '.']) {
            let mut w = part.split_whitespace();
            if let (Some(Ok(n)), Some(word)) = (w.next().map(str::parse::<i64>), w.next()) {
                match word {
                    "passed" => run += n,
                    "failed" => (run, failed) = (run + n, failed + n),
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
    /// The program, its arguments and environment, bare: none of the
    /// user's own instructions, memory, hooks or tools. Claude Code runs
    /// `--bare` where an API key is its auth; with a login, it reads only
    /// the project's settings and no MCP server of the user's.
    pub fn command(&self, api_key: bool) -> (PathBuf, Vec<String>, Vec<(String, String)>) {
        let mut args: Vec<String> = vec![];
        let mut env = vec![];
        let model = self.model.iter().flat_map(|m| ["--model".to_string(), m.clone()]);
        let program = match &self.harness {
            Harness::Claude => {
                args.extend(["-p", "--output-format", "json", "--dangerously-skip-permissions", "--no-session-persistence"].map(String::from));
                if api_key {
                    args.push("--bare".into());
                }
                args.extend(["--setting-sources", "project", "--strict-mcp-config"].map(String::from));
                args.extend(model);
                PathBuf::from("claude")
            }
            Harness::Opencode => {
                args.push("run".into());
                args.extend(model);
                env.push(("OPENCODE_CONFIG_CONTENT".to_string(), "{}".to_string()));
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
        let spent = |tokens| Spent { tokens, seconds: started.elapsed().as_secs() as i64 };
        let fault = |said: String| Fault { said: Log::of(&said), spent: spent(0) };
        let (program, mut args, env) = self.command(std::env::var_os("ANTHROPIC_API_KEY").is_some());
        // opencode takes the brief as its last argument; the others on their input.
        let by_argument = self.harness == Harness::Opencode;
        if by_argument {
            args.push(b.text.clone());
        }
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
            let all = format!("{stdout}\n{}", String::from_utf8_lossy(&out.stderr));
            let lines: Vec<&str> = all.lines().collect();
            let tail = lines[lines.len().saturating_sub(20)..].join("\n");
            return Err(fault(format!("the harness {} failed ({}): {}", program.display(), out.status, tail.trim())));
        }
        let (answer, tokens) = match self.harness {
            Harness::Claude => claude_answer(&stdout).map_err(fault)?,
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

/// Claude Code's JSON: its answer and its tokens (cache reads aside: the
/// same context read again).
pub fn claude_answer(json: &str) -> Result<(String, i64), String> {
    let v: serde_json::Value = serde_json::from_str(json.trim()).map_err(|e| format!("the harness said no JSON ({e}): {json}"))?;
    let tokens = ["input_tokens", "output_tokens", "cache_creation_input_tokens"].iter().map(|k| v["usage"][k].as_i64().unwrap_or(0)).sum();
    let result = v["result"].as_str().unwrap_or("").to_string();
    if v["is_error"].as_bool() == Some(true) {
        return Err(format!("the harness said an error: {result}"));
    }
    Ok((result, tokens))
}

/// The answer's last `VERDICT:`, `FOCUS:` (to `SUMMARY:` or the end) and
/// `SUMMARY:` lines; with no summary line, its last line.
pub fn answer_parts(answer: &str) -> (bool, Focus, Log) {
    let lines: Vec<&str> = answer.lines().collect();
    let clean = |l: &str| l.trim().trim_start_matches(['*', '#', '`', ' ']).to_string();
    let at = |word: &str| lines.iter().rposition(|l| clean(l).starts_with(word));
    let after = |i: usize, word: &str| clean(lines[i])[word.len()..].trim().to_string();
    let done = at("VERDICT:").is_some_and(|i| after(i, "VERDICT:").to_lowercase().starts_with("done"));
    let summary_at = at("SUMMARY:");
    let focus = at("FOCUS:").map_or_else(String::new, |i| {
        let end = summary_at.filter(|&s| s > i).unwrap_or(lines.len());
        let mut text = vec![after(i, "FOCUS:")];
        text.extend(lines[i + 1..end].iter().map(|l| l.to_string()));
        text.join("\n").trim().to_string()
    });
    let summary = match summary_at {
        Some(i) => after(i, "SUMMARY:").trim_end_matches(['*', '`']).trim().to_string(),
        None => lines.iter().rev().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("").chars().take(200).collect(),
    };
    (done, Focus { text: focus }, Log::of(&summary))
}

// ---- The machine.

/// The machine the sessions run on: its programs, and what keeps it awake.
pub struct RealMachine {
    pub mitra: PathBuf,
    /// The program and arguments that keep the machine awake while they
    /// run (`{pid}`: the factory's own); none where nothing can.
    pub awake: Option<Vec<String>>,
    child: Mutex<Option<Child>>,
}

impl RealMachine {
    pub fn new(mitra: PathBuf, awake: Option<Vec<String>>) -> RealMachine {
        RealMachine { mitra, awake, child: Mutex::new(None) }
    }

    /// `caffeinate` on a Mac, `systemd-inhibit` on Linux, else nothing.
    pub fn default_awake() -> Option<Vec<String>> {
        let has = |p: &str| Command::new("sh").args(["-c", &format!("command -v {p}")]).output().is_ok_and(|o| o.status.success());
        let words = |ws: &[&str]| Some(ws.iter().map(|w| w.to_string()).collect());
        if has("caffeinate") {
            words(&["caffeinate", "-i", "-w", "{pid}"])
        } else if has("systemd-inhibit") {
            words(&["systemd-inhibit", "--what=sleep:idle", "--who=mitra-factory", "--why=a factory run", "sleep", "infinity"])
        } else {
            None
        }
    }

    /// The process keeping the machine awake, while it runs.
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
        let spawned = Command::new(&args[0]).args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let Ok(mut child) = spawned else { return };
        std::thread::sleep(Duration::from_millis(300));
        if matches!(child.try_wait(), Ok(None)) {
            *self.child.lock().unwrap() = Some(child);
        }
    }

    /// The harness, asked to, runs a shell command in a folder of its own.
    fn shell_works(c: &dyn Coder, f: &Folder) -> Result<(), Log> {
        let dir = scratch("harness");
        let token = format!("probe-{}", std::process::id());
        let brief = Brief {
            text: format!(
                "This is a check of the machine before a run. Run this shell command in the current folder, change \
                 nothing else, then end your answer with `SUMMARY: probed`.\nCOMMAND: echo {token} > probe.txt\n"
            ),
        };
        let result = match c.work(&brief, &Folder { root: dir.clone(), ..f.clone() }) {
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
            Self::shell_works(*c, f)?;
        }
        self.keep_awake();
        Ok(f.clone())
    }
}
