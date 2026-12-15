//! The runner: each factory on each case, each run in a repository of its
//! own; then the checks, the expectations, the hidden checks and, when
//! asked, the comparison; a result per run and a scorecard.

use crate::case::{Budget, Case};
use crate::check::{self, Check, Hidden};
use crate::compare::{compare, Compared};
use crate::report::Report;
use crate::{git, run, tail};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The branch every run's output goes to.
pub const OUTPUT: &str = "factory/eval";

pub struct Options {
    /// Each factory by its name, and its binary.
    pub factories: Vec<(String, PathBuf)>,
    pub settings: PathBuf,
    pub out: PathBuf,
    pub cases: PathBuf,
    /// The hidden checks' folder: `hidden/` beside `cases/` by default.
    pub hidden: PathBuf,
    pub only: Vec<String>,
    /// free, paid or all.
    pub tier: String,
    pub runs: usize,
    pub mitra: Option<String>,
    pub compare: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub factory: String,
    pub case: String,
    pub run: usize,
    pub about: String,
    pub report: Option<Report>,
    pub checks: Vec<Check>,
    pub expect: Vec<Check>,
    pub hidden: Option<Hidden>,
    pub compare: Option<Compared>,
    /// What went wrong before any check: the factory gave no report.
    pub error: Option<String>,
    pub pass: bool,
}

impl Outcome {
    pub fn warnings(&self) -> usize {
        self.checks.iter().filter(|c| c.warning).count()
    }
}

/// The settings for one run: the template with the repository, the work
/// folder, the roots, `mitra` and the case's budget put in.
pub fn settings(template: &str, repo: &Path, work: &Path, mitra: Option<&str>, budget: Option<Budget>) -> Result<String, String> {
    let mut v: toml::Table = toml::from_str(template).map_err(|e| format!("the settings template: {e}"))?;
    v.insert("repository".into(), toml::Value::String(repo.to_string_lossy().into_owned()));
    v.insert("folder".into(), toml::Value::String(work.to_string_lossy().into_owned()));
    v.insert("model_root".into(), toml::Value::String("model".into()));
    v.insert("build_root".into(), toml::Value::String(String::new()));
    if let Some(m) = mitra {
        v.insert("mitra".into(), toml::Value::String(m.into()));
    }
    if let Some(b) = budget {
        let t: toml::Table = [("cycles", b.cycles), ("tokens", b.tokens), ("seconds", b.seconds), ("stall", b.stall)]
            .into_iter()
            .map(|(k, n)| (k.to_string(), toml::Value::Integer(n)))
            .collect();
        v.insert("budget".into(), toml::Value::Table(t));
    }
    toml::to_string(&v).map_err(|e| e.to_string())
}

/// The budget a settings text holds.
pub fn budget_of(settings: &str) -> Option<Budget> {
    let v: toml::Table = toml::from_str(settings).ok()?;
    v.get("budget")?.clone().try_into().ok()
}

/// A repository with one commit, a README: where the factory starts.
fn origin(repo: &Path) -> Result<String, String> {
    std::fs::create_dir_all(repo).map_err(|e| e.to_string())?;
    let step = |args: &[&str]| -> Result<String, String> {
        let r = git(repo, args);
        if r.ok {
            Ok(r.out.trim().to_string())
        } else {
            Err(format!("git {args:?}: {}", tail(&r.err, 5)))
        }
    };
    step(&["init", "--quiet", "-b", "main"])?;
    std::fs::write(repo.join("README.md"), "A test of the factory.\n").map_err(|e| e.to_string())?;
    step(&["add", "-A"])?;
    step(&["commit", "--quiet", "-m", "start"])?;
    step(&["rev-parse", "HEAD"])
}

