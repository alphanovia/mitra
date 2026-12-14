//! The factory's `report.json`, as its contract says (README.md).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub from: String,
    pub tip: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Spent {
    pub tokens: i64,
    pub seconds: i64,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Tests {
    pub run: i64,
    pub failed: i64,
    /// The static checks that failed. None in a report written before
    /// the factory ran them: unknown, never read as 0.
    #[serde(default)]
    pub lint: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Tally {
    pub explained: i64,
    pub assumed: i64,
    pub contradicted: i64,
    pub unsupported: i64,
    /// What no measured run of the built program gave: end-to-end
    /// examples and evaluation tests. None in a report written before the
    /// factory counted them: unknown, never read as 0.
    #[serde(default)]
    pub unmeasured: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Report {
    pub branch: Option<Branch>,
    pub stop: String,
    pub cycles: i64,
    pub spent: Spent,
    pub tests: Tests,
    pub tally: Tally,
    pub lost: Vec<String>,
    pub change: String,
    pub log: Vec<String>,
}

impl Report {
    pub fn read(path: &std::path::Path) -> Result<Report, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: not a report: {e}", path.display()))
    }

    /// The log's session lines: those that start `cycle N Role:`.
    // mitra: implements FactoryEval::sessions
    pub fn sessions(&self) -> Vec<Session> {
        self.log.iter().filter_map(|l| session(l)).collect()
    }
}

/// One session's log line, read: `cycle N Role: T tokens, S s; ...`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub cycle: i64,
    pub role: String,
    pub tokens: i64,
    pub seconds: i64,
}

pub fn session(line: &str) -> Option<Session> {
    let rest = line.strip_prefix("cycle ")?;
    let (cycle, rest) = rest.split_once(' ')?;
    let (role, rest) = rest.split_once(": ")?;
    let (tokens, rest) = rest.split_once(" tokens, ")?;
    let (seconds, _) = rest.split_once(" s")?;
    Some(Session { cycle: cycle.parse().ok()?, role: role.to_string(), tokens: tokens.trim().parse().ok()?, seconds: seconds.trim().parse().ok()? })
}
