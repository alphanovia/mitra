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
//!
//! Exit code: 0 with a branch, 1 with none (the report says why), 2 when
//! the command line or the settings are wrong.

use mitra_factory::git::is_model_file;
use mitra_factory::settings::File;
use mitra_factory::vocabulary::*;
use std::path::{Path, PathBuf};

// mitra: implements Factory::main
fn main() {
    match go() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("mitra-factory: {e}");
            std::process::exit(2);
        }
    }
}

/// The options, each followed by its value.
const OPTIONS: [&str; 8] = ["--settings", "--model", "--entry", "--at", "--output", "--ask", "--ask-file", "--report"];

/// Refuses an option the factory does not know, one given twice, and one
/// with no value: a typo such as `--reprot` must not pass silently.
fn known(args: &[String]) -> Result<(), String> {
    let mut seen = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if !OPTIONS.contains(&a.as_str()) {
            return Err(format!("unknown option `{a}`: the options are {}", OPTIONS.join(", ")));
        }
        if seen.contains(a) {
            return Err(format!("{a} is given twice"));
        }
        if i + 1 >= args.len() {
            return Err(format!("{a} needs a value"));
        }
        seen.push(a.clone());
        i += 2;
    }
    Ok(())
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

/// Whether a branch was made.
// mitra: implements Factory::command
fn go() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    known(&args)?;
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
    println!("tests: {} run, {} failed, {} static checks failed", r.tests.run, r.tests.failed, r.tests.lint);
    println!(
        "mitra: {} explained, {} assumed, {} contradicted, {} unsupported, {} end-to-end examples not measured",
        y.explained, y.assumed, y.contradicted, y.unsupported, y.unmeasured
    );
    println!("\npromises of the requested model the output no longer states: {}", r.lost.len());
    for p in &r.lost {
        println!("  - {}", p.0);
    }
    println!("\nmodel change (requested to output):\n{}", r.change.0);
    println!("log:\n{}", r.log.text());
    Ok(branch.is_some())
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
        "tests": { "run": r.tests.run, "failed": r.tests.failed, "lint": r.tests.lint },
        "tally": { "explained": y.explained, "assumed": y.assumed, "contradicted": y.contradicted, "unsupported": y.unsupported, "unmeasured": y.unmeasured },
        "lost": r.lost.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
        "change": r.change.0,
        "log": r.log.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_option_a_twice_or_a_bare_one_is_refused() {
        let a = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert!(known(&a("--settings s --model m --report r")).is_ok());
        assert!(known(&a("--settings s --reprot r")).unwrap_err().contains("unknown option `--reprot`"));
        assert!(known(&a("--at a --at b")).unwrap_err().contains("twice"));
        assert!(known(&a("--settings")).unwrap_err().contains("needs a value"));
    }
}
