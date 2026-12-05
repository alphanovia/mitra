//! The program `mitra-factory`: its arguments, its settings (as
//! factory.example.toml shows) and its JSON report (Factory::usage).

use crate::factory::{Agent, Agents, Factory};
use crate::model::*;
use crate::tools::{Harness, ProcBuild, ProcCoder, ProcGit, ProcMachine, ProcMitra};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: mitra-factory --settings FILE --model DIR --entry FILE --at REV --output BRANCH [--ask TEXT | --ask-file FILE] [--report FILE]";

/// The command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub settings: PathBuf,
    pub model: PathBuf,
    pub entry: PathBuf,
    pub at: String,
    pub output: String,
    pub ask: String,
    pub report: Option<PathBuf>,
}

pub fn args(argv: &[String]) -> Result<Args, String> {
    let mut get = std::collections::HashMap::new();
    let mut it = argv.iter();
    while let Some(k) = it.next() {
        let key = k.strip_prefix("--").ok_or_else(|| format!("{k}: not an option\n{USAGE}"))?;
        if !matches!(key, "settings" | "model" | "entry" | "at" | "output" | "ask" | "ask-file" | "report") {
            return Err(format!("--{key}: no such option\n{USAGE}"));
        }
        let v = it.next().ok_or_else(|| format!("--{key} wants a value\n{USAGE}"))?;
        if get.insert(key, v.clone()).is_some() {
            return Err(format!("--{key} given twice\n{USAGE}"));
        }
    }
    let need = |k: &str| get.get(k).cloned().ok_or_else(|| format!("--{k} is missing\n{USAGE}"));
    let ask = match (get.get("ask"), get.get("ask-file")) {
        (Some(_), Some(_)) => return Err(format!("--ask or --ask-file, not both\n{USAGE}")),
        (Some(a), None) => a.clone(),
        (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| format!("--ask-file {f}: {e}"))?,
        (None, None) => String::new(),
    };
    Ok(Args {
        settings: need("settings")?.into(),
        model: need("model")?.into(),
        entry: need("entry")?.into(),
        at: need("at")?,
        output: need("output")?,
        ask,
        report: get.get("report").map(PathBuf::from),
    })
}

/// A role's settings.
#[derive(Clone, Debug)]
pub struct RoleSettings {
    pub coder: ProcCoder,
    pub prompt: String,
}

/// The settings file.
#[derive(Clone, Debug)]
pub struct Settings {
    pub repository: PathBuf,
    pub folder: PathBuf,
    pub mitra: PathBuf,
    pub budget: Budget,
    pub intuition: RoleSettings,
    pub search: RoleSettings,
    pub compress: RoleSettings,
}

pub fn settings(text: &str) -> Result<Settings, String> {
    let t: toml::Table = text.parse().map_err(|e| format!("settings: {e}"))?;
    let path = |k: &str| t.get(k).and_then(|v| v.as_str()).map(PathBuf::from).ok_or_else(|| format!("settings: `{k}` is missing"));
    let b = t.get("budget").and_then(|v| v.as_table()).ok_or("settings: [budget] is missing")?;
    let n = |k: &str| {
        b.get(k).and_then(|v| v.as_integer()).filter(|n| *n >= 0).map(|n| n as u64).ok_or_else(|| format!("settings: budget.{k} is missing"))
    };
    let role = |name: &str| -> Result<RoleSettings, String> {
        let r = t.get(name).and_then(|v| v.as_table()).ok_or_else(|| format!("settings: [{name}] is missing"))?;
        let s = |k: &str| r.get(k).and_then(|v| v.as_str()).map(String::from);
        let harness = match s("harness").as_deref() {
            Some("claude") => Harness::Claude,
            Some("opencode") => Harness::Opencode,
            Some("command") => Harness::Command(s("program").ok_or_else(|| format!("settings: {name}.program is missing"))?.into()),
            other => return Err(format!("settings: {name}.harness is {other:?}: claude, opencode or command")),
        };
        Ok(RoleSettings { coder: ProcCoder { harness, model: s("model") }, prompt: s("prompt").unwrap_or_default() })
    };
    Ok(Settings {
        repository: path("repository")?,
        folder: path("folder")?,
        mitra: path("mitra")?,
        budget: Budget { cycles: n("cycles")?, tokens: n("tokens")?, seconds: n("seconds")?, stall: n("stall")? },
        intuition: role("intuition")?,
        search: role("search")?,
        compress: role("compress")?,
    })
}

