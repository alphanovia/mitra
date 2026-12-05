//! The program (Factory::usage): its command line, its TOML settings and
//! its JSON report.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::factory::{Agent, Agents, Factory};
use crate::model::*;
use crate::tools::{Cargo, Harness, ProcCoder, ProcGit, ProcMachine, ProcMitra};

pub const USAGE: &str = "usage: mitra-factory --settings FILE --model DIR --entry FILE --at REV --output BRANCH [--ask TEXT | --ask-file FILE] [--report FILE]";

/// The command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub settings: PathBuf,
    pub model: PathBuf,
    pub entry: PathBuf,
    pub at: String,
    pub output: String,
    pub ask: Ask,
    pub report: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    None,
    Text(String),
    File(PathBuf),
}

pub fn args(v: &[String]) -> Result<Args, String> {
    let mut get = std::collections::HashMap::new();
    let mut i = 0;
    while i < v.len() {
        let k = v[i].as_str();
        let known = ["--settings", "--model", "--entry", "--at", "--output", "--ask", "--ask-file", "--report"];
        if !known.contains(&k) {
            return Err(format!("`{k}` is no option\n{USAGE}"));
        }
        let val = v.get(i + 1).ok_or(format!("{k} wants a value\n{USAGE}"))?;
        if get.insert(k, val.clone()).is_some() {
            return Err(format!("{k} is given twice\n{USAGE}"));
        }
        i += 2;
    }
    let need = |k: &str| get.get(k).cloned().ok_or(format!("{k} is missing\n{USAGE}"));
    let ask = match (get.get("--ask"), get.get("--ask-file")) {
        (Some(_), Some(_)) => return Err(format!("--ask and --ask-file exclude each other\n{USAGE}")),
        (Some(t), None) => Ask::Text(t.clone()),
        (None, Some(f)) => Ask::File(f.into()),
        (None, None) => Ask::None,
    };
    Ok(Args {
        settings: need("--settings")?.into(),
        model: need("--model")?.into(),
        entry: need("--entry")?.into(),
        at: need("--at")?,
        output: need("--output")?,
        ask,
        report: get.get("--report").map(PathBuf::from),
    })
}

/// A role's settings: its harness and its prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleSettings {
    pub coder: ProcCoder,
    pub prompt: Prompt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub repository: String,
    pub folder: PathBuf,
    pub mitra: PathBuf,
    pub budget: Budget,
    pub intuition: RoleSettings,
    pub search: RoleSettings,
    pub compress: RoleSettings,
}

pub fn settings(text: &str) -> Result<Settings, String> {
    let v: toml::Value = text.parse().map_err(|e| format!("settings: {e}"))?;
    let string = |t: &toml::Value, k: &str| t.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let need = |t: &toml::Value, k: &str| string(t, k).ok_or(format!("settings: `{k}` is missing"));
    let b = v.get("budget").ok_or("settings: [budget] is missing")?;
    let n = |k: &str| {
        b.get(k).and_then(|x| x.as_integer()).filter(|x| *x >= 0).map(|x| x as u64).ok_or(format!("settings: budget.{k} is missing"))
    };
    let role = |k: &str| -> Result<RoleSettings, String> {
        let r = v.get(k).ok_or(format!("settings: [{k}] is missing"))?;
        let harness = match need(r, "harness")?.as_str() {
            "claude" => Harness::Claude,
            "opencode" => Harness::Opencode,
            "command" => Harness::Command(need(r, "program").map_err(|e| format!("{e} in [{k}]"))?.into()),
            h => return Err(format!("settings: no harness `{h}` in [{k}]: claude, opencode or command")),
        };
        Ok(RoleSettings { coder: ProcCoder { harness, model: string(r, "model"), mitra: None }, prompt: Prompt(string(r, "prompt").unwrap_or_default()) })
    };
    Ok(Settings {
        repository: need(&v, "repository")?,
        folder: need(&v, "folder")?.into(),
        mitra: need(&v, "mitra")?.into(),
        budget: Budget { cycles: n("cycles")?, tokens: n("tokens")?, seconds: n("seconds")?, stall: n("stall")? },
        intuition: role("intuition")?,
        search: role("search")?,
        compress: role("compress")?,
    })
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
    }
}

/// The factory of the settings, its folder holding the model at `entry`.
pub fn factory(s: &Settings, entry: &Path) -> Factory {
    let mitra = absolute(&s.mitra);
    let agent = |r: &RoleSettings| Agent { coder: Box::new(ProcCoder { mitra: Some(mitra.clone()), ..r.coder.clone() }), prompt: r.prompt.clone() };
    Factory {
        folder: Folder { root: absolute(&s.folder), entry: entry.to_path_buf() },
        agents: Agents { intuition: agent(&s.intuition), search: agent(&s.search), compress: agent(&s.compress) },
        budget: s.budget,
        git: Box::new(ProcGit { repository: s.repository.clone() }),
        mitra: Box::new(ProcMitra { program: mitra.clone() }),
        build: Box::new(Cargo { mitra: Some(mitra.clone()) }),
        machine: Box::new(ProcMachine::new(mitra)),
    }
}

/// How a run stopped, in words: `Done`, `Failed(Git)`.
pub fn stop_name(s: Stop) -> String {
    format!("{s:?}")
}

/// The report as JSON.
pub fn json(r: &Result<Delivery, Report>) -> Value {
    let (branch, p) = match r {
        Ok(d) => (json!({ "name": d.branch.name, "from": d.branch.from.0, "tip": d.branch.tip.0 }), &d.report),
        Err(p) => (Value::Null, p),
    };
    json!({
        "branch": branch,
        "stop": stop_name(p.stop),
        "cycles": p.cycles,
        "spent": { "tokens": p.spent.tokens, "seconds": p.spent.seconds },
        "tests": { "run": p.tests.run, "failed": p.tests.failed },
        "tally": { "explained": p.tally.explained, "assumed": p.tally.assumed, "contradicted": p.tally.contradicted, "unsupported": p.tally.unsupported },
        "lost": p.lost.iter().map(|x| x.0.clone()).collect::<Vec<_>>(),
        "change": p.change.0,
        "log": p.log.0.lines().collect::<Vec<_>>(),
    })
}

/// The program: 0 when a branch is delivered, 1 when the run gave none,
/// 2 when it could not start.
pub fn main(v: &[String]) -> i32 {
    let start = || -> Result<(Args, Settings, Prompt), String> {
        let a = args(v)?;
        let text = fs::read_to_string(&a.settings).map_err(|e| format!("{}: {e}", a.settings.display()))?;
        let s = settings(&text)?;
        let ask = match &a.ask {
            Ask::None => String::new(),
            Ask::Text(t) => t.clone(),
            Ask::File(f) => fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?,
        };
        Ok((a, s, Prompt(ask)))
    };
    let (a, s, ask) = match start() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let q = Request {
        model: Model { root: absolute(&a.model), entry: a.entry.clone() },
        ask,
        at: Revision(a.at.clone()),
        output: Location(a.output.clone()),
    };
    let r = factory(&s, &a.entry).run(&q);
    let j = json(&r);
    let p = match &r {
        Ok(d) => &d.report,
        Err(p) => p,
    };
    println!("{}", p.log.0);
    println!("stop: {}", stop_name(p.stop));
    if let Some(f) = &a.report {
        if let Err(e) = fs::write(f, serde_json::to_string_pretty(&j).unwrap_or_default()) {
            eprintln!("{}: {e}", f.display());
        }
    }
    if r.is_ok() {
        0
    } else {
        1
    }
}
