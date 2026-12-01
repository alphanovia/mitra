//! The coding harnesses (see coder.mitra): the fake that tests script,
//! Claude Code, and opencode.
//!
//! In the model a harness takes the model and the code and gives them
//! back changed; here it works in the work folder, and the factory reads
//! the model and the code from the folder after the turn: the same result.

use crate::briefing::VERDICT;
use crate::registry::{Tool, Turn};
use crate::tools::run::{run_in, run_with, scratch, tail, Call};
use crate::vocabulary::{Brief, CoderKind, Log, Reviews, Spent};
use mitra::Observe;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

// mitra: implements Coder
#[derive(Clone, Copy, Debug, PartialEq, Eq, Observe)]
pub struct Coder {
    pub kind: CoderKind,
}

/// What a harness says of its turn; the files it changed are in the folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worked {
    pub reviews: Reviews,
    /// A review's verdict: it approves the code as it is.
    pub approved: bool,
    pub tokens: i64,
    pub reasoning: Log,
}

/// Whether a review's answer approves: its last `VERDICT:` line says
/// `approved`, and not `not approved`. No such line: no approval.
pub fn approves(text: &str) -> bool {
    text.lines()
        .rev()
        .find_map(|l| l.trim().trim_matches(['*', '`']).strip_prefix(VERDICT))
        .map(|v| {
            let v = v.trim().trim_matches(['*', '`', '.']).to_lowercase();
            v.starts_with("approved")
        })
        .unwrap_or(false)
}

/// A harness the factory can call: the model's contract `Harness` (not
/// tied: Mitra reads no tie to a contract yet, R002).
pub trait Harness {
    /// One turn in `folder`. An Err is a failure the harness cannot get
    /// past: the run stops.
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log>;
}

/// The harnesses of a factory, by kind.
#[derive(Clone, Default)]
pub struct Harnesses(pub HashMap<CoderKind, Rc<dyn Harness>>);

impl Coder {
    // mitra: implements Coder::work
    /// The turn, and what it cost: tokens as the harness counts them,
    /// seconds as the factory's clock does.
    pub fn work(&self, hs: &Harnesses, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<(Worked, Spent), Log> {
        let h = hs.0.get(&self.kind).ok_or_else(|| Log::of(format!("no harness for {:?} is set up", self.kind)))?;
        let start = Instant::now();
        let w = h.work(folder, turn, b, tools)?;
        let spent = Spent { tokens: w.tokens, seconds: start.elapsed().as_secs() as i64 };
        Ok((w, spent))
    }
}

/// One scripted turn of the fake: what it does in the folder, and what it
/// says. It also sees the brief and the tools, so tests can check them.
pub type Script = Box<dyn FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log>>;

/// The fake harness: plays the turns a test scripted, in order; once the
/// script is played, a turn changes nothing. Every brief it got is kept.
#[derive(Clone, Default)]
pub struct Fake {
    script: Rc<RefCell<VecDeque<Script>>>,
    briefs: Rc<RefCell<Vec<(Turn, Brief, Vec<Tool>)>>>,
}

impl Fake {
    pub fn new() -> Fake {
        Fake::default()
    }
    pub fn then(&self, s: impl FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log> + 'static) -> &Fake {
        self.script.borrow_mut().push_back(Box::new(s));
        self
    }
    /// Every turn it was asked to do, with its brief and its tools.
    pub fn briefs(&self) -> Vec<(Turn, Brief, Vec<Tool>)> {
        self.briefs.borrow().clone()
    }
}

impl Harness for Fake {
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log> {
        self.briefs.borrow_mut().push((turn, b.clone(), tools.to_vec()));
        let next = self.script.borrow_mut().pop_front();
        match next {
            Some(mut s) => s(folder, turn, b, tools),
            None => Ok(Worked::default()),
        }
    }
}

/// opencode, run once per turn: `opencode run <brief>` in the folder. The
/// agent's tools are written to a config of the turn's own (opencode reads
/// the file `OPENCODE_CONFIG` names); the model, keys and the rest are
/// opencode's own settings, not the factory's (answer 9).
///
/// NOT RUN YET: opencode is not installed where this was built. Tokens
/// are not read from its output yet: they count 0.
pub struct OpenCode {
    pub program: String,
}

impl OpenCode {
    /// The config of a turn: opencode's tool switches, from the agent's
    /// tools. The Mitra tool without the shell is a shell that may run
    /// `mitra` and nothing else (opencode's bash permissions; NOT RUN YET).
    pub fn config(tools: &[Tool]) -> String {
        let has = |t: Tool| tools.contains(&t);
        let only_mitra = has(Tool::Mitra) && !has(Tool::Shell);
        format!(
            "{{\"$schema\": \"https://opencode.ai/config.json\", \"tools\": {{\"write\": {e}, \"edit\": {e}, \"patch\": {e}, \"bash\": {s}, \"webfetch\": {w}}}{p}}}",
            e = has(Tool::Edit),
            s = has(Tool::Shell) || has(Tool::Mitra),
            w = has(Tool::Web),
            p = if only_mitra { ", \"permission\": {\"bash\": {\"*\": \"deny\", \"mitra *\": \"allow\"}}" } else { "" }
        )
    }
}

impl Harness for OpenCode {
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log> {
        let config = scratch("opencode.json");
        std::fs::write(&config, OpenCode::config(tools)).map_err(|e| Log::of(format!("cannot write opencode's config: {e}")))?;
        let ran = run_with(folder, &self.program, &["run", &b.0], &[("OPENCODE_CONFIG", config.to_str().unwrap_or_default())]);
        let _ = std::fs::remove_file(&config);
        if !ran.ok {
            return Err(Log::of(format!("opencode failed: {}", tail(&ran.err, 20))));
        }
        let said = ran.out.trim().to_string();
        Ok(Worked {
            reviews: if turn == Turn::Review { Reviews(said.clone()) } else { Reviews::default() },
            approved: turn == Turn::Review && approves(&said),
            tokens: 0,
            reasoning: Log::of(said),
        })
    }
}

/// Claude Code, run once per turn: `claude -p`, the brief on its input, in
/// the folder. It runs on whatever the user's `claude` is logged in with
/// (a Claude subscription, or an API key): the factory holds no key.
///
/// Each turn is shut in: no session kept, no user or project settings,
/// hooks or MCP servers (`--restricted --strict-mcp-config`), file tools
/// kept to the folder, and `dontAsk`: a tool the agent is not given is
/// denied, never asked for. Claude Code still lets read-only commands
/// (`ls`, `cat`, `echo`) run when it has a shell; the factory checks what
/// a turn changed, not what it read.
pub struct ClaudeCode {
    pub program: String,
    /// The model to use (`--model`); none: Claude Code's own default.
    pub model: Option<String>,
}

/// What the variables of a Claude Code session would tell a `claude` the
/// factory starts: taken away, so a factory run from inside Claude Code
/// starts a session of its own.
const NESTED: [&str; 2] = ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

impl ClaudeCode {
    /// The built-in tools a turn has (`--tools`), and those it may use
    /// without asking (`--allowedTools`): the rest are denied. Reading the
    /// files is always allowed.
    pub fn tools(tools: &[Tool]) -> (Vec<&'static str>, Vec<&'static str>) {
        let has = |t: Tool| tools.contains(&t);
        let mut given = vec!["Read", "Glob", "Grep"];
        let mut allowed = given.clone();
        if has(Tool::Edit) {
            given.extend(["Edit", "Write", "NotebookEdit"]);
            allowed.extend(["Edit", "Write", "NotebookEdit"]);
        }
        if has(Tool::Shell) {
            given.push("Bash");
            allowed.push("Bash");
        } else if has(Tool::Mitra) {
            given.push("Bash");
            allowed.push("Bash(mitra *)");
        }
        if has(Tool::Web) {
            given.extend(["WebFetch", "WebSearch"]);
            allowed.extend(["WebFetch", "WebSearch"]);
        }
        (given, allowed)
    }

