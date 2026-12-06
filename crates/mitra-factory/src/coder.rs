//! The coding harnesses (see world.mitra): Claude Code, opencode, and a
//! script a test wrote. A session works in the work folder; the model and
//! the code it leaves are read from there after it.

use crate::run::{run_in, tail};
use crate::vocabulary::{Brief, Fault, Focus, Folder, Log, Session, Spent};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

/// The line Intuition's answer ends its verdict with.
pub const VERDICT: &str = "VERDICT:";
/// The line after which Intuition says where to look next.
pub const FOCUS: &str = "FOCUS:";
/// The line any session may give its summary on: it names the commit.
pub const SUMMARY: &str = "SUMMARY:";

/// What a session said, and its tokens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub tokens: i64,
}

/// One scripted session: it does what it likes in the folder (the
/// folder's path is given), sees its brief, and says something.
pub type Step = Box<dyn FnMut(&Path, &Brief) -> Result<Said, Log>>;

/// A script: the sessions a test wrote, played in order; once played, a
/// session changes nothing and says nothing. Every brief is kept.
#[derive(Clone, Default)]
pub struct Script {
    steps: Rc<RefCell<VecDeque<Step>>>,
    briefs: Rc<RefCell<Vec<Brief>>>,
}

impl Script {
    pub fn new() -> Script {
        Script::default()
    }
    pub fn then(&self, s: impl FnMut(&Path, &Brief) -> Result<Said, Log> + 'static) -> &Script {
        self.steps.borrow_mut().push_back(Box::new(s));
        self
    }
    pub fn briefs(&self) -> Vec<Brief> {
        self.briefs.borrow().clone()
    }
    fn play(&self, folder: &Path, b: &Brief) -> Result<Said, Log> {
        self.briefs.borrow_mut().push(b.clone());
        let next = self.steps.borrow_mut().pop_front();
        match next {
            Some(mut s) => s(folder, b),
            None => Ok(Said::default()),
        }
    }
}

/// Which harness, and the model it runs (none: the harness's default).
#[derive(Clone)]
pub enum Harness {
    Claude {
        program: String,
        model: Option<String>,
    },
    OpenCode {
        program: String,
        model: Option<String>,
    },
    /// Any program: the brief on its input, its answer on its output; it
    /// says no cost, so its tokens count 0.
    Command {
        program: String,
    },
    Script(Script),
}

/// A coding harness the factory runs.
#[derive(Clone)]
pub struct HarnessCoder {
    pub harness: Harness,
}

/// What a Claude Code session started by the factory must not inherit
/// from a Claude Code session the factory itself runs in.
const NESTED: [&str; 2] = ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

impl crate::world::Coder for HarnessCoder {
    /// One fresh session in the folder. What it cost: tokens as the
    /// harness counts them, seconds by the factory's clock.
    fn work(&self, b: &Brief, f: &Folder, entry: &str) -> Result<Session, Fault> {
        let start = Instant::now();
        let said = self.say(&f.path, b).map_err(|said| Fault { said, spent: Spent { tokens: 0, seconds: start.elapsed().as_secs() as i64 } })?;
        let spent = Spent { tokens: said.tokens, seconds: start.elapsed().as_secs() as i64 };
        let (done, focus, summary) = read(&said.text);
        Ok(Session { model: crate::git::model(f, entry), tree: crate::git::tree(f), done, focus, summary, spent })
    }

    fn name(&self) -> String {
        match &self.harness {
            Harness::Claude { program, .. } => program.clone(),
            Harness::OpenCode { program, .. } => program.clone(),
            Harness::Command { program } => program.clone(),
            Harness::Script(_) => "script".into(),
        }
    }

    fn calls_a_model(&self) -> bool {
        !matches!(self.harness, Harness::Script(_))
    }
}

impl HarnessCoder {
    /// The harness run once on the brief, in `dir`.
    pub fn say(&self, dir: &Path, b: &Brief) -> Result<Said, Log> {
        match &self.harness {
            Harness::Script(s) => s.play(dir, b),
            Harness::Claude { program, model } => {
                let args = claude_args(model);
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let ran = run_in(dir, program, &refs, &NESTED, Some(&b.0));
                match claude_read(&ran.out) {
                    Err(l) if !ran.ok => Err(Log(l.0.into_iter().chain([format!("claude exited badly: {}", tail(&ran.err, 20))]).collect())),
                    r => r,
                }
            }
            Harness::Command { program } => {
                let ran = run_in(dir, program, &[], &NESTED, Some(&b.0));
                if !ran.ok {
                    return Err(Log::of(format!("{program} failed: {}", tail(&ran.err, 20))));
                }
                Ok(Said { text: ran.out.trim().to_string(), tokens: 0 })
            }
            Harness::OpenCode { program, model } => {
                let mut args = vec!["run".to_string()];
                if let Some(m) = model {
                    args.extend(["--model".to_string(), m.clone()]);
                }
                args.push(b.0.clone());
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let ran = run_in(dir, program, &refs, &[], None);
                if !ran.ok {
                    return Err(Log::of(format!("opencode failed: {}", tail(&ran.err, 20))));
                }
                // NOT RUN YET (opencode is not installed where this was
                // written): its tokens are not read, they count 0.
                Ok(Said { text: ran.out.trim().to_string(), tokens: 0 })
            }
        }
    }
}

