//! The settings file, `factory.toml`: the factory's record (where to work,
//! the agents, the steps, the tests, the goal, the budgets) and the
//! environments' handles (the repository, the programs). Every number of
//! a run is here; none is in the code.

use crate::factory::{Factory, World};
use crate::registry::{Agent, Freedom, Prompt, Registry, Schedule, Tool, Turn};
use crate::tools::coder::{ClaudeCode, Coder, Harnesses, OpenCode};
use crate::tools::mitra::Mitra;
use crate::tools::tests::TestKit;
use crate::vocabulary::{Budget, Capability, CoderKind, Folder, Goal, Language};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// The repository to clone: a path or a URL.
    pub repository: String,
    /// The work folder.
    pub folder: PathBuf,
    /// The `mitra` program.
    #[serde(default = "mitra")]
    pub mitra: String,
    /// The `opencode` program.
    #[serde(default = "opencode")]
    pub opencode: String,
    /// The `claude` program (Claude Code), and the model it uses: none,
    /// Claude Code's own default.
    #[serde(default = "claude")]
    pub claude: String,
    pub claude_model: Option<String>,
    pub goal: GoalFile,
    pub budget: Budget2,
    pub tests: TestsFile,
    pub schedule: ScheduleFile,
    pub agents: HashMap<String, AgentFile>,
}

fn mitra() -> String {
    "mitra".into()
}
fn opencode() -> String {
    "opencode".into()
}
fn claude() -> String {
    "claude".into()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalFile {
    pub accept_assumed: bool,
    /// A review must approve the last change: true unless said otherwise.
    #[serde(default = "yes")]
    pub reviewed: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget2 {
    pub steps: i64,
    pub turns: i64,
    pub tokens: i64,
    pub seconds: i64,
    pub stall: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestsFile {
    pub language: String,
    pub capabilities: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleFile {
    pub first: Vec<String>,
    pub next: Vec<String>,
    /// Build a layer of the model a step: false unless said.
    #[serde(default)]
    pub layered: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentFile {
    pub harness: String,
    /// The prompt, or a file holding it (from the settings file's folder).
    pub prompt: Option<String>,
    pub prompt_file: Option<PathBuf>,
    pub tools: Vec<String>,
    /// May change the model: yes unless said (user, 2026-12-01).
    #[serde(default = "yes")]
    pub model: bool,
    pub code: bool,
    pub tests: bool,
    pub git: bool,
}

fn turn(s: &str) -> Result<Turn, String> {
    Ok(match s {
        "implement" => Turn::Implement,
        "review" => Turn::Review,
        "fix" => Turn::Fix,
        "refactor" => Turn::Refactor,
        "test" => Turn::Test,
        "prove" => Turn::Prove,
        _ => return Err(format!("unknown kind of turn `{s}`: implement, review, fix, refactor, test or prove")),
    })
}

fn tool(s: &str) -> Result<Tool, String> {
    Ok(match s {
        "edit" => Tool::Edit,
        "shell" => Tool::Shell,
        "web" => Tool::Web,
        "mitra" => Tool::Mitra,
        _ => return Err(format!("unknown tool `{s}`: edit, shell, web or mitra")),
    })
}

fn harness(s: &str) -> Result<CoderKind, String> {
    Ok(match s {
        "fake" => CoderKind::Fake,
        "opencode" => CoderKind::OpenCode,
        "claude" => CoderKind::ClaudeCode,
        _ => return Err(format!("unknown harness `{s}`: claude, opencode or fake")),
    })
}

impl File {
    pub fn read(path: &Path) -> Result<File, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The factory and its world. Every kind of turn must have its agent:
    /// one missing, or one unknown, is an error, never a default.
    pub fn factory(&self, base: &Path) -> Result<(Factory, World), String> {
        for name in self.agents.keys() {
            turn(name)?;
        }
        let agent = |name: &str| -> Result<Agent, String> {
            let a = self.agents.get(name).ok_or_else(|| format!("no agent for the `{name}` turn in [agents]"))?;
            let prompt = match (&a.prompt, &a.prompt_file) {
                (Some(p), None) => p.clone(),
                (None, Some(f)) => std::fs::read_to_string(base.join(f)).map_err(|e| format!("cannot read {}: {e}", f.display()))?,
                _ => return Err(format!("agent `{name}`: give `prompt` or `prompt_file`, one of them")),
            };
            Ok(Agent {
                coder: Coder { kind: harness(&a.harness)? },
                prompt: Prompt(prompt),
                tools: a.tools.iter().map(|t| tool(t)).collect::<Result<_, _>>()?,
                may: Freedom { model: a.model, code: a.code, tests: a.tests, git: a.git },
            })
        };
        let registry = Registry { implement: agent("implement")?, review: agent("review")?, fix: agent("fix")?, refactor: agent("refactor")?, test: agent("test")?, prove: agent("prove")? };
        let language = match self.tests.language.as_str() {
            "rust" => Language::Rust,
            l => return Err(format!("unknown language `{l}`: rust")),
        };
        let capabilities = self
            .tests
            .capabilities
            .iter()
            .map(|c| match c.as_str() {
                "rust-unit" => Ok(Capability::RustUnit),
                c => Err(format!("unknown test capability `{c}`: rust-unit")),
            })
            .collect::<Result<_, _>>()?;
        let b = &self.budget;
        let factory = Factory {
            folder: Folder(self.folder.clone()),
            registry,
            schedule: Schedule {
                first: self.schedule.first.iter().map(|t| turn(t)).collect::<Result<_, _>>()?,
                next: self.schedule.next.iter().map(|t| turn(t)).collect::<Result<_, _>>()?,
                layered: self.schedule.layered,
            },
            tests: TestKit { language, capabilities },
            goal: Goal { accept_assumed: self.goal.accept_assumed, reviewed: self.goal.reviewed },
            budget: Budget { steps: b.steps, turns: b.turns, tokens: b.tokens, seconds: b.seconds, stall: b.stall },
        };
        let mut harnesses = Harnesses::default();
        let mut programs = vec![];
        if self.agents.values().any(|a| a.harness == "opencode") {
            harnesses.0.insert(CoderKind::OpenCode, Rc::new(OpenCode { program: self.opencode.clone() }));
            programs.push(self.opencode.clone());
        }
        if self.agents.values().any(|a| a.harness == "claude") {
            harnesses.0.insert(CoderKind::ClaudeCode, Rc::new(ClaudeCode { program: self.claude.clone(), model: self.claude_model.clone() }));
            programs.push(self.claude.clone());
        }
        let world = World { repository: self.repository.clone(), mitra: Mitra { program: self.mitra.clone() }, harnesses, programs };
        Ok((factory, world))
    }
}
