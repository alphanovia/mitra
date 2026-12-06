//! The settings file: the factory's record (the work folder, the three
//! roles, the budget) and the programs it runs. Every number of a run is
//! here, none in the code.

use crate::build::Cargo;
use crate::coder::{Harness, HarnessCoder};
use crate::factory::{Agent, Agents, Factory};
use crate::git::GitCli;
use crate::machine::Host;
use crate::mitra::MitraCli;
use crate::vocabulary::{Budget, Folder, Prompt};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// The repository to clone: a path or a URL.
    pub repository: String,
    /// The work folder: made by the factory, it must not hold anything.
    pub folder: PathBuf,
    /// Where the model and the build go in the repository ("" its root).
    #[serde(default)]
    pub model_root: String,
    #[serde(default)]
    pub build_root: String,
    /// The `mitra` program.
    #[serde(default = "mitra")]
    pub mitra: String,
    /// The build's static checks: shell commands run in the build's
    /// folder after the tests; each that fails blocks done.
    #[serde(default = "crate::build::checks")]
    pub checks: Vec<String>,
    pub budget: BudgetFile,
    pub intuition: AgentFile,
    pub search: AgentFile,
    pub compress: AgentFile,
}

fn mitra() -> String {
    "mitra".into()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetFile {
    pub cycles: i64,
    pub tokens: i64,
    pub seconds: i64,
    pub stall: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentFile {
    /// `claude`, `opencode` or `command` (a program: the brief on its
    /// input, its answer on its output).
    pub harness: String,
    /// The harness's program: by default, its name.
    pub program: Option<String>,
    /// The model it runs: by default, the harness's own.
    pub model: Option<String>,
    /// The role's own instructions, or a file holding them (from the
    /// settings file's folder).
    pub prompt: Option<String>,
    pub prompt_file: Option<PathBuf>,
}

impl File {
    pub fn read(path: &Path) -> Result<File, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn factory(&self, base: &Path) -> Result<Factory, String> {
        let agent = |name: &str, a: &AgentFile| -> Result<Agent, String> {
            let prompt = match (&a.prompt, &a.prompt_file) {
                (Some(p), None) => p.clone(),
                (None, Some(f)) => std::fs::read_to_string(base.join(f)).map_err(|e| format!("cannot read {}: {e}", f.display()))?,
                _ => return Err(format!("[{name}]: give `prompt` or `prompt_file`, one of them")),
            };
            let program = a.program.clone().unwrap_or_else(|| a.harness.clone());
            let harness = match a.harness.as_str() {
                "claude" => Harness::Claude { program, model: a.model.clone() },
                "opencode" => Harness::OpenCode { program, model: a.model.clone() },
                "command" => Harness::Command { program },
                h => return Err(format!("[{name}]: unknown harness `{h}`: claude, opencode or command")),
            };
            Ok(Agent { coder: Rc::new(HarnessCoder { harness }), prompt: Prompt(prompt) })
        };
        let b = &self.budget;
        if [b.cycles, b.tokens, b.seconds, b.stall].iter().any(|n| *n < 0) {
            return Err(format!("[budget]: no number may be below zero: {} cycles, {} tokens, {} seconds, stall {}", b.cycles, b.tokens, b.seconds, b.stall));
        }
        Ok(Factory {
            folder: Folder {
                path: self.folder.clone(),
                repository: self.repository.clone(),
                model_root: self.model_root.clone(),
                build_root: self.build_root.clone(),
            },
            agents: Agents {
                intuition: agent("intuition", &self.intuition)?,
                search: agent("search", &self.search)?,
                compress: agent("compress", &self.compress)?,
            },
            budget: Budget { cycles: b.cycles, tokens: b.tokens, seconds: b.seconds, stall: b.stall },
            git: Box::new(GitCli),
            mitra: Box::new(MitraCli { program: self.mitra.clone() }),
            build: Box::new(Cargo { checks: self.checks.clone() }),
            machine: Box::new(Host { mitra: self.mitra.clone(), checks: self.checks.clone() }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports Budget::Budget::counted
    #[test]
    fn the_example_settings_read() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml");
        let f = File::read(&path).unwrap().factory(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert!(f.budget.cycles > 0);
        assert_eq!(f.agents.search.coder.name(), "claude");
        let text = std::fs::read_to_string(&path).unwrap().replace("stall = 2", "stall = -1");
        let bad: File = toml::from_str(&text).unwrap();
        assert!(bad.factory(Path::new(".")).err().unwrap().contains("below zero"));
    }
}
