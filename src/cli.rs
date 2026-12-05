//! The program (`Factory::usage`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::factory::{Agent, Agents, Factory};
use crate::model::*;
use crate::tools::{CargoBuild, Harness, HarnessCoder, RealGit, RealMachine, RealMitra};
use crate::world::AnyCoder;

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

/// A role's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleSettings {
    pub harness: Harness,
    pub model: Option<String>,
    pub prompt: String,
}

/// The settings file, as `factory.example.toml` shows it.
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

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    const FLAGS: [&str; 8] = ["--settings", "--model", "--entry", "--at", "--output", "--ask", "--ask-file", "--report"];
    let mut got: HashMap<&str, String> = HashMap::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let flag = FLAGS.iter().find(|f| **f == flag).ok_or_else(|| format!("`{flag}` is no option\n{USAGE}"))?;
        let value = it.next().ok_or_else(|| format!("{flag} wants a value\n{USAGE}"))?;
        if got.insert(flag, value.clone()).is_some() {
            return Err(format!("{flag} is given twice\n{USAGE}"));
        }
    }
    let need = |f: &str| got.get(f).cloned().ok_or_else(|| format!("{f} is missing\n{USAGE}"));
    let ask = match (got.get("--ask"), got.get("--ask-file")) {
        (Some(_), Some(_)) => return Err(format!("give --ask or --ask-file, not both\n{USAGE}")),
        (Some(a), None) => a.clone(),
        (None, Some(f)) => fs::read_to_string(f).map_err(|e| format!("cannot read --ask-file {f}: {e}"))?,
        (None, None) => String::new(),
    };
    Ok(Args {
        settings: need("--settings")?.into(),
        model: need("--model")?.into(),
        entry: need("--entry")?.into(),
        at: need("--at")?,
        output: need("--output")?,
        ask,
        report: got.get("--report").map(PathBuf::from),
    })
}

pub fn parse_settings(text: &str) -> Result<Settings, String> {
    let v: toml::Value = toml::from_str(text).map_err(|e| format!("the settings are no TOML: {e}"))?;
    let string = |v: &toml::Value, k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let need = |v: &toml::Value, k: &str| string(v, k).ok_or_else(|| format!("the settings lack `{k}`"));
    let b = v.get("budget").ok_or("the settings lack [budget]")?;
    let int = |k: &str| b.get(k).and_then(|x| x.as_integer()).ok_or_else(|| format!("the settings lack budget.{k}"));
    let role = |name: &str| -> Result<RoleSettings, String> {
        let r = v.get(name).ok_or_else(|| format!("the settings lack [{name}]"))?;
        let harness = match need(r, "harness")?.as_str() {
            "claude" => Harness::Claude,
            "opencode" => Harness::Opencode,
            "command" => Harness::Command(need(r, "program").map_err(|_| format!("[{name}] harness command wants a program"))?.into()),
            other => return Err(format!("[{name}] harness `{other}` is none of claude, opencode, command")),
        };
        Ok(RoleSettings { harness, model: string(r, "model"), prompt: string(r, "prompt").unwrap_or_default() })
    };
    Ok(Settings {
        repository: need(&v, "repository")?,
        folder: need(&v, "folder")?.into(),
        mitra: need(&v, "mitra")?.into(),
        budget: Budget { cycles: int("cycles")?, tokens: int("tokens")?, seconds: int("seconds")?, stall: int("stall")? },
        intuition: role("intuition")?,
        search: role("search")?,
        compress: role("compress")?,
    })
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().map_or_else(|_| p.to_path_buf(), |d| d.join(p)) }
}

/// The factory the settings describe, with the real tools.
pub fn factory(s: &Settings, entry: &Path) -> Factory {
    let agent = |r: &RoleSettings| Agent {
        coder: AnyCoder::new(HarnessCoder { harness: r.harness.clone(), model: r.model.clone() }),
        prompt: Prompt { text: r.prompt.clone() },
    };
    Factory {
        folder: Folder { root: absolute(&s.folder), repository: s.repository.clone(), entry: entry.to_path_buf() },
        agents: Agents { intuition: agent(&s.intuition), search: agent(&s.search), compress: agent(&s.compress) },
        budget: s.budget,
        git: Box::new(RealGit),
        mitra: Box::new(RealMitra { program: absolute(&s.mitra) }),
        build: Box::new(CargoBuild),
        machine: Box::new(RealMachine::new(absolute(&s.mitra), RealMachine::default_awake())),
    }
}

/// The report as JSON.
pub fn report_json(r: &Result<Delivery, Report>) -> Value {
    let (branch, report) = match r {
        Ok(d) => (json!({ "name": d.branch.name, "from": d.branch.from.hash, "tip": d.branch.tip.hash }), &d.report),
        Err(report) => (Value::Null, report),
    };
    let y = &report.tally;
    json!({
        "branch": branch,
        "stop": report.stop.name(),
        "cycles": report.cycles,
        "spent": { "tokens": report.spent.tokens, "seconds": report.spent.seconds },
        "tests": { "run": report.tests.run, "failed": report.tests.failed },
        "tally": { "explained": y.explained, "assumed": y.assumed, "contradicted": y.contradicted, "unsupported": y.unsupported },
        "lost": report.lost.iter().map(|p| p.text.clone()).collect::<Vec<_>>(),
        "change": report.change.text,
        "log": report.log.lines,
    })
}

/// The program: 0 with a branch, 1 without, 2 when asked wrong.
pub fn main_with(args: &[String]) -> i32 {
    let run = || -> Result<Result<Delivery, Report>, String> {
        let a = parse_args(args)?;
        let text = fs::read_to_string(&a.settings).map_err(|e| format!("cannot read {}: {e}", a.settings.display()))?;
        let f = factory(&parse_settings(&text)?, &a.entry);
        let q = Request {
            model: Model { dir: absolute(&a.model), entry: a.entry.clone() },
            ask: Prompt { text: a.ask.clone() },
            at: Revision::of(&a.at),
            output: Location { name: a.output.clone() },
        };
        let r = f.run(&q);
        drop(f); // the machine may sleep again
        if let Some(path) = &a.report {
            fs::write(path, serde_json::to_string_pretty(&report_json(&r)).unwrap())
                .map_err(|e| format!("cannot write the report {}: {e}", path.display()))?;
        }
        Ok(r)
    };
    match run() {
        Err(e) => {
            eprintln!("{e}");
            2
        }
        Ok(r) => {
            let report = match &r {
                Ok(d) => {
                    println!("branch {} at {}", d.branch.name, d.branch.tip.hash);
                    &d.report
                }
                Err(report) => {
                    println!("no branch");
                    report
                }
            };
            for line in &report.log.lines {
                println!("{line}");
            }
            println!(
                "stop {}; {} cycles, {} tokens, {} s; tests {}; mitra {}; {} promises lost",
                report.stop.name(),
                report.cycles,
                report.spent.tokens,
                report.spent.seconds,
                report.tests.counts(),
                report.tally.counts(),
                report.lost.len()
            );
            if r.is_ok() { 0 } else { 1 }
        }
    }
}
