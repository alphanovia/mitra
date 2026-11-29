//! `factory`: one request, from the command line.
//!
//!   factory --settings factory.toml --model DIR --entry FILE --at REV
//!           --output BRANCH --mode scratch|diff [--model-root R] [--build-root B]
//!
//! DIR holds the requested model (its .mitra files and mitra.toml), as
//! they go in the repository: FILE is the model's first file, from DIR.

use factory::tools::git::is_model_file;
use factory::vocabulary::*;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(e) = go() {
        eprintln!("factory: {e}");
        std::process::exit(2);
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn need(args: &[String], name: &str) -> Result<String, String> {
    arg(args, name).ok_or_else(|| format!("{name} is needed"))
}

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
    let file = factory::settings::File::read(&settings)?;
    let (f, w) = file.factory(settings.parent().unwrap_or(Path::new(".")))?;
    let entry = need(&args, "--entry")?;
    let q = Request {
        model: model(Path::new(&need(&args, "--model")?), &entry)?,
        at: Revision(need(&args, "--at")?),
        build: Root(arg(&args, "--build-root").unwrap_or_default()),
        model_root: Root(arg(&args, "--model-root").unwrap_or_default()),
        output: Location(need(&args, "--output")?),
        mode: match need(&args, "--mode")?.as_str() {
            "scratch" => Mode::Scratch,
            "diff" => Mode::Diff,
            m => return Err(format!("unknown mode `{m}`: scratch or diff")),
        },
    };
    let (out, r) = match f.run(&w, &q) {
        Ok(d) => (format!("branch {} from {} to {}", d.branch.name, d.branch.from.0, d.branch.tip.0), d.report),
        Err(r) => ("no branch".to_string(), r),
    };
    println!("{out}");
    println!("stop: {:?}, {} steps, {} turns, spent {} tokens and {} s", r.stop, r.steps, r.turns, r.spent.tokens, r.spent.seconds);
    println!("{:?}; tests: {} run, {} failed", r.tally, r.tests.run, r.tests.failed);
    println!("remarks: {:?}", r.remarks);
    println!("\nmodel change (requested to output):\n{}", r.model_change.0);
    println!("reviews:\n{}\n\nlog:\n{}\n\nreasoning:\n{}", r.reviews.0, r.log.0.join("\n"), r.reasoning.0.join("\n"));
    Ok(())
}