/// Claude Code's command line: print mode, JSON out, no session kept,
/// none of the user's own setup (`--safe-mode`: no CLAUDE.md, memory,
/// skills, plugins, hooks; `--strict-mcp-config`: no MCP server), and the
/// file and shell tools allowed without asking. The brief goes on its
/// input. `--bare` is not used: it refuses the user's login.
pub fn claude_args(model: &Option<String>) -> Vec<String> {
    let tools = ["Read", "Glob", "Grep", "Edit", "Write", "Bash"];
    let mut a: Vec<String> =
        ["-p", "--output-format", "json", "--no-session-persistence", "--safe-mode", "--strict-mcp-config", "--permission-mode", "dontAsk"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    if let Some(m) = model {
        a.extend(["--model".to_string(), m.clone()]);
    }
    a.extend(["--tools".to_string(), tools.join(",")]);
    // Last: it takes every value after it.
    a.push("--allowedTools".to_string());
    a.extend(tools.iter().map(|s| s.to_string()));
    a
}

/// What `--output-format json` says: the answer, and the tokens (input,
/// output and cache writes; cache reads, re-reads of the same context,
/// left out).
pub fn claude_read(out: &str) -> Result<Said, Log> {
    let v: serde_json::Value =
        serde_json::from_str(out.trim()).map_err(|e| Log::of(format!("claude said no result it could read ({e}): {}", tail(out, 20))))?;
    let text = v["result"].as_str().unwrap_or_default().to_string();
    if v["is_error"].as_bool().unwrap_or(true) {
        return Err(Log::of(format!("claude failed ({}): {text}", v["subtype"].as_str().unwrap_or("no subtype"))));
    }
    let n = |k: &str| v["usage"][k].as_i64().unwrap_or(0);
    Ok(Said { text, tokens: n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens") })
}

/// A session's answer read: whether it says done (its last `VERDICT:`
/// line says `done`), where to look next (what follows the last `FOCUS:`),
/// and its summary (what follows the last `SUMMARY:` on its line, or the
/// answer's last lines).
pub fn read(text: &str) -> (bool, Focus, Log) {
    let lines: Vec<&str> = text.lines().collect();
    let clean = |l: &str| l.trim().trim_matches(['*', '`', '#', ' ']).to_string();
    let last = |key: &str| lines.iter().rposition(|l| clean(l).starts_with(key));
    let done = last(VERDICT).map(|i| clean(lines[i])[VERDICT.len()..].trim().to_lowercase().starts_with("done")).unwrap_or(false);
    let focus = last(FOCUS)
        .map(|i| {
            let first = clean(lines[i])[FOCUS.len()..].trim().to_string();
            let rest: Vec<&str> = lines[i + 1..].iter().copied().filter(|l| !clean(l).starts_with(SUMMARY) && !clean(l).starts_with(VERDICT)).collect();
            format!("{first}\n{}", rest.join("\n")).trim().to_string()
        })
        .unwrap_or_default();
    let summary = match last(SUMMARY) {
        Some(i) => clean(lines[i])[SUMMARY.len()..].trim().to_string(),
        None => tail(text, 3),
    };
    (done, Focus(focus), Log::of(summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_focus_and_summary_are_read() {
        let (done, focus, summary) = read("I looked.\nSUMMARY: reviewed the ties\n**VERDICT: go on**\nFOCUS: tie Counter::reset\nand test it");
        assert!(!done);
        assert_eq!(focus.0, "tie Counter::reset\nand test it");
        assert_eq!(summary.text(), "reviewed the ties");
        assert!(read("SUMMARY: all good\nVERDICT: done").0);
        assert!(!read("VERDICT: done\nthen I found a bug\nVERDICT: go on").0);
        assert!(!read("looks done to me").0);
    }

    #[test]
    fn a_command_gets_the_brief_and_its_answer_is_read() {
        let dir = crate::run::scratch("command");
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("agent.sh");
        std::fs::write(&script, "#!/bin/sh\nread line\necho \"heard: $line\"\necho 'SUMMARY: did it'\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let c = HarnessCoder { harness: Harness::Command { program: script.to_string_lossy().into_owned() } };
        let said = c.say(&dir, &Brief("build it".into())).unwrap();
        assert_eq!((said.text.as_str(), said.tokens), ("heard: build it\nSUMMARY: did it", 0));
        assert_eq!(read(&said.text).2.text(), "did it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_runs_with_nothing_of_the_users_and_its_result_is_read() {
        let a = claude_args(&Some("opus".into()));
        assert!(a.contains(&"--safe-mode".to_string()) && a.contains(&"--strict-mcp-config".to_string()) && !a.contains(&"--bare".to_string()));
        let at = |s: &str| a.iter().position(|x| x == s).unwrap();
        assert_eq!(a[at("--model") + 1], "opus");
        assert_eq!(a[at("--allowedTools")..].len(), 7, "the allowed tools come last: {a:?}");
        let out = r#"{"is_error":false,"result":"done.\nSUMMARY: x","usage":{"input_tokens":4,"cache_creation_input_tokens":2000,"cache_read_input_tokens":11000,"output_tokens":90}}"#;
        assert_eq!(claude_read(out).unwrap().tokens, 2094);
        assert!(claude_read(r#"{"is_error":true,"subtype":"x","result":"Not logged in"}"#).unwrap_err().text().contains("Not logged in"));
        assert!(claude_read("not json").is_err());
    }
}