/// The factory the settings describe, its tools real.
pub fn factory(s: &Settings, entry: &Path) -> Factory {
    let agent = |r: &RoleSettings| Agent { coder: Box::new(r.coder.clone()), prompt: Prompt(r.prompt.clone()) };
    Factory {
        folder: Folder { path: s.folder.clone(), entry: entry.to_path_buf() },
        agents: Agents { intuition: agent(&s.intuition), search: agent(&s.search), compress: agent(&s.compress) },
        budget: s.budget,
        git: Box::new(ProcGit { repository: s.repository.clone() }),
        mitra: Box::new(ProcMitra { program: s.mitra.clone() }),
        build: Box::new(ProcBuild),
        machine: Box::new(ProcMachine::new(s.mitra.clone())),
    }
}

pub fn request(a: &Args) -> Request {
    Request {
        model: Model(a.model.join(&a.entry).display().to_string()),
        ask: Prompt(a.ask.clone()),
        at: Revision(a.at.clone()),
        output: Location(a.output.clone()),
    }
}

fn stop_name(s: Stop) -> String {
    match s {
        Stop::Failed(f) => format!("Failed({f:?})"),
        s => format!("{s:?}"),
    }
}

/// The report as JSON.
pub fn report_json(r: &Result<Delivery, Report>) -> Value {
    let (branch, rep) = match r {
        Ok(d) => (json!({ "name": d.branch.name, "from": d.branch.from.0, "tip": d.branch.tip.0 }), &d.report),
        Err(rep) => (Value::Null, rep),
    };
    json!({
        "branch": branch,
        "stop": stop_name(rep.stop),
        "cycles": rep.cycles,
        "spent": { "tokens": rep.spent.tokens, "seconds": rep.spent.seconds },
        "tests": { "run": rep.tests.run, "failed": rep.tests.failed },
        "tally": { "explained": rep.tally.explained, "assumed": rep.tally.assumed, "contradicted": rep.tally.contradicted, "unsupported": rep.tally.unsupported },
        "input": rep.input.0,
        "output": rep.output.0,
        "lost": rep.lost.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
        "change": rep.change.0,
        "log": rep.log.lines(),
    })
}

/// The report for a person: the stop, the cost, the verdicts, the lost
/// promises and the log.
pub fn report_text(r: &Result<Delivery, Report>) -> String {
    let (branch, rep) = match r {
        Ok(d) => (format!("branch {} ({}..{})", d.branch.name, d.branch.from.0, d.branch.tip.0), &d.report),
        Err(rep) => ("no branch".to_string(), rep),
    };
    let mut s = format!(
        "{branch}\nstop {} after {} cycles; {} tokens, {} s\ntests {} run, {} failed; mitra {} explained, {} assumed, {} contradicted, {} unsupported\n",
        stop_name(rep.stop), rep.cycles, rep.spent.tokens, rep.spent.seconds, rep.tests.run, rep.tests.failed,
        rep.tally.explained, rep.tally.assumed, rep.tally.contradicted, rep.tally.unsupported
    );
    for p in &rep.lost {
        s.push_str(&format!("lost: {}\n", p.0));
    }
    s.push_str(&rep.log.0);
    s.push('\n');
    s
}

/// The program: the run, its report on the output and, asked, as JSON.
/// 0: a branch; 1: a run with no branch; 2: a bad command line or settings.
pub fn main(argv: &[String]) -> i32 {
    let a = match args(argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let s = match std::fs::read_to_string(&a.settings).map_err(|e| format!("{}: {e}", a.settings.display())).and_then(|t| settings(&t)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let r = factory(&s, &a.entry).run(&request(&a));
    print!("{}", report_text(&r));
    if let Some(p) = &a.report {
        let text = serde_json::to_string_pretty(&report_json(&r)).unwrap_or_default();
        if let Err(e) = std::fs::write(p, text + "\n") {
            eprintln!("--report {}: {e}", p.display());
        }
    }
    if r.is_ok() { 0 } else { 1 }
}
