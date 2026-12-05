//! The `mitra-factory` program (Factory::usage):
//!
//! mitra-factory --settings FILE --model DIR --entry FILE --at REV
//!   --output BRANCH [--ask TEXT | --ask-file FILE] [--report FILE]

use crate::factory::{Agent, Agents, AnyCoder, Factory};
use crate::model::*;
use crate::tools::{Cargo, Harness, Kind, RealGit, RealMachine, RealMitra};
use crate::world;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: mitra-factory --settings FILE --model DIR --entry FILE --at REV --output BRANCH [--ask TEXT | --ask-file FILE] [--report FILE]";

/// What the command line asks.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub settings: PathBuf,
    pub model: PathBuf,
    pub entry: String,
    pub at: String,
    pub output: String,
    pub ask: String,
    pub report: Option<PathBuf>,
}

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let (mut settings, mut model, mut entry, mut at, mut output) = (None, None, None, None, None);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).cloned().ok_or(format!("{} needs a value\n{USAGE}", args[i]))?;
        match args[i].as_str() {
            "--settings" => settings = Some(v),
            "--model" => model = Some(v),
            "--entry" => entry = Some(v),
            "--at" => at = Some(v),
            "--output" => output = Some(v),
            "--ask" => a.ask = v,
            "--ask-file" => a.ask = std::fs::read_to_string(&v).map_err(|e| format!("cannot read {v}: {e}"))?,
            "--report" => a.report = Some(v.into()),
            o => return Err(format!("`{o}` is no option\n{USAGE}")),
        }
        i += 2;
    }
    let need = |o: Option<String>, n: &str| o.ok_or(format!("{n} is missing\n{USAGE}"));
    a.settings = need(settings, "--settings")?.into();
    a.model = need(model, "--model")?.into();
    a.entry = need(entry, "--entry")?;
    a.at = need(at, "--at")?;
    a.output = need(output, "--output")?;
    Ok(a)
}

/// A role's settings: its harness, model and prompt.
#[derive(Debug, PartialEq, Eq)]
pub struct Role {
    pub harness: Kind,
    pub program: String,
    pub model: Option<String>,
    pub prompt: String,
}

/// The settings file, as factory.example.toml shows.
#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    pub repository: String,
    pub folder: PathBuf,
    pub mitra: String,
    pub budget: Budget,
    pub intuition: Role,
    pub search: Role,
    pub compress: Role,
}

pub fn read_settings(text: &str) -> Result<Settings, String> {
    let v: toml::Value = toml::from_str(text).map_err(|e| format!("settings: {e}"))?;
    let s = |t: &toml::Value, k: &str| t.get(k).and_then(|x| x.as_str()).map(String::from).ok_or(format!("settings: `{k}` is missing"));
    let n = |k: &str| v.get("budget").and_then(|b| b.get(k)).and_then(|x| x.as_integer()).ok_or(format!("settings: `budget.{k}` is missing"));
    let role = |name: &str| -> Result<Role, String> {
        let r = v.get(name).ok_or(format!("settings: `[{name}]` is missing"))?;
        let (harness, program) = match s(r, "harness")?.as_str() {
            "claude" => (Kind::Claude, "claude".to_string()),
            "opencode" => (Kind::Opencode, "opencode".to_string()),
            "command" => (Kind::Command, s(r, "program")?),
            h => return Err(format!("settings: harness `{h}` is none of claude, opencode, command")),
        };
        Ok(Role { harness, program, model: s(r, "model").ok(), prompt: s(r, "prompt").unwrap_or_default() })
    };
    Ok(Settings {
        repository: s(&v, "repository")?,
        folder: s(&v, "folder")?.into(),
        mitra: s(&v, "mitra")?,
        budget: Budget { cycles: n("cycles")?, tokens: n("tokens")?, seconds: n("seconds")?, stall: n("stall")? },
        intuition: role("intuition")?,
        search: role("search")?,
        compress: role("compress")?,
    })
}

/// The model in a folder: its `.mitra` files and `mitra.toml`.
pub fn read_model(dir: &Path, entry: &str) -> Model {
    let (model, _) = world::read_folder(&Folder { path: dir.to_path_buf(), entry: entry.into() });
    model
}

/// The factory the settings describe, with the real tools.
pub fn factory(s: &Settings, entry: &str) -> Factory {
    let folder = Folder { path: s.folder.clone(), entry: entry.into() };
    let agent = |r: &Role| Agent {
        coder: AnyCoder { harness: Box::new(Harness { kind: r.harness.clone(), program: r.program.clone(), model: r.model.clone() }) },
        prompt: Prompt { text: r.prompt.clone() },
    };
    Factory {
        agents: Agents { intuition: agent(&s.intuition), search: agent(&s.search), compress: agent(&s.compress) },
        budget: s.budget,
        git: Box::new(RealGit { repository: s.repository.clone() }),
        mitra: Box::new(RealMitra { program: s.mitra.clone(), folder: folder.clone() }),
        build: Box::new(Cargo { program: "cargo".into(), folder: folder.clone() }),
        machine: Box::new(RealMachine::new("cargo", &s.mitra)),
        folder,
    }
}

/// The report as JSON.
pub fn report_json(branch: Option<&Branch>, r: &Report) -> Value {
    json!({
        "branch": branch.map(|b| json!({ "name": b.name, "from": b.from.hash, "tip": b.tip.hash })),
        "stop": r.stop.to_string(),
        "cycles": r.cycles,
        "spent": { "tokens": r.spent.tokens, "seconds": r.spent.seconds },
        "tests": { "run": r.tests.run, "failed": r.tests.failed },
        "tally": { "explained": r.tally.explained, "assumed": r.tally.assumed, "contradicted": r.tally.contradicted, "unsupported": r.tally.unsupported },
        "lost": r.lost.iter().map(|p| p.text.clone()).collect::<Vec<_>>(),
        "change": r.change.text,
        "log": r.log.lines,
    })
}

/// The program: 0 when a branch is delivered, 1 when not, 2 on a bad
/// command line or settings.
pub fn main_with(args: &[String]) -> i32 {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let s = match std::fs::read_to_string(&a.settings).map_err(|e| format!("cannot read {}: {e}", a.settings.display())).and_then(|t| read_settings(&t)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let q = Request {
        model: read_model(&a.model, &a.entry),
        ask: Prompt { text: a.ask.clone() },
        at: Revision { hash: a.at.clone() },
        output: Location { name: a.output.clone() },
    };
    let f = factory(&s, &a.entry);
    let result = f.run(&q);
    drop(f); // the run ended: the machine may sleep
    let (branch, report) = match &result {
        Ok(d) => (Some(&d.branch), &d.report),
        Err(r) => (None, r),
    };
    for l in &report.log.lines {
        println!("{l}");
    }
    println!("stop: {}", report.stop);
    if let Some(p) = &a.report {
        let text = serde_json::to_string_pretty(&report_json(branch, report)).unwrap_or_default();
        if let Err(e) = std::fs::write(p, text) {
            eprintln!("cannot write {}: {e}", p.display());
        }
    }
    if result.is_ok() {
        0
    } else {
        1
    }
}