    /// The command line of a turn; the brief goes on the input.
    pub fn args(&self, tools: &[Tool]) -> Vec<String> {
        let (given, allowed) = ClaudeCode::tools(tools);
        let mut a: Vec<String> = ["-p", "--output-format", "json", "--no-session-persistence", "--restricted", "--strict-mcp-config", "--permission-mode", "dontAsk"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        if let Some(m) = &self.model {
            a.extend(["--model".to_string(), m.clone()]);
        }
        a.extend(["--tools".to_string(), given.join(",")]);
        // Last: it takes every value after it.
        a.push("--allowedTools".to_string());
        a.extend(allowed.iter().map(|s| s.to_string()));
        a
    }

    /// What `--output-format json` says of a turn. Tokens are the input,
    /// output and cache writes: cache reads are left out, being re-reads
    /// of the same context at every step of the session (they are often
    /// ten times the rest and would spend a budget set in plain tokens).
    pub fn read(turn: Turn, out: &str) -> Result<Worked, Log> {
        let v: serde_json::Value = serde_json::from_str(out.trim()).map_err(|e| Log::of(format!("claude said no result it could read ({e}): {}", tail(out, 20))))?;
        let text = v["result"].as_str().unwrap_or_default().to_string();
        if v["is_error"].as_bool().unwrap_or(true) {
            return Err(Log::of(format!("claude failed ({}): {text}", v["subtype"].as_str().unwrap_or("no subtype"))));
        }
        let n = |k: &str| v["usage"][k].as_i64().unwrap_or(0);
        let denied: Vec<String> = v["permission_denials"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| format!("{} {}", d["tool_name"].as_str().unwrap_or("?"), d["tool_input"]["command"].as_str().unwrap_or("")).trim().to_string())
            .collect();
        let mut reasoning = vec![text.clone()];
        reasoning.push(format!(
            "(claude: {} steps, {:.4} USD at list price, {} denied{}{})",
            v["num_turns"].as_i64().unwrap_or(0),
            v["total_cost_usd"].as_f64().unwrap_or(0.0),
            denied.len(),
            if denied.is_empty() { "" } else { ": " },
            denied.join("; ")
        ));
        Ok(Worked {
            approved: turn == Turn::Review && approves(&text),
            reviews: if turn == Turn::Review { Reviews(text) } else { Reviews::default() },
            tokens: n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens"),
            reasoning: Log(reasoning),
        })
    }
}

impl Harness for ClaudeCode {
    fn work(&self, folder: &Path, turn: Turn, b: &Brief, tools: &[Tool]) -> Result<Worked, Log> {
        let args = self.args(tools);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = run_in(folder, &self.program, &refs, Call { unset: &NESTED, input: Some(&b.0), ..Call::default() });
        // A failed turn still says why on its output, when it got that far.
        match ClaudeCode::read(turn, &ran.out) {
            Err(l) if !ran.ok => Err(Log(l.0.into_iter().chain([format!("claude exited badly: {}", tail(&ran.err, 20))]).collect())),
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports Coder::tools_given
    #[test]
    fn opencode_gets_only_the_agents_tools() {
        let c = OpenCode::config(&[Tool::Mitra]);
        assert!(c.contains("\"edit\": false") && c.contains("\"bash\": true") && c.contains("\"webfetch\": false"));
        assert!(c.contains("\"mitra *\": \"allow\""), "the Mitra tool alone runs only mitra: {c}");
        let c = OpenCode::config(&[Tool::Edit, Tool::Web]);
        assert!(c.contains("\"edit\": true") && c.contains("\"bash\": false") && c.contains("\"webfetch\": true"));
        assert!(!OpenCode::config(&[Tool::Shell, Tool::Mitra]).contains("permission"));
    }

    // mitra: supports Coder::tools_given
    #[test]
    fn claude_code_gets_only_the_agents_tools() {
        let (given, allowed) = ClaudeCode::tools(&[Tool::Mitra]);
        assert_eq!(given, vec!["Read", "Glob", "Grep", "Bash"]);
        assert_eq!(allowed, vec!["Read", "Glob", "Grep", "Bash(mitra *)"]);
        let (given, allowed) = ClaudeCode::tools(&[Tool::Edit, Tool::Shell, Tool::Mitra]);
        assert!(given.contains(&"Edit") && allowed.contains(&"Bash") && !allowed.contains(&"Bash(mitra *)"));
        assert!(!given.contains(&"WebFetch"));
        let a = ClaudeCode { program: "claude".into(), model: Some("opus".into()) }.args(&[Tool::Edit]);
        let at = |s: &str| a.iter().position(|x| x == s).unwrap();
        assert_eq!(a[at("--permission-mode") + 1], "dontAsk");
        assert_eq!(a[at("--model") + 1], "opus");
        assert!(a.contains(&"--restricted".to_string()) && a.contains(&"--strict-mcp-config".to_string()));
        assert_eq!(a[at("--allowedTools")..].len(), 7, "the allowed tools come last: {a:?}");
    }

    #[test]
    fn claude_codes_result_is_read() {
        let out = r#"{"type":"result","subtype":"success","is_error":false,"num_turns":3,"result":"Done: both is a && b.","total_cost_usd":0.02,
            "usage":{"input_tokens":4,"cache_creation_input_tokens":2000,"cache_read_input_tokens":11000,"output_tokens":90},
            "permission_denials":[{"tool_name":"Bash","tool_input":{"command":"touch x"}}]}"#;
        let w = ClaudeCode::read(Turn::Review, out).unwrap();
        assert_eq!(w.tokens, 2094);
        assert_eq!(w.reviews, Reviews("Done: both is a && b.".into()));
        assert!(w.reasoning.0[1].contains("1 denied: Bash touch x"), "{:?}", w.reasoning);
        assert_eq!(ClaudeCode::read(Turn::Fix, out).unwrap().reviews, Reviews::default());
        let err = ClaudeCode::read(Turn::Fix, r#"{"is_error":true,"subtype":"success","result":"Not logged in · Please run /login"}"#).unwrap_err();
        assert!(err.0[0].contains("Please run /login"));
        assert!(ClaudeCode::read(Turn::Fix, "not json").is_err());
        assert!(!w.approved, "no verdict, no approval");
        let ok = out.replace("Done: both is a && b.", "Done: both is a && b.\\n\\n**VERDICT: approved**");
        assert!(ClaudeCode::read(Turn::Review, &ok).unwrap().approved);
        assert!(!ClaudeCode::read(Turn::Fix, &ok).unwrap().approved, "only a review approves");
    }

    #[test]
    fn a_reviews_verdict_is_read_from_its_last_line() {
        assert!(approves("fine.\nVERDICT: approved"));
        assert!(approves("fine.\n`VERDICT: Approved.`"));
        assert!(!approves("VERDICT: approved\nthen I found a bug\nVERDICT: changes needed"));
        assert!(!approves("VERDICT: not approved"));
        assert!(!approves("looks approved to me"));
    }
}
