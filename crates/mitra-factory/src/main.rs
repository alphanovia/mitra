//! `mitra-factory`: one request, from the command line.
//!
//!   mitra-factory --settings factory.toml --model DIR --entry FILE
//!                 --at REV --output BRANCH [--ask TEXT | --ask-file FILE]
//!                 [--report FILE]
//!
//! DIR holds the requested model (its .mitra files, mitra.toml and its
//! store), as it goes under the settings' `model_root`; FILE is the
//! model's first file, from DIR. `--report FILE` also writes the report
//! as JSON (see factory.mitra, ensure `usage`).

use mitra_factory::git::is_model_file;
use mitra_factory::settings::File;
use mitra_factory::vocabulary::*;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(e) = go() {
        eprintln!("mitra-factory: {e}");
        std::process::exit(2);
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn need(args: &[String], name: &str) -> Result<String, String> {
    arg(args, name).ok_or_else(|| format!("{name} is needed"))
}

/// The model files under a folder, by path from it.
fn model(dir: &Path, entry: &str) -> Result<Model, String> {
    let mut files = Files::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let entries = std::fs::read_dir(dir.join(&rel)).map_err(|e| format!("cannot read {}: {e}", dir.join(&rel).display()))?;
        for e in entries.flatten() {
            let r = rel.join(e.file_name());
            let path = r.to_string_lossy().replace('\\', "/");
            if e.path().is_dir() {
                if path != "target" && !path.starts_with('.') {
                    stack.push(r);
                }
            } else if is_model_file(&path) {
                files.insert(path, std::fs::read(e.path()).map_err(|e| e.to_string())?);
            }
        }
    }
    Ok(Model { files, entry: entry.to_string() })
}

fn go() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settings = PathBuf::from(need(&args, "--settings")?);
    let f = File::read(&settings)?.factory(settings.parent().unwrap_or(Path::new(".")))?;
    let ask = match (arg(&args, "--ask"), arg(&args, "--ask-file")) {
        (Some(a), None) => a,
        (None, Some(p)) => std::fs::read_to_string(&p).map_err(|e| format!("cannot read {p}: {e}"))?,
        (None, None) => "Build the model in Rust, with its tests.".to_string(),
        _ => return Err("give --ask or --ask-file, not both".into()),
    };
    let q = Request {
        model: model(Path::new(&need(&args, "--model")?), &need(&args, "--entry")?)?,
        ask: Prompt(ask),
        at: Revision(need(&args, "--at")?),
        output: Location(need(&args, "--output")?),
    };
    let (out, branch, r) = match f.run(&q) {
        Ok(d) => (format!("branch {} from {} to {}", d.branch.name, d.branch.from.0, d.branch.tip.0), Some(d.branch), d.report),
        Err(r) => ("no branch".to_string(), None, r),
    };
    if let Some(p) = arg(&args, "--report") {
        let text = serde_json::to_string_pretty(&json(branch.as_ref(), &r)).map_err(|e| e.to_string())?;
        std::fs::write(&p, text + "\n").map_err(|e| format!("cannot write {p}: {e}"))?;
    }
    let y = &r.tally;
    println!("{out}");
    println!("stop: {:?}, {} cycles, spent {} tokens and {} s", r.stop, r.cycles, r.spent.tokens, r.spent.seconds);
    println!("tests: {} run, {} failed", r.tests.run, r.tests.failed);
    println!("mitra: {} explained, {} assumed, {} contradicted, {} unsupported", y.explained, y.assumed, y.contradicted, y.unsupported);
    println!("\npromises of the requested model the output no longer states: {}", r.lost.len());
    for p in &r.lost {
        println!("  - {}", p.0);
    }
    println!("\nmodel change (requested to output):\n{}", r.change.0);
    println!("log:\n{}", r.log.text());
    Ok(())
}

// mitra: implements Factory::usage
/// The report as JSON, for whoever evaluates the run.
fn json(b: Option<&Branch>, r: &Report) -> serde_json::Value {
    let y = &r.tally;
    serde_json::json!({
        "branch": b.map(|b| serde_json::json!({ "name": b.name, "from": b.from.0, "tip": b.tip.0 })),
        "stop": format!("{:?}", r.stop),
        "cycles": r.cycles,
        "spent": { "tokens": r.spent.tokens, "seconds": r.spent.seconds },
        "tests": { "run": r.tests.run, "failed": r.tests.failed },
        "tally": { "explained": y.explained, "assumed": y.assumed, "contradicted": y.contradicted, "unsupported": y.unsupported },
        "lost": r.lost.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
        "change": r.change.0,
        "log": r.log.0,
    })
}