/// The factory binary `bin` run on the case's model, with the settings
/// file, from revision `at` of the work repository: the report it wrote
/// at `report`, or why there is none (with the end of what it said).
// mitra: implements Binary::run
pub fn play(bin: &Path, settings: &Path, c: &Case, at: String, report: &Path, dir: &Path) -> Result<Report, String> {
    let mut args: Vec<String> = vec![
        "--settings".into(),
        settings.to_string_lossy().into_owned(),
        "--model".into(),
        c.model().to_string_lossy().into_owned(),
        "--entry".into(),
        c.entry.clone(),
        "--at".into(),
        at,
        "--output".into(),
        OUTPUT.into(),
        "--report".into(),
        report.to_string_lossy().into_owned(),
    ];
    if let Some(a) = &c.ask {
        args.extend(["--ask".into(), a.clone()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = run(dir, &bin.to_string_lossy(), &refs);
    let _ = std::fs::write(dir.join("factory.out"), format!("{}\n--- stderr\n{}", ran.out, ran.err));
    Report::read(report).map_err(|e| format!("{e}; the factory said: {}", tail(&format!("{}{}", ran.out, ran.err), 10)))
}

/// One factory on one case, once, in `dir` (made here, empty).
pub fn one(o: &Options, name: &str, bin: &Path, c: &Case, n: usize, dir: &Path) -> Outcome {
    let mut out = Outcome {
        factory: name.into(),
        case: c.name.clone(),
        run: n,
        about: c.about.clone(),
        report: None,
        checks: vec![],
        expect: vec![],
        hidden: None,
        compare: None,
        error: None,
        pass: false,
    };
    let _ = std::fs::remove_dir_all(dir);
    let (repo, work, tip, report) = (dir.join("repo"), dir.join("work"), dir.join("tip"), dir.join("report.json"));
    let at = match origin(&repo) {
        Ok(at) => at,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };
    let template = match std::fs::read_to_string(&o.settings) {
        Ok(t) => t,
        Err(e) => {
            out.error = Some(format!("cannot read {}: {e}", o.settings.display()));
            return out;
        }
    };
    let text = match settings(&template, &repo, &work, o.mitra.as_deref(), c.budget) {
        Ok(t) => t,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };
    let file = dir.join("settings.toml");
    if let Err(e) = std::fs::write(&file, &text) {
        out.error = Some(e.to_string());
        return out;
    }
    let r = match play(bin, &file, c, at, &report, dir) {
        Ok(r) => r,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };
    let mitra = o.mitra.clone().unwrap_or_else(|| "mitra".into());
    let at = check::Run { work: &work, model_root: "model", entry: Some(&c.entry), mitra: &mitra, budget: budget_of(&text) };
    out.checks = check::check(&r, &at, &tip);
    let has_tip = r.branch.is_some() && tip.exists();
    if let Some(h) = &c.hidden {
        out.hidden = Some(if has_tip {
            check::hidden(&o.hidden.join(h).join("acceptance.sh"), &tip)
        } else {
            Hidden { passed: 0, failed: 0, built: false, said: "no branch".into() }
        });
    }
    out.expect = check::expect(c, &r, has_tip.then_some(tip.as_path()), out.hidden.as_ref());
    if let (Some(claude), true) = (&o.compare, has_tip && !r.change.trim().is_empty()) {
        out.compare = Some(compare(&c.model(), &tip.join("model"), claude).unwrap_or_else(|e| Compared { verdict: "unknown".into(), text: e, tokens: 0 }));
    }
    out.pass = out.checks.iter().all(|c| c.ok) && out.expect.iter().all(|c| c.ok);
    out.report = Some(r);
    out
}

/// Every factory on every case the options choose, `runs` times each.
pub fn all(o: &Options) -> Result<Vec<Outcome>, String> {
    let cases: Vec<Case> =
        Case::all(&o.cases)?.into_iter().filter(|c| o.only.is_empty() || o.only.contains(&c.name)).filter(|c| o.tier == "all" || c.tier == o.tier).collect();
    if cases.is_empty() {
        return Err(format!("no case to run under {} (tier {}, only {:?})", o.cases.display(), o.tier, o.only));
    }
    let mut outcomes = vec![];
    for c in &cases {
        for n in 1..=o.runs {
            for (name, bin) in &o.factories {
                let dir = o.out.join(name).join(&c.name).join(format!("run-{n}"));
                eprintln!("eval: {name} on {} (run {n})", c.name);
                let r = one(o, name, bin, c, n, &dir);
                let _ = std::fs::write(dir.join("result.json"), serde_json::to_string_pretty(&r).unwrap_or_default());
                eprintln!("eval: {name} on {}: {}", c.name, if r.pass { "pass" } else { "FAIL" });
                outcomes.push(r);
            }
        }
    }
    Ok(outcomes)
}

/// One cell of the scorecard: pass or not, the stop, the hidden checks,
/// the cost.
fn cell(r: &Outcome) -> String {
    let Some(rep) = &r.report else { return "ERROR".into() };
    let mut s = format!("{} {}", if r.pass { "pass" } else { "FAIL" }, rep.stop);
    if let Some(h) = &r.hidden {
        s.push_str(&if h.built { format!(", hidden {}/{}", h.passed, h.passed + h.failed) } else { ", hidden: no build".into() });
    }
    s.push_str(&format!(", {} cycles, {} tok, {} s", rep.cycles, rep.spent.tokens, rep.spent.seconds));
    if let Some(c) = &r.compare {
        s.push_str(&format!(", model {}", c.verdict));
    }
    if r.warnings() > 0 {
        s.push_str(&format!(", {} warning", r.warnings()));
    }
    s
}

/// The scorecard: a row per case and run, a column per factory; then what
/// failed, and the warnings.
pub fn scorecard(outcomes: &[Outcome]) -> String {
    let mut factories: Vec<&str> = vec![];
    for r in outcomes {
        if !factories.contains(&r.factory.as_str()) {
            factories.push(&r.factory);
        }
    }
    let mut s = String::from("# Factory evaluation\n\n");
    for f in &factories {
        let mine: Vec<&Outcome> = outcomes.iter().filter(|r| r.factory == *f).collect();
        let tokens: i64 = mine.iter().filter_map(|r| r.report.as_ref()).map(|r| r.spent.tokens).sum();
        s.push_str(&format!("- **{f}**: {} of {} runs pass, {tokens} tokens in all\n", mine.iter().filter(|r| r.pass).count(), mine.len()));
    }
    s.push_str(&format!("\n| case | run | {} |\n|---|---|{}\n", factories.join(" | "), "---|".repeat(factories.len())));
    let mut rows: Vec<(String, usize)> = vec![];
    for r in outcomes {
        if !rows.contains(&(r.case.clone(), r.run)) {
            rows.push((r.case.clone(), r.run));
        }
    }
    for (case, n) in &rows {
        let cells: Vec<String> =
            factories.iter().map(|f| outcomes.iter().find(|r| r.factory == *f && &r.case == case && r.run == *n).map(cell).unwrap_or_default()).collect();
        s.push_str(&format!("| {case} | {n} | {} |\n", cells.join(" | ")));
    }
    let notes: Vec<String> = outcomes
        .iter()
        .flat_map(|r| {
            let head = format!("{} on {} (run {})", r.factory, r.case, r.run);
            let mut v: Vec<String> = r.error.iter().map(|e| format!("- {head}: error: {e}")).collect();
            v.extend(
                r.checks
                    .iter()
                    .chain(&r.expect)
                    .filter(|c| !c.ok || c.warning)
                    .map(|c| format!("- {head}: {}{}: {}", if c.ok { "warning " } else { "" }, c.name, c.said)),
            );
            v
        })
        .collect();
    if !notes.is_empty() {
        s.push_str("\n## What failed, and the warnings\n\n");
        s.push_str(&notes.join("\n"));
        s.push('\n');
    }
    s
}
