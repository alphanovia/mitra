//! `mitra-factory-eval`: the factory's evaluation (see README.md).
//!
//!   mitra-factory-eval run --factory NAME=BIN [--factory NAME=BIN]...
//!       --settings TEMPLATE.toml --out DIR [--cases DIR] [--only CASE]...
//!       [--tier free|paid|all] [--runs N] [--mitra BIN] [--compare [CLAUDE]]
//!   mitra-factory-eval check --report FILE --work DIR [--entry FILE]
//!       [--model-root DIR] [--mitra BIN]
//!   mitra-factory-eval compare --old DIR --new DIR [--claude BIN]

use mitra_factory_eval::check::{self, Check};
use mitra_factory_eval::compare::compare;
use mitra_factory_eval::report::Report;
use mitra_factory_eval::runner::{self, Options};
use mitra_factory_eval::scratch;
use std::path::{Path, PathBuf};

fn main() {
    match go() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("mitra-factory-eval: {e}");
            std::process::exit(2);
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).filter(|v| !v.starts_with("--")).cloned()
}

fn args_of(args: &[String], name: &str) -> Vec<String> {
    args.iter().enumerate().filter(|(_, a)| *a == name).filter_map(|(i, _)| args.get(i + 1).cloned()).collect()
}

fn need(args: &[String], name: &str) -> Result<String, String> {
    arg(args, name).ok_or_else(|| format!("{name} is needed"))
}

fn absolute(p: &str) -> PathBuf {
    let p = PathBuf::from(p);
    std::fs::canonicalize(&p).unwrap_or_else(|_| std::env::current_dir().map(|d| d.join(&p)).unwrap_or(p))
}

fn print(checks: &[Check]) {
    for c in checks {
        println!(
            "{} {}: {}",
            if !c.ok {
                "FAIL"
            } else if c.warning {
                "warn"
            } else {
                "ok  "
            },
            c.name,
            c.said
        );
    }
}

/// Ok(true): all held; Ok(false): something failed.
fn go() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => {
            let here = Path::new(env!("CARGO_MANIFEST_DIR"));
            let cases = arg(&args, "--cases").map(|c| absolute(&c)).unwrap_or_else(|| here.join("cases"));
            let factories = args_of(&args, "--factory")
                .iter()
                .map(|f| f.split_once('=').map(|(n, b)| (n.to_string(), absolute(b))).ok_or_else(|| format!("--factory NAME=BIN, not `{f}`")))
                .collect::<Result<Vec<_>, _>>()?;
            if factories.is_empty() {
                return Err("give at least one --factory NAME=BIN".into());
            }
            let compare = args.iter().any(|a| a == "--compare").then(|| arg(&args, "--compare").unwrap_or_else(|| "claude".into()));
            let out = absolute(&need(&args, "--out")?);
            let o = Options {
                factories,
                settings: absolute(&need(&args, "--settings")?),
                hidden: cases.parent().map(|p| p.join("hidden")).unwrap_or_else(|| here.join("hidden")),
                cases,
                out: out.clone(),
                only: args_of(&args, "--only"),
                tier: arg(&args, "--tier").unwrap_or_else(|| "free".into()),
                runs: arg(&args, "--runs").map(|n| n.parse().map_err(|_| format!("--runs {n}: a number"))).transpose()?.unwrap_or(1),
                mitra: arg(&args, "--mitra").map(|m| absolute(&m).to_string_lossy().into_owned()),
                compare,
            };
            if !["free", "paid", "all"].contains(&o.tier.as_str()) {
                return Err(format!("--tier free, paid or all, not `{}`", o.tier));
            }
            let outcomes = runner::all(&o)?;
            let card = runner::scorecard(&outcomes);
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            std::fs::write(out.join("scorecard.md"), &card).map_err(|e| e.to_string())?;
            std::fs::write(out.join("results.json"), serde_json::to_string_pretty(&outcomes).unwrap_or_default()).map_err(|e| e.to_string())?;
            println!("{card}");
            Ok(outcomes.iter().all(|r| r.pass))
        }
        Some("check") => {
            let r = Report::read(Path::new(&need(&args, "--report")?))?;
            let work = absolute(&need(&args, "--work")?);
            let mitra = arg(&args, "--mitra").unwrap_or_else(|| "mitra".into());
            let entry = arg(&args, "--entry");
            let root = arg(&args, "--model-root").unwrap_or_else(|| "model".into());
            let settings = std::fs::read_to_string(work.join("../settings.toml")).unwrap_or_default();
            let at = check::Run { work: &work, model_root: &root, entry: entry.as_deref(), mitra: &mitra, budget: runner::budget_of(&settings) };
            let tip = scratch("tip");
            let checks = check::check(&r, &at, &tip);
            let _ = std::fs::remove_dir_all(&tip);
            print(&checks);
            Ok(checks.iter().all(|c| c.ok))
        }
        Some("compare") => {
            let c = compare(&absolute(&need(&args, "--old")?), &absolute(&need(&args, "--new")?), &arg(&args, "--claude").unwrap_or_else(|| "claude".into()))?;
            println!("{}\n\n({} tokens)", c.text, c.tokens);
            Ok(c.verdict != "unknown")
        }
        _ => Err("run, check or compare (see README.md)".into()),
    }
}
