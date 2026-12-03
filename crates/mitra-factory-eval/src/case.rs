//! A test model and what must happen (`cases/<name>/case.toml`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub cycles: i64,
    pub tokens: i64,
    pub seconds: i64,
    pub stall: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub stop: Option<Vec<String>>,
    pub sessions_max: Option<i64>,
    pub tokens_max: Option<i64>,
    #[serde(default)]
    pub log_mentions: Vec<String>,
    #[serde(default)]
    pub absent: Vec<String>,
    pub hidden_min: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    #[serde(default)]
    pub about: String,
    pub entry: String,
    #[serde(default = "free")]
    pub tier: String,
    pub hidden: Option<String>,
    pub ask: Option<String>,
    pub budget: Option<Budget>,
    #[serde(default)]
    pub expect: Expect,
    /// The case's name (its folder's), and its folder: not in the file.
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub dir: PathBuf,
}

fn free() -> String {
    "free".into()
}

impl Case {
    pub fn parse(name: &str, dir: &Path, text: &str) -> Result<Case, String> {
        let mut c: Case = toml::from_str(text).map_err(|e| format!("case {name}: {e}"))?;
        if c.tier != "free" && c.tier != "paid" {
            return Err(format!("case {name}: tier is free or paid, not `{}`", c.tier));
        }
        c.name = name.to_string();
        c.dir = dir.to_path_buf();
        Ok(c)
    }

    pub fn read(dir: &Path) -> Result<Case, String> {
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = std::fs::read_to_string(dir.join("case.toml")).map_err(|e| format!("case {name}: {e}"))?;
        Case::parse(&name, dir, &text)
    }

    /// The cases under a folder, by name.
    pub fn all(cases: &Path) -> Result<Vec<Case>, String> {
        let mut out = vec![];
        let entries = std::fs::read_dir(cases).map_err(|e| format!("cannot read {}: {e}", cases.display()))?;
        for e in entries.flatten() {
            if e.path().join("case.toml").exists() {
                out.push(Case::read(&e.path())?);
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub fn model(&self) -> PathBuf {
        self.dir.join("model")
    }
}
