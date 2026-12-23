//! `mitra`: one command per question (`docs/design/cli.md`).
//!
//! - `mitra check MODEL [--points N] [--json FILE]`: is the model sound on itself,
//!   and if not, where? Its errors (`check`), then what agree finds,
//!   trying at most `N` points per comparison (agree's `points`).
//! - `mitra explain MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]... [--json FILE]`:
//!   does the model explain the system, assuming the evidence? A verdict
//!   on each proposition, with its numbers, then the findings, then the
//!   reviews the model asks for. With no `--report`, it runs `cargo test
//!   --no-fail-fast -- --show-output` at the project's root, when the
//!   root has a `Cargo.toml`, and in the crate of each `--code` folder
//!   outside it, and reads what they print; `--no-test` runs none.
//! - `mitra asks MODEL [...]`: every ask explain makes, by kind: the
//!   reviews the model needs, and the tests the model says to run on the
//!   system so that model and system are checked to match.
//! - `mitra blame MODEL [...]`: which evidence is wrong, given the model
//!   explains the system? The diagnoses, the most doubtful first.
//! - `mitra generate MODEL (--plan [--out DIR] | --out DIR [--bin NAME | --lib] [--crate KEY] [--continue | --clean] [--override PATH]... [--compile PATH]...) [--code DIR]... [--store FILE]...`:
//!   how each function becomes code: compiled, generated, linked to the
//!   code a tie names, the world, or a test (`plan.rs`), and what Mitra's
//!   own kernel proves of each claim of a body to compile: proven,
//!   refuted (refused) or a test to run on the code (`--plan`); or the
//!   crate written (`--out`, `emit.rs`): a library of the parts and a
//!   program for each `main`, all of them unless `--bin` or `--lib`
//!   names one (review/generate-design.md, steps P2, P2b and P3).
//!
//! Paths in the code are read from the model's folder, as its ties
//! write them: `src/lib.rs/div`, however the folders are spelled on
//! the command line. The exit code is 1 when something is not well
//! formed (an error), 2 when the command line is wrong or a file cannot
//! be read, 3 when explain or asks leaves a blocking ask (`[explain]
//! e2e = "blocking"`), 101 on a fault of Mitra itself, 0 otherwise:
//! findings are verdicts, not faults.

use mitra_lang::blame::{self, Suspect};
use mitra_lang::catalogue::{Error, Finding, R004, R005};
use mitra_lang::check::check;
use mitra_lang::evidence;
use mitra_lang::explain::{self, Explanation, Source, Verdict, LINK, MODEL, PATH, SHOWS};
use mitra_lang::judgement::Taking;
use mitra_lang::model::Model;
use mitra_lang::numbers::Numbers;
use mitra_lang::{agree, parse, print};
use mitra_rust_reader::reader;

mod bodies;
mod diff;
mod json;
mod plugin;
mod stores;
mod tasks;
use mitra_rust_reader::run::{cargo_test, rust_files};
use mitra_store::project::{self, read};
use mitra_store::settings;
use stores::Stores;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `println!`, ending quietly when what reads the output stops reading
/// (`mitra explain … | head`).
macro_rules! out {
    ($($t:tt)*) => {
        if writeln!(std::io::stdout(), $($t)*).is_err() {
            std::process::exit(0);
        }
    };
}

/// The commands that read a model.
const COMMANDS: [&str; 9] = ["check", "explain", "asks", "blame", "mc", "search", "trace", "ties", "generate"];

const USAGE: &str = "usage:
  mitra check MODEL [--points N] [--json FILE]
  mitra explain MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]... [--json FILE]
  mitra asks MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]...
  mitra blame MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]...
  mitra mc MODEL [--fn PATH | --step PATH [--init PATH] [--depth N]]
  mitra search MODEL [--keep-givens]
  mitra trace MODEL [--fn PATH]
  mitra diff BEFORE AFTER
  mitra ties MODEL [--code DIR]... [--store FILE]... [--all | --missing]
  mitra generate MODEL (--plan [--out DIR] | --out DIR [--bin NAME | --lib] [--crate KEY] [--continue | --clean] [--override PATH]... [--compile PATH]...) [--code DIR]... [--store FILE]...

  MODEL      the model, a .mitra file of the project
  --code     a folder of Rust files, read for ties and measuring tests
  --report   the output of `cargo test`, read instead of running it
  --no-test  run no `cargo test`, read no report
  --store    measurements, reviews and ties written by hand, once for each
             file; none given, those `[explain] stores` of mitra.toml names
  --json     check, explain: also write what is said to FILE, as JSON
  --points   the most points agree tries per comparison (default 64)
  --fn       mc, trace: only this function, by its path
  --step     mc: a function `step(s, e) -> s`, run over free events
  --init     mc: the function that gives the first state
  --keep-givens  search: read the rows' `given`s, free only the rest
  --all      ties: count the code's private items too, not only `pub` ones
  --missing  ties: list the ties to write, each with its place and its line
  --plan     generate: print how each function becomes code, make none
  --out      generate: write the program as a Rust crate in DIR; each function
             to generate is a task, DIR/tasks/ID.md (exit 3 while any is left)
  --continue generate: check the code agents wrote for the tasks, lock what
             passes, write again what fails
  --clean    generate: delete the work folder and DIR, and start again
  --override generate: write the code of a function with a body instead of
             compiling it, as a task held to the body (`Part::*` for a part)
  --compile  generate: give an overridden function back to its body
  BEFORE, AFTER  diff: what two runs of `mitra explain … --json FILE` wrote

`mitra NAME …`, no command above, runs the program `mitra-NAME`, a plugin.";

// mitra: implements cli::main
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Another program's command, and one that reads no model.
    match args.split_first() {
        Some((name, rest)) if plugin::named(name) => return plugin::run(name, rest),
        Some((name, rest)) if name == "diff" => return diff::run(rest),
        _ => {}
    }
    // On a thread of 256 MiB: a model as deep as the budgets allow
    // (`parse::Settings::depth`, `simulation::Budget::depth`) fits.
    let ran = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || run(&args))
        .map_err(|e| format!("cannot start: {e}"))
        .map(|t| t.join());
    match ran {
        Ok(Ok(Ok(code))) => code,
        // A wrong command line, or a file it names that can't be read.
        Ok(Ok(Err(message))) => {
            eprintln!("{message}\n\n{USAGE}");
            ExitCode::from(2)
        }
        // A fault of Mitra itself: 101, as Rust gives for a panic, and no
        // usage, so that it never reads as a typing mistake.
        Ok(Err(_)) => {
            eprintln!("stopped by a fault of mitra");
            ExitCode::from(101)
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(101)
        }
    }
}

/// What the command line gives.
struct Given {
    command: String,
    model: PathBuf,
    code: Vec<PathBuf>,
    report: Option<PathBuf>,
    /// The stores: `--store`, once for each; none given, the ones
    /// `[explain] stores` of mitra.toml names.
    stores: Vec<PathBuf>,
    /// check, explain: also write what the run says to this file, as JSON.
    json: Option<PathBuf>,
    points: Option<usize>,
    no_test: bool,
    only: Option<String>,
    steps: Option<String>,
    init: Option<String>,
    depth: Option<usize>,
    keep_givens: bool,
    all: bool,
    /// ties: list the ties to write.
    missing: bool,
    plan: bool,
    /// `generate --out DIR --continue`: check what the agents wrote.
    resume: bool,
    /// `generate --out DIR --clean`: start again from nothing.
    clean: bool,
    /// `generate --out`: the one program to write (`--bin`), or none
    /// (`--lib`); every one when neither is given.
    target: Option<Option<String>>,
    out: Option<PathBuf>,
    /// `generate --override PATH`: functions with a body whose code is
    /// to be written instead of compiled; `--compile PATH` gives one back.
    overrides: Vec<String>,
    compiles: Vec<String>,
    /// `generate --crate KEY`: the crate of `[generate.crates]` to write.
    krate: Option<String>,
}

fn arguments(args: &[String]) -> Result<Given, String> {
    let mut it = args.iter();
    let command = it.next().ok_or("no command")?.clone();
    if !COMMANDS.contains(&command.as_str()) {
        return Err(format!("`{command}` is no command"));
    }
    let mut model: Option<PathBuf> = None;
    let mut given = Given {
        command,
        model: PathBuf::new(),
        code: vec![],
        report: None,
        stores: vec![],
        json: None,
        points: None,
        no_test: false,
        only: None,
        steps: None,
        init: None,
        depth: None,
        keep_givens: false,
        all: false,
        missing: false,
        plan: false,
        resume: false,
        clean: false,
        out: None,
        overrides: vec![],
        compiles: vec![],
        target: None,
        krate: None,
    };
    while let Some(flag) = it.next() {
        // The model, before its options or after them (finding 33).
        if !flag.starts_with("--") {
            if model.replace(PathBuf::from(flag)).is_some() {
                return Err(format!("`{flag}` is a second model: a command reads one"));
            }
            continue;
        }
        if flag == "--depth" && given.command == "mc" {
            let v = it.next().ok_or("`--depth` needs a number of steps")?;
            let n = v.parse::<usize>().ok().filter(|n| *n >= 1).ok_or(format!("`--depth` takes a number of steps, 1 or more, not `{v}`"))?;
            if given.depth.replace(n).is_some() {
                return Err("`--depth` is given twice".to_string());
            }
            continue;
        }
        if flag == "--fn" && given.command == "trace" {
            let v = it.next().ok_or("`--fn` needs a path")?.clone();
            if given.only.replace(v).is_some() {
                return Err("`--fn` is given twice".to_string());
            }
            continue;
        }
        if ["--fn", "--step", "--init"].contains(&flag.as_str()) && given.command == "mc" {
            let v = it.next().ok_or(format!("`{flag}` needs a path"))?.clone();
            let slot = match flag.as_str() {
                "--fn" => &mut given.only,
                "--step" => &mut given.steps,
                _ => &mut given.init,
            };
            if slot.replace(v).is_some() {
                return Err(format!("`{flag}` is given twice"));
            }
            continue;
        }
        if flag == "--missing" && given.command == "ties" {
            if std::mem::replace(&mut given.missing, true) {
                return Err("`--missing` is given twice".to_string());
            }
            continue;
        }
        if flag == "--all" && given.command == "ties" {
            if std::mem::replace(&mut given.all, true) {
                return Err("`--all` is given twice".to_string());
            }
            continue;
        }
        if flag == "--out" && given.command == "generate" {
            let v = PathBuf::from(it.next().ok_or("`--out` needs a folder")?);
            if given.out.replace(v).is_some() {
                return Err("`--out` is given twice".to_string());
            }
            continue;
        }
        if (flag == "--bin" || flag == "--lib") && given.command == "generate" {
            let target = match flag.as_str() {
                "--bin" => Some(it.next().ok_or("`--bin` needs the name of a program")?.clone()),
                _ => None,
            };
            if given.target.replace(target).is_some() {
                return Err("`--bin` and `--lib` name one target, given once".to_string());
            }
            continue;
        }
        if (flag == "--override" || flag == "--compile") && given.command == "generate" {
            let v = it.next().ok_or(format!("`{flag}` needs the path of a function, `Store::find`, or `Store::*`"))?.clone();
            match flag.as_str() {
                "--override" => given.overrides.push(v),
                _ => given.compiles.push(v),
            }
            continue;
        }
        if flag == "--crate" && given.command == "generate" {
            let v = it.next().ok_or("`--crate` needs the key of a crate of `[generate.crates]`")?.clone();
            if given.krate.replace(v).is_some() {
                return Err("`--crate` is given twice".to_string());
            }
            continue;
        }
        if flag == "--clean" && given.command == "generate" {
            if std::mem::replace(&mut given.clean, true) {
                return Err("`--clean` is given twice".to_string());
            }
            continue;
        }
        if flag == "--continue" && given.command == "generate" {
            if std::mem::replace(&mut given.resume, true) {
                return Err("`--continue` is given twice".to_string());
            }
            continue;
        }
        if flag == "--plan" && given.command == "generate" {
            if std::mem::replace(&mut given.plan, true) {
                return Err("`--plan` is given twice".to_string());
            }
            continue;
        }
        if flag == "--keep-givens" && given.command == "search" {
            given.keep_givens = true;
            continue;
        }
        if flag == "--no-test" {
            if std::mem::replace(&mut given.no_test, true) {
                return Err("`--no-test` is given twice".to_string());
            }
            continue;
        }
        if flag == "--points" {
            let v = it.next().ok_or("`--points` needs a value")?;
            let n: usize = v.parse().ok().filter(|n| *n > 0).ok_or(format!(
                "`--points` takes a whole number above 0, not `{v}`"
            ))?;
            if given.points.replace(n).is_some() {
                return Err("`--points` is given twice".to_string());
            }
            continue;
        }
        if !["--code", "--report", "--store", "--json"].contains(&flag.as_str()) {
            return Err(format!("`{flag}` is no option"));
        }
        let v = PathBuf::from(it.next().ok_or(format!("`{flag}` needs a value"))?);
        let once = |slot: &mut Option<PathBuf>| match slot.replace(v.clone()) {
            None => Ok(()),
            Some(_) => Err(format!("`{flag}` is given twice: one file each")),
        };
        match flag.as_str() {
            "--code" => given.code.push(v.clone()),
            "--report" => once(&mut given.report)?,
            "--json" => once(&mut given.json)?,
            _ if given.stores.contains(&v) => return Err(format!("`--store {}` is given twice", v.display())),
            _ => given.stores.push(v.clone()),
        }
    }
    given.model = model.ok_or("no model")?;
    if given.command != "check" && given.points.is_some() {
        return Err("`--points` is for `check`: only it compares".to_string());
    }
    if given.json.is_some() && !["check", "explain"].contains(&given.command.as_str()) {
        return Err("`--json` is for `check` and `explain`: they judge the model and the system".to_string());
    }
    if given.no_test && given.report.is_some() {
        return Err(
            "`--no-test` and `--report` together: a report is of tests that ran".to_string(),
        );
    }
    if given.command == "generate" && !given.plan && given.out.is_none() && given.krate.is_none() {
        return Err("`generate` takes `--plan` (print how each function becomes code), or `--out DIR` or `--crate KEY` (write it)".to_string());
    }
    if given.command == "generate" && given.plan && (given.resume || given.clean || given.target.is_some() || !given.overrides.is_empty() || !given.compiles.is_empty()) {
        return Err("`--plan` prints the plan, and writes nothing: with `--out DIR`, it reads only which functions DIR overrides".to_string());
    }
    if given.command == "generate" && given.resume && (!given.overrides.is_empty() || !given.compiles.is_empty()) {
        return Err("`--override` and `--compile` change what `--out DIR` writes: give them without `--continue`".to_string());
    }
    if given.command == "generate" && given.clean && (given.out.is_none() && given.krate.is_none() || given.resume) {
        return Err("`--clean` starts `--out DIR` again from nothing: give `--out DIR`, and not `--continue`".to_string());
    }
    if given.command == "generate" && given.resume && given.out.is_none() && given.krate.is_none() {
        return Err("`--continue` goes on with what `--out DIR` wrote: give `--out DIR`".to_string());
    }
    if given.command == "generate" && given.target.is_some() && given.out.is_none() && given.krate.is_none() {
        return Err("`--bin` and `--lib` choose what `--out` writes: give `--out DIR`".to_string());
    }
    if given.command == "generate" && (given.report.is_some() || given.no_test) {
        return Err("`generate --plan` reads the model, the code and the store: no test runs".to_string());
    }
    if given.command == "ties" && (given.report.is_some() || given.no_test) {
        return Err("`ties` reads the model, the code and the store: no test runs".to_string());
    }
    if given.command == "check"
        && (given.report.is_some()
            || !given.stores.is_empty()
            || !given.code.is_empty()
            || given.no_test)
    {
        return Err("`check` reads the model only".to_string());
    }
    Ok(given)
}

// mitra: implements cli::run
/// Each crate of `[generate.crates]`, written after the default one by
/// the same command (gap 46): `mitra generate MODEL --out OUT --crate KEY`,
/// with this run's `--continue`, `--clean`, `--code` and `--store`. The
/// run ends as the worst of them: refused (1), work left (3), written.
fn other_crates(args: &[String], root: &Path, crates: &[mitra_store::settings::Crate], ended: ExitCode) -> ExitCode {
    let mut codes = vec![ended];
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mitra"));
    for c in crates {
        let mut child: Vec<String> = vec!["generate".to_string(), root.join(&c.model).display().to_string(), "--out".to_string(), root.join(&c.out).display().to_string(), "--crate".to_string(), c.key.clone()];
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--continue" if root.join(format!(".mitra/generate-{}", c.key)).exists() => child.push(a.clone()),
                "--clean" => child.push(a.clone()),
                "--code" | "--store" => {
                    child.push(a.clone());
                    child.extend(it.next().cloned());
                }
                _ => {}
            }
        }
        out!("\ngenerate: the crate `{}` of mitra.toml ({} into {})", c.key, c.model, c.out);
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let code = std::process::Command::new(&exe).args(&child).status().ok().and_then(|s| s.code()).unwrap_or(1);
        codes.push(ExitCode::from(u8::try_from(code).unwrap_or(1)));
    }
    let worst = |c: &ExitCode| [ExitCode::from(1), ExitCode::from(2), ExitCode::from(3)].iter().position(|w| w == c);
    codes.into_iter().min_by_key(|c| worst(c).unwrap_or(9)).unwrap_or(ExitCode::SUCCESS)
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h" | "help")) {
        out!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    let mut given = arguments(args)?;
    // One written by a run before says nothing of this one, which may
    // stop at a model that does not read.
    if let Some(file) = given.json.as_deref().filter(|f| f.is_file()) {
        std::fs::remove_file(file).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    }
    let source = read(&given.model)?;
    let shown = given.model.display().to_string();
    let root = project::root(&given.model);
    // Each layer's settings, from `mitra.toml` when the root has one.
    let toml = root.join("mitra.toml");
    let settings = match toml.exists() {
        false => settings::Settings::default(),
        true => match settings::read(&read(&toml)?) {
            Ok(s) => s,
            Err(e) => {
                out!(
                    "{}",
                    e.render(&toml.display().to_string(), &read(&toml)?)
                        .trim_end()
                );
                return Ok(ExitCode::from(1));
            }
        },
    };
    // The stores the project names, when this run names none.
    if given.stores.is_empty() && !["check", "mc", "search", "trace"].contains(&given.command.as_str()) {
        given.stores = settings.stores.iter().map(|s| root.join(s)).collect();
        // As a person here writes them.
        if let Ok(here) = std::env::current_dir() {
            for s in &mut given.stores {
                *s = s.strip_prefix(&here).map(Path::to_path_buf).unwrap_or_else(|_| s.clone());
            }
        }
    }
    // `--crate KEY`: a crate of `[generate.crates]`, its name, library,
    // folder and work folder its own (gap 46).
    let mut settings = settings;
    if let Some(key) = given.krate.clone() {
        let Some(c) = settings.generate.crates.iter().find(|c| c.key == key).cloned() else {
            let keys: Vec<String> = settings.generate.crates.iter().map(|c| format!("`{}`", c.key)).collect();
            out!("error: `--crate {key}` names no crate of mitra.toml's `[generate.crates]`; it has {}", if keys.is_empty() { "none".to_string() } else { keys.join(", ") });
            return Ok(ExitCode::from(1));
        };
        settings.generate.name = Some(c.name.clone().unwrap_or(c.key.clone()));
        settings.generate.library = c.library;
        settings.generate.prove = c.prove;
        settings.generate.key = Some(key);
        if given.out.is_none() {
            given.out = Some(root.join(&c.out));
        }
    }
    let settings = settings;
    // A part the model uses and does not declare is read from the
    // project's files that declare it.
    let project = project::project(&root, &given.model, &settings.project.exclude);
    let mut model = match parse::load(&source, &project, &settings.parse) {
        Ok(m) => m,
        Err(l) => {
            let (file, text) = match l.file.is_empty() {
                true => (shown.clone(), source.clone()),
                false => {
                    let file = match l.file.starts_with("std/") {
                        true => l.file.clone(),
                        false => root.join(&l.file).display().to_string(),
                    };
                    (file, l.source.clone())
                }
            };
            out!("{}", l.error.render(&file, &text).trim_end());
            return Ok(ExitCode::from(1));
        }
    };
    model.arithmetic = settings.arithmetic;
    // A set's condition reads the model's functions within the budget
    // the settings give (finding 12b).
    mitra_lang::model::define_sets(&mut model, settings.explain.budget);
    let errors = check(&model);
    if !errors.is_empty() {
        errors_out(&errors);
        out!("{} errors: the model is not well formed", errors.len());
        return Ok(ExitCode::from(1));
    }
    // The promises that rest on nothing (M043), and the functions the
    // model says nothing of (M044). The model can still be
    // read, so the command goes on; check and explain list them, generate
    // refuses them (its plan), and the others say how many there are.
    let dangling = mitra_lang::structure::incomplete(&model);
    if !dangling.is_empty() && !["check", "explain", "generate"].contains(&given.command.as_str()) {
        out!("note: {}: `mitra check` lists them\n", incomplete(&dangling));
    }
    if given.command == "trace" {
        let mut search = settings.search.clone();
        search.budget = settings.agree.budget;
        let site = |f: &str, at: Option<mitra_lang::simulation::Site>| site_of(&model, &project, &source, &shown, f, at);
        if let Some(f) = &given.only {
            let known = model.parts.iter().any(|p| p.functions.iter().any(|g| format!("{}::{}", p.name, g.name) == *f));
            if !known {
                out!("error: `{f}` is no function of the model");
                return Ok(ExitCode::from(1));
            }
        }
        let traces = mitra_lang::search::traces(&model, &search, given.only.as_deref());
        if traces.is_empty() {
            out!("trace: no row runs{}", given.only.as_ref().map_or(String::new(), |f| format!(" `{f}`")));
            return Ok(ExitCode::from(1));
        }
        for t in &traces {
            out!("{}", mitra_lang::search::trace_text(&model, t, &site));
        }
        out!("trace: {} runs", traces.len());
        return Ok(ExitCode::SUCCESS);
    }
    if given.command == "mc" || given.command == "search" {
        let mut search = settings.search.clone();
        search.budget = settings.agree.budget;
        return Ok(search_out(&model, &search, &given));
    }
    if given.command == "check" {
        let mut agree = settings.agree;
        if let Some(n) = given.points {
            agree.points = n;
        }
        return check_out(&model, &agree, &dangling, given.json.as_deref().map(|f| (f, shown.as_str())));
    }
    // Paths from the model's folder, however both are spelled.
    let whole = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let root = whole(&root);
    let stores = Stores::of(given.stores.iter().map(|p| Ok((p.display().to_string(), read(p)?))).collect::<Result<_, String>>()?);
    let mut files = Vec::new();
    for dir in &given.code {
        rust_files(dir, &mut files)?;
    }
    let mut code = Vec::new();
    for f in &files {
        let full = whole(f);
        let relative = relative_to(&root, &full);
        code.push((relative.display().to_string().replace('\\', "/"), read(f)?));
    }
    if given.command == "generate" {
        // What generate wrote is the model's, ties and all (gap 48): no
        // code of yours to link to.
        code.retain(|(_, text)| !text.starts_with("// Written by `mitra generate`"));
        let store = stores.read();
        let view = match mitra_rust_reader::ties::ties(&model, &code, store, false) {
            Ok(view) => view,
            Err(e) => {
                out!("{}", stores.error(&e).trim_end());
                return Ok(ExitCode::from(1));
            }
        };
        // Each tied record and enum against its Rust type, as explain
        // reads it: the code linked uses that type, so a field of
        // another type, or on one side only, refuses (R011, R012). A
        // form Mitra cannot write (R013) is said, and refuses nothing:
        // the crate uses your type, it does not write it.
        let (_, shaped) = mitra_rust_reader::shape::shapes(&model, &view.ties, &code);
        let refusing = shaped.iter().filter(|f| f.code != mitra_lang::catalogue::R013).count();
        for f in &shaped {
            out!("{f}\n");
        }
        // A record of the model tied to a trait: a value of the model's
        // type is, in your code, any value of a type that implements it
        // (`Rc<dyn Coder>`), which Mitra has no form for yet (G010).
        let mut refusing = refusing;
        for tie in &view.ties {
            let item = tie.item.to_string();
            let Some(part) = model.parts.iter().find(|p| p.name == item && !p.records.is_empty()) else { continue };
            // A record whose fields the model states, tied to a struct
            // that keeps them private: the crate can neither make nor
            // read one (G011).
            let fields: Vec<&str> = part.records[0].fields.iter().flatten().map(|(n, _)| n.as_str()).filter(|n| *n != mitra_lang::model::REST).collect();
            let file = tie.at.path.iter().position(|p| p.ends_with(".rs")).map(|k| tie.at.path[..=k].join("/"));
            let text = file.as_ref().and_then(|f| code.iter().find(|(n, _)| n == f)).map(|(_, t)| t.as_str());
            let name = tie.at.path.last().map(String::as_str).unwrap_or("");
            let hidden = text.map(|t| private_fields(t, name, &fields)).unwrap_or_default();
            if !hidden.is_empty() {
                refusing += 1;
                let at = mitra_lang::model::Path::to(&item.split("::").collect::<Vec<_>>());
                let message = format!(
                    "`{}` is tied to `{}`, whose fields {} your code keeps private: the crate can neither make nor read one; make them `pub`, or leave them out of the model's record (`..`) and reach them through functions",
                    part.name,
                    tie.at.path.join("/"),
                    hidden.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", ")
                );
                out!("{}\n", Error { code: mitra_lang::catalogue::G011, at, message });
                continue;
            }
            let traits = view.code.iter().any(|(c, _)| c.kind == "trait" && c.at.path == tie.at.path);
            if traits {
                refusing += 1;
                let at = mitra_lang::model::Path::to(&item.split("::").collect::<Vec<_>>());
                let message = format!(
                    "`{}` is a record of the model, and your code's `{}` is a trait: a value of it is, in your code, a value of any type that implements it, which Mitra has no form for yet; tie the record to a struct or enum",
                    part.name,
                    tie.at.path.join("/")
                );
                out!("{}\n", Error { code: mitra_lang::catalogue::G010, at, message });
            }
        }
        if refusing > 0 {
            out!("generate: {refusing} refused (your types and the model's disagree), nothing written");
            return Ok(ExitCode::from(1));
        }
        let tied = view.model.iter().filter(|i| i.tied).map(|i| i.path.to_string()).collect();
        let mut plan = mitra_lang::plan::plan(&model, &tied);
        // The gates, before anything is written (the user's V1-V2,
        // 2026-12-19): check's agree and Mitra's own kernel (prove), the
        // model checker, then search. A contradiction blocks; what is not
        // decided is tested on the code.
        let (agreed, findings) = agree::agree(&model, &settings.agree);
        mitra_lang::plan::prove(&model, &mut plan, &agreed);
        mitra_lang::plan::gate(&mut plan, &findings);
        let mut search = settings.search.clone();
        search.budget = settings.agree.budget;
        mitra_lang::plan::checked(&mut plan, &mitra_lang::search::mc(&model, &search, None));
        mitra_lang::plan::checked(&mut plan, &mitra_lang::search::search(&model, &search, true));
        if let Some(dir) = given.out.as_ref().filter(|_| !given.plan) {
            if given.resume && !tasks::started(&root.join(settings.generate.work()), dir) {
                out!("error: nothing to continue in {}: run the command without `--continue` first", dir.display());
                return Ok(ExitCode::from(1));
            }
            // The command again: without `--clean`, and without `--override` and
            // `--compile`, which the lock now keeps.
            let mut kept_args: Vec<String> = vec![];
            let mut skip = false;
            for a in args.iter() {
                match (skip, a.as_str()) {
                    (true, _) => skip = false,
                    (_, "--override" | "--compile") => skip = true,
                    (_, "--clean") => {}
                    _ => kept_args.push(a.clone()),
                }
            }
            let mut again: Vec<String> = std::iter::once("mitra".to_string()).chain(kept_args).collect();
            if !given.resume {
                again.push("--continue".to_string());
            }
            let work = root.join(settings.generate.work());
            if given.clean {
                // A full restart: the work folder and the crate written.
                if dir.exists() && !dir.join("generate.lock").exists() {
                    out!("error: `--clean` deletes {}, which `mitra generate` did not write (it has no `generate.lock`): delete it yourself, or give another `--out`", dir.display());
                    return Ok(ExitCode::from(1));
                }
                let _ = std::fs::remove_dir_all(&work);
                let _ = std::fs::remove_dir_all(dir);
            }
            let slices = slices(&model, &project, &source, &shown, &plan);
            // The bodies in Mitra written for the functions to generate,
            // checked in the work model: the user's model with them in.
            let functions: Vec<(String, String, String, usize)> = slices
                .iter()
                .filter_map(|(path, s)| {
                    let mut at = s.at.rsplitn(3, ':');
                    let (_, line, file) = (at.next()?, at.next()?.parse().ok()?, at.next()?);
                    Some((path.clone(), mitra_lang::emit::task_id(path), file.to_string(), line))
                })
                // (a linked one may be a task too: its code in a program,
                // or no function of its name in its part's code)
                .filter(|(path, ..)| plan.steps.iter().any(|st| st.path == *path && matches!(st.way, mitra_lang::plan::Way::Generate | mitra_lang::plan::Way::Link)))
                .collect();
            let mut texts: BTreeMap<String, String> = project.files.iter().filter(|(n, _)| !n.starts_with("std/")).cloned().collect();
            texts.insert(shown.clone(), source.clone());
            let mut written = bodies::written(&work, dir, &functions);
            let mut outcomes: BTreeMap<String, bodies::Outcome> = BTreeMap::new();
            // A body asked in Rust first says why it is in Mitra.
            written.retain(|b| {
                let first = slices.get(&b.path).is_some_and(|s| s.mitra_first);
                if !first && bodies::why(&b.text).is_none() {
                    outcomes.insert(b.id.clone(), bodies::Outcome::Failed { errors: vec!["this task asks Rust first: say why it is in Mitra on a line `// why: …` of the file".to_string()] });
                    return false;
                }
                true
            });
            let (mut work_model, mut work_plan) = (None, None);
            let mut model_texts = texts.clone();
            while !written.is_empty() {
                let mut now = texts.clone();
                let mut lines: BTreeMap<String, (String, usize, usize)> = BTreeMap::new();
                let mut failed: Vec<(String, String)> = vec![];
                // From the last in each file up: a body spliced moves the
                // lines below it, not those above, where the next goes
                // (ouivibe's 57: each landed on another function).
                let mut order: Vec<&bodies::Body> = written.iter().collect();
                order.sort_by(|a, b| (&a.file, b.line).cmp(&(&b.file, a.line)));
                let mut moved: Vec<(String, usize, i64)> = vec![];
                for b in order {
                    let before = now.get(&b.file).map_or(0, |t| t.lines().count()) as i64;
                    match bodies::splice(&mut now, b) {
                        Ok((from, to)) => {
                            lines.insert(b.id.clone(), (b.file.clone(), from, to));
                            let after = now.get(&b.file).map_or(0, |t| t.lines().count()) as i64;
                            moved.push((b.file.clone(), b.line, after - before));
                        }
                        Err(e) => failed.push((b.id.clone(), e)),
                    }
                }
                // Each body's lines, moved by the bodies spliced above it.
                for (file, from, to) in lines.values_mut() {
                    let shift: i64 = moved.iter().filter(|(f, at, _)| f == file && *at < *from).map(|(_, _, d)| d).sum();
                    *from = (*from as i64 + shift).max(1) as usize;
                    *to = (*to as i64 + shift).max(1) as usize;
                }
                if failed.is_empty() {
                    let src = now.get(&shown).cloned().unwrap_or_default();
                    let mut proj = project.clone();
                    for (n, t) in proj.files.iter_mut() {
                        if let Some(text) = now.get(n.as_str()) {
                            *t = text.clone();
                        }
                        if project.model.as_deref() == Some(n.as_str()) {
                            *t = src.clone();
                        }
                    }
                    match parse::load(&src, &proj, &settings.parse) {
                        Err(l) => {
                            let file = match l.file.is_empty() || project.model.as_deref() == Some(l.file.as_str()) {
                                true => shown.clone(),
                                false => l.file.clone(),
                            };
                            let line = l.error.at.line;
                            let text = match l.file.is_empty() {
                                true => src.clone(),
                                false => l.source.clone(),
                            };
                            let whose = written.iter().find(|b| lines.get(&b.id).is_some_and(|(f, a, z)| *f == file && line >= *a && line <= *z));
                            match whose {
                                Some(b) => failed.push((b.id.clone(), l.error.render(&format!("{}/{file}", work.join("model").display()), &text).trim_end().to_string())),
                                // Not in a body: every body is suspect.
                                None => failed.extend(written.iter().map(|b| (b.id.clone(), l.error.render(&file, &text).trim_end().to_string()))),
                            }
                        }
                        Ok(mut m) => {
                            m.arithmetic = settings.arithmetic;
                            mitra_lang::model::define_sets(&mut m, settings.explain.budget);
                            for e in check(&m) {
                                match written.iter().find(|b| bodies::of(&e.at.to_string(), &b.path)) {
                                    Some(b) => failed.push((b.id.clone(), e.to_string())),
                                    None => failed.extend(written.iter().map(|b| (b.id.clone(), e.to_string()))),
                                }
                            }
                            if failed.is_empty() {
                                let mut p = mitra_lang::plan::plan(&m, &view.model.iter().filter(|i| i.tied).map(|i| i.path.to_string()).collect());
                                let (agreed, findings) = agree::agree(&m, &settings.agree);
                                mitra_lang::plan::prove(&m, &mut p, &agreed);
                                mitra_lang::plan::gate(&mut p, &findings);
                                mitra_lang::plan::checked(&mut p, &mitra_lang::search::mc(&m, &search, None));
                                mitra_lang::plan::checked(&mut p, &mitra_lang::search::search(&m, &search, true));
                                let (empty, lent) = (BTreeMap::new(), BTreeMap::new());
                                let refused = mitra_lang::emit::emit(&m, &p, &empty, &empty, &lent, &BTreeSet::new(), "", &mitra_lang::emit::Asked::default()).refused;
                                let said: Vec<(String, String)> = p
                                    .blocked
                                    .iter()
                                    .map(|f| (f.at.to_string(), f.to_string()))
                                    .chain(p.refused.iter().filter(|e| e.code != mitra_lang::catalogue::M043).chain(&refused).map(|e| (e.at.to_string(), e.to_string())))
                                    .collect();
                                for (at, text) in said {
                                    match written.iter().find(|b| bodies::of(&at, &b.path)) {
                                        Some(b) => failed.push((b.id.clone(), text)),
                                        // A body breaks what another function says.
                                        None => failed.extend(written.iter().map(|b| (b.id.clone(), format!("with the bodies written, {text}")))),
                                    }
                                }
                                if failed.is_empty() {
                                    for b in &written {
                                        outcomes.insert(b.id.clone(), bodies::Outcome::Accepted { text: b.text.clone() });
                                    }
                                    model_texts = now.clone();
                                    work_model = Some(m);
                                    work_plan = Some(p);
                                    break;
                                }
                            }
                        }
                    }
                }
                for (id, e) in failed {
                    if let bodies::Outcome::Failed { errors } = outcomes.entry(id.clone()).or_insert(bodies::Outcome::Failed { errors: vec![] }) {
                        if !errors.contains(&e) {
                            errors.push(e);
                        }
                    }
                    written.retain(|b| b.id != id);
                }
            }
            // The work model, as this run read it: the user's model, the
            // bodies accepted written in.
            if !functions.is_empty() {
                let _ = std::fs::create_dir_all(&work);
                let _ = std::fs::write(root.join(".mitra/.gitignore"), "# Mitra's work folder (`mitra generate`): never committed.\n*\n");
                let _ = std::fs::remove_dir_all(work.join("model"));
            }
            for (n, t) in model_texts.iter().filter(|_| !functions.is_empty()) {
                let name = match n == &shown {
                    true => relative_to(&root, &whole(&given.model)).display().to_string(),
                    false => n.clone(),
                };
                let at = work.join("model").join(&name);
                let _ = std::fs::create_dir_all(at.parent().unwrap_or(&work));
                let _ = std::fs::write(at, t);
            }
            let (m, p) = match (&work_model, &work_plan) {
                (Some(m), Some(p)) => (m, p),
                _ => (&model, &plan),
            };
            // The functions overridden: as DIR keeps them, changed by
            // `--override` and `--compile` (the user's, 2026-12-22).
            let open = mitra_lang::plan::overridable(m, p);
            let mut kept = tasks::overrides(dir);
            for (asked, adding) in given.overrides.iter().map(|o| (o, true)).chain(given.compiles.iter().map(|c| (c, false))) {
                let flag = if adding { "--override" } else { "--compile" };
                let matching: Vec<&String> = match asked.strip_suffix('*') {
                    Some(prefix) => open.iter().filter(|o| o.starts_with(prefix)).collect(),
                    None => open.iter().filter(|o| *o == asked).collect(),
                };
                if matching.is_empty() {
                    let some: Vec<String> = open.iter().take(8).map(|o| format!("`{o}`")).collect();
                    let some = match some.is_empty() {
                        true => "none: no function of the model is compiled from a body of its own".to_string(),
                        false => format!("{}{}", some.join(", "), if open.len() > 8 { ", …" } else { "" }),
                    };
                    out!("error: `{flag} {asked}` names no function compiled from its body (one with a body, not your code linked); those are {some}");
                    return Ok(ExitCode::from(2));
                }
                for o in matching {
                    match adding {
                        true => kept.insert(o.clone()),
                        false => kept.remove(o),
                    };
                }
            }
            // An override of a function no longer compiled from a body: said, and dropped.
            for gone in kept.iter().filter(|k| !open.contains(k)) {
                out!("note: `{gone}` was overridden, and is no longer compiled from a body of its own: its override is dropped");
            }
            kept.retain(|k| open.contains(k));
            if !kept.is_empty() || dir.join("generate.lock").exists() {
                tasks::keep_overrides(dir, &kept)?;
            }
            let mut p = p.clone();
            mark_overrides(&mut p, &kept, dir);
            // Every function compiled from its body is offered: the
            // list, and the command that overrides one.
            if !open.is_empty() {
                let lines: String = open
                    .iter()
                    .map(|o| match kept.contains(o) {
                        true => format!("- `{o}`: overridden (`--compile {o}` gives it back)\n"),
                        false => format!("- `{o}`: compiled (`--override {o}`)\n"),
                    })
                    .collect();
                let _ = std::fs::create_dir_all(&work);
                let _ = std::fs::write(
                    work.join("compiled.md"),
                    format!(
                        "# Functions compiled from their body\n\nMitra writes the Rust of these from the body the model gives. Any of them can be overridden: its code is then written by hand or by an agent, as a task, and the body stays the model's answer, which that code must agree with (a test on the points of what it takes, its facts, its claims and the evals that reach it). Run the command that wrote DIR with `--override PATH` (or `--override Part::*`); `--compile PATH` gives one back. DIR's `generate.lock` keeps which are overridden.\n\n{lines}"
                    ),
                );
            }
            let ended = emit_out(m, &p, &view, &root, &settings.generate, &settings.toolchain(), &settings.dependencies, given.target.as_ref(), dir, &slices, &outcomes, &again.join(" "))?;
            if given.krate.is_some() || settings.generate.crates.is_empty() {
                return Ok(ended);
            }
            return Ok(other_crates(args, &root, &settings.generate.crates, ended));
        }
        // With `--out DIR`: the functions it overrides, said.
        if let Some(dir) = &given.out {
            mark_overrides(&mut plan, &tasks::overrides(dir), dir);
        }
        out!("{}", mitra_lang::plan::print(&plan).trim_end());
        return Ok(match plan.refused.is_empty() && plan.blocked.is_empty() {
            true => ExitCode::SUCCESS,
            false => ExitCode::from(1),
        });
    }
    if given.command == "ties" {
        let store = stores.read();
        return Ok(match mitra_rust_reader::ties::ties(&model, &code, store, given.all || given.missing) {
            Ok(view) if given.missing => {
                let (found, none) = mitra_rust_reader::ties::missing(&view);
                out!("{}", mitra_rust_reader::ties::print_missing(&found, &none).trim_end());
                ExitCode::SUCCESS
            }
            Ok(view) => {
                out!("{}", mitra_rust_reader::ties::print(&view, given.all).trim_end());
                ExitCode::SUCCESS
            }
            Err(e) => {
                out!("{}", stores.error(&e).trim_end());
                ExitCode::from(1)
            }
        });
    }
    // The report given, or the toolchain's `system` command run at the root and in the
    // crate of each `--code` folder outside it (the user's A,
    // 2026-12-19), their outputs one after the other; or none.
    let crates = test_crates(&root, &given.code, &code);
    let cargo = !crates.is_empty() && !given.no_test;
    let (report_name, report) = match &given.report {
        Some(r) => (r.display().to_string(), Some(read(r)?)),
        None if cargo => {
            let system = settings.toolchain().system;
            let mut text = String::new();
            for dir in &crates {
                text.push_str(&cargo_test(dir, &system)?);
                text.push('\n');
            }
            (system.join(" "), Some(text))
        }
        None => (String::new(), None),
    };
    let mut tests: Option<(usize, usize)> = None;
    let mut runs = vec![];
    if let Some(text) = &report {
        runs = reader::read_cargo_test(text);
        let passed = runs
            .iter()
            .filter(|r| r.outcome == reader::Outcome::Passed)
            .count();
        let failed = runs
            .iter()
            .filter(|r| r.outcome == reader::Outcome::Failed)
            .count();
        let ran = match given.report {
            Some(_) => format!("read {report_name}"),
            None => {
                let home = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
                let shown: Vec<String> = crates
                    .iter()
                    .map(|d| match *d == home {
                        true => root.display().to_string(),
                        false => relative_to(&home, d).display().to_string(),
                    })
                    .collect();
                format!("ran `{report_name}` in {}", shown.join(", "))
            }
        };
        out!(
            "{ran}: {} tests, {passed} passed, {failed} failed, {} ignored\n",
            runs.len(),
            runs.len() - passed - failed
        );
        tests = Some((runs.len(), failed));
    }
    // Code read with no report: its tests ran in none, and say so.
    let unreported = report.is_none() && !files.is_empty();
    let report = match report {
        None if unreported => Some(String::new()),
        r => r,
    };
    let store = stores.read();
    let (ties, ledger, reader_findings) = match reader::ledger(
        &model,
        &code,
        report.as_deref().map(|r| (report_name.as_str(), r)),
        store,
    ) {
        Ok(read) => read,
        Err(e) => {
            out!("{}", stores.error(&e).trim_end());
            return Ok(ExitCode::from(1));
        }
    };
    // Each store tie to a file that is no Rust, judged by the checker
    // whose `files` match it (gap 35).
    let (mut ties, mut ledger, mut reader_findings) = (ties, ledger, reader_findings);
    if !given.no_test && !settings.checkers.is_empty() {
        if let Some((name, text)) = store {
            let (more, found) = run_checkers(&model, &root, &settings.checkers, name, text);
            for line in more {
                out!("{line}");
            }
            ledger.measurements.extend(found.measurements);
            ledger.rulings.extend(found.rulings);
            reader_findings.extend(found.findings);
            ties.extend(found.ties);
        }
    }
    if let Some((name, text)) = store {
        reader_findings.extend(mitra_rust_reader::checked::unseen(&mut ledger, name, text));
    }
    reader_findings.iter_mut().for_each(|f| stores.placed(f));
    // A row at types the model never calls a generic at: the function
    // made at them (finding 46 E19).
    mitra_lang::generic::make_measured(&mut model, &ledger.measurements);
    if unreported && reader_findings.iter().any(|f| f.code == R005) {
        let why = match given.no_test {
            true => "`--no-test`",
            false => "no `--report`, and no `Cargo.toml` at the root or above a `--code` folder to run `cargo test` in",
        };
        out!("{why}: the tests in the code that measure ran in no report, and measured nothing\n");
    }
    if let Some(text) = &report {
        let mut first = reader::stopped(&report_name, text);
        first.extend(reader::unread(&report_name, text));
        reader_findings.splice(0..0, first);
    }
    model.ties = Vec::new();
    for t in ties {
        if !model.ties.contains(&t) {
            model.ties.push(t);
        }
    }
    let refused = evidence::check(&model, &ledger);
    let e = explain::explain(&model, &ledger, &settings.explain);
    // A failed test the model does not explain is said before all else: a
    // report with no contradiction would read as if all were well.
    let against = e.verdicts.iter().filter_map(|v| match &v.verdict {
        Verdict::Contradicted { against } => Some(against),
        _ => None,
    });
    let against = against.flatten().flatten().map(|t| t.by.clone()).collect();
    let unexplained = reader::unexplained(&report_name, &code, &runs, &ledger, &against);
    let failing = unexplained.len();
    for run in runs.iter().filter(|r| r.outcome == reader::Outcome::Failed) {
        reader_findings.retain(|f| f.code != R004 || !f.message.starts_with(&format!("the test `{}` ", run.name)));
    }
    reader_findings.splice(0..0, unexplained);
    // `asks` lists the asks only: what reading found is counted, and
    // explain shows it.
    let read_findings = reader_findings.len();
    if given.command != "asks" {
        for f in &reader_findings {
            out!("{f}\n");
        }
        // Said to who may not know it: no test of the report uses it.
        let used = report.as_deref().is_some_and(|r| r.contains("\nmitra: call ") || r.contains("\nmitra: unwritten "));
        if !used && reader_findings.iter().any(|f| f.code == R004) {
            out!("a test that asserts on a call is read once its module says `use mitra::assert_eq;` (R004)\n");
        }
    }
    errors_out(&refused);
    if given.command == "explain" {
        errors_out(&dangling);
    }
    let n = Numbers::of(&e, &settings.numbers);
    out!(
        "evidence: {} measurements, {} reviews, {} ties",
        ledger.measurements.len(),
        ledger.reviews.len(),
        model.ties.len()
    );
    // Tied tests that were ignored: shown, counted neither way (the
    // user's choice, 2026-12-21).
    let ignored = reader_findings.iter().filter(|f| f.code == R005 && f.message.contains("was ignored")).count();
    let ladder = explain::Ladder::of(&e, refused.len(), tests.filter(|(n, _)| *n > 0)).ignoring(ignored);
    match given.command.as_str() {
        "explain" => {
            unpinned_out(&model, &ledger, false);
            explain_out(&e, &n, read_findings, ignored)
        }
        "asks" => {
            unpinned_out(&model, &ledger, true);
            asks_out(&e, read_findings)
        }
        _ => blame_out(&model, &ledger, &e, &n, &settings.blame, failing),
    }
    if given.command != "blame" {
        out!("{ladder}");
    }
    if let Some(file) = &given.json {
        let errors: Vec<Error> = dangling.iter().chain(&refused).cloned().collect();
        write_json(file, &json::explain(&shown, &mitra_lang::print::statements(&model), &e, &n, &ladder, &errors, &reader_findings))?;
    }
    if given.command == "explain" && !dangling.is_empty() {
        out!("the model is not well formed: {}", incomplete(&dangling));
        return Ok(ExitCode::from(1));
    }
    // A blocking ask that stands: 3 (the user's C, 2026-12-06).
    let blocked = e.model.asks.iter().any(|a| a.blocking);
    Ok(match (refused.is_empty(), blocked && given.command != "blame") {
        (false, _) => ExitCode::from(1),
        (true, true) => ExitCode::from(3),
        (true, false) => ExitCode::SUCCESS,
    })
}

fn errors_out(errors: &[Error]) {
    for e in errors {
        out!("{e}\n");
    }
}

/// How many promises rest on nothing, said.
fn incomplete(errors: &[Error]) -> String {
    let of = |code| errors.iter().filter(|e| e.code == code).count();
    let promises = match of(mitra_lang::catalogue::M043) {
        0 => None,
        1 => Some("1 promise rests on nothing (M043)".to_string()),
        n => Some(format!("{n} promises rest on nothing (M043)")),
    };
    let functions = match of(mitra_lang::catalogue::M044) {
        0 => None,
        1 => Some("the model says nothing of 1 function (M044)".to_string()),
        n => Some(format!("the model says nothing of {n} functions (M044)")),
    };
    promises.into_iter().chain(functions).collect::<Vec<_>>().join(", ")
}

fn findings_out(findings: &[Finding]) {
    for f in findings {
        out!("{f}\n");
    }
}

/// Question 1.
/// `mitra mc` and `mitra search`: each claim's verdict over the paths
/// read, then the findings.
/// Where the function at `path` is written: its file, from the root,
/// and the line and column of its `fn`; with `at`, that place in its
/// file instead (a call its body makes).
fn site_of(model: &Model, project: &mitra_lang::parse::Project, source: &str, shown: &str, path: &str, at: Option<mitra_lang::simulation::Site>) -> Option<String> {
    let (part, name) = path.rsplit_once("::")?;
    let p = model.parts.iter().find(|p| p.name == part)?;
    let (file, text) = match &p.file {
        Some(f) if project.model.as_deref() != Some(f.as_str()) => {
            let text = project.files.iter().find(|(n, _)| n == f).map(|(_, t)| t.as_str())?;
            (f.clone(), text)
        }
        _ => (shown.to_string(), source),
    };
    if let Some(at) = at {
        return Some(format!("{file}:{}:{}", at.line, at.column));
    }
    let last = part.rsplit("::").next().unwrap_or(part);
    let from = ["subject", "environment"]
        .iter()
        .flat_map(|k| [format!("{k} {last} "), format!("{k} {last}\n"), format!("{k} record {last} "), format!("{k} enum {last} ")])
        .filter_map(|d| text.find(&d))
        .min()
        .unwrap_or(0);
    let at = from + text[from..].find(&format!("fn {name}("))?;
    let line = text[..at].matches('\n').count() + 1;
    let column = at - text[..at].rfind('\n').map_or(0, |n| n + 1) + 1;
    Some(format!("{file}:{line}:{column}"))
}

fn search_out(model: &Model, settings: &mitra_lang::search::Settings, given: &Given) -> ExitCode {
    use mitra_lang::search::{mc, mc_steps, search, Verdict};
    let mut settings = settings.clone();
    if let Some(n) = given.depth {
        settings.steps = n;
    }
    let settings = &settings;
    let report = match (given.command.as_str(), &given.steps) {
        ("mc", Some(step)) => match mc_steps(model, settings, step, given.init.as_deref()) {
            Ok(r) => r,
            Err(e) => {
                out!("error: {e}");
                return ExitCode::from(1);
            }
        },
        ("mc", None) => mc(model, settings, given.only.as_deref()),
        _ => search(model, settings, !given.keep_givens),
    };
    let (mut holds, mut read, mut fails, mut unknown) = (0, 0, 0, 0);
    for o in &report.outcomes {
        let said = match &o.verdict {
            Verdict::Holds => {
                holds += 1;
                "holds on every path".to_string()
            }
            Verdict::HoldsOnRead { paths, why } => {
                read += 1;
                format!("holds on the {paths} paths read, not shown: {why}")
            }
            Verdict::Fails => {
                fails += 1;
                "fails".to_string()
            }
            Verdict::Unknown { why } => {
                unknown += 1;
                format!("unknown: {why}")
            }
        };
        let excluded = match o.excluded {
            0 => String::new(),
            n => format!(" ({n} paths ruled out by promises)"),
        };
        out!("{}::{}: {said}{excluded}", o.at, o.claim);
    }
    // A function with no body: no run to read its claims on, so they are
    // read against each other's.
    let without = match (given.command.as_str(), &given.steps) {
        ("mc", None) => mitra_lang::together::together(model, settings, given.only.as_deref()),
        _ => vec![],
    };
    let mut apart = (0, 0, 0, 0);
    for t in &without {
        use mitra_lang::together::Said;
        let said = match &t.said {
            Said::Kept { inputs, with } => {
                apart.0 += 1;
                let with: Vec<String> = with.iter().map(|g| format!("`{g}`")).collect();
                let with = match with.is_empty() {
                    true => String::new(),
                    false => format!(", read with those of {}", with.join(", ")),
                };
                match inputs {
                    1 => format!("some result keeps its claims{with}"),
                    n => format!("some result keeps its claims at each of the {n} inputs tried{with}"),
                }
            }
            Said::Clash { call, .. } => {
                apart.1 += 1;
                format!("no result keeps its claims at `{call}`")
            }
            Said::Unknown { why } => {
                apart.2 += 1;
                format!("not told whether a result keeps its claims: {why}")
            }
            Said::Nothing => {
                apart.3 += 1;
                "nothing to check, the model says nothing of what it gives".to_string()
            }
        };
        out!("{}: no body: {said}", t.at);
    }
    out!("");
    findings_out(&report.findings);
    findings_out(&without.iter().filter_map(|t| t.finding()).collect::<Vec<_>>());
    if !without.is_empty() {
        let (kept, clash, unknown, nothing) = apart;
        out!(
            "{} functions with no body, their results left to the system: claims kept together {kept}, never {clash}, not told {unknown}, no claims {nothing}",
            without.len()
        );
    }
    out!(
        "{}: {} claims, {holds} hold, {read} hold on the paths read, {fails} fail, {unknown} unknown; {} paths",
        given.command,
        report.outcomes.len(),
        report.runs
    );
    ExitCode::SUCCESS
}

/// What a run says, written for another program to read.
fn write_json(file: &Path, said: &json::Json) -> Result<(), String> {
    std::fs::write(file, format!("{said}\n")).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

fn check_out(model: &Model, settings: &agree::Settings, dangling: &[Error], json: Option<(&Path, &str)>) -> Result<ExitCode, String> {
    errors_out(dangling);
    let (agreed, findings) = agree::agree(model, settings);
    findings_out(&findings);
    for h in agree::hints(&agreed) {
        out!("{h}\n");
    }
    let holds = agreed
        .iter()
        .filter(|a| a.agreement == agree::Agreement::Holds)
        .count();
    let open = agreed.iter().filter(|a| matches!(a.agreement, agree::Agreement::Open { .. })).count();
    let formed = match dangling.is_empty() {
        true => "well formed".to_string(),
        false => format!("not well formed, {}", incomplete(dangling)),
    };
    out!(
        "check: {formed}; agree: {} comparisons, {holds} hold, {}{} findings",
        agreed.len(),
        match open {
            0 => String::new(),
            n => format!("{n} left to the system, "),
        },
        findings.len()
    );
    // The promises no evals can make strong, said once (the user's
    // design, 2026-12-22): no finding, no exit code.
    let (none, all) = mitra_lang::strength::without_evals(model);
    if none > 0 {
        out!("{none} of {all} promises rest on no evals, so none of them can be strong: `mitra asks` writes a first scenario for each");
    }
    if let Some((file, name)) = json {
        write_json(file, &json::check(name, agreed.len(), holds, open, dangling, &findings))?;
    }
    Ok(match dangling.is_empty() {
        true => ExitCode::SUCCESS,
        false => ExitCode::from(1),
    })
}

/// What a set of takings rests on, for a person: counts for the
/// ledger's, voices, and how many only the model says (a link no one
/// reviewed among them).
fn rest_summary(rest: Option<&std::collections::BTreeSet<Taking>>) -> (u64, Vec<String>, usize) {
    let Some(rest) = rest else {
        return (0, vec![], 0);
    };
    let mut voices: Vec<String> = Vec::new();
    let (mut runs, mut assumed) = (0, 0);
    for t in rest {
        if t.by == MODEL || t.by == LINK {
            assumed += 1;
            continue;
        }
        // Said on its own: a way the code went, as the model reads it,
        // and a run assumed to show the ensure it judged.
        if t.by == PATH || t.by == SHOWS {
            continue;
        }
        runs += t.count;
        if !voices.contains(&t.by) {
            voices.push(t.by.clone());
        }
    }
    (runs, voices, assumed)
}

/// Question 2.
fn explain_out(e: &Explanation, n: &Numbers, read: usize, ignored: usize) {
    let (mut explained, mut contradicted, mut unsupported) = (0, 0, 0);
    let (mut assumed_n, mut waiting) = (0, 0);
    for v in &e.verdicts {
        let word = match &v.verdict {
            Verdict::Explained => {
                explained += 1;
                "explained"
            }
            Verdict::Assumed { links, tests, .. } => {
                assumed_n += 1;
                if !links.is_empty() || !tests.is_empty() {
                    waiting += 1;
                }
                "assumed"
            }
            Verdict::Contradicted { .. } => {
                contradicted += 1;
                "contradicted"
            }
            Verdict::Unsupported => {
                unsupported += 1;
                "unsupported"
            }
        };
        let b = n.prop(&v.prop);
        let (r_for, r_against) = n.strongest_rests(&v.prop);
        let (runs, mut voices, assumed) = rest_summary(r_for);
        let (against, _, _) = rest_summary(r_against);
        if voices.len() > 3 {
            let more = voices.len() - 3;
            voices.truncate(3);
            voices.push(format!("{more} more"));
        }
        let mut said = vec![format!("{runs} for"), format!("{against} against")];
        // A way a measured run went, read by the model (finding 14):
        // said on the line, for or against.
        let ways = [r_for, r_against]
            .into_iter()
            .flatten()
            .flatten()
            .filter(|t| t.by == PATH)
            .count();
        let ways_said = match ways {
            0 => None,
            1 => Some("assuming 1 way the code went as the model reads it".to_string()),
            n => Some(format!(
                "assuming {n} ways the code went as the model reads it"
            )),
        };
        // A run that judged an ensure, no one reviewed (finding 1).
        let tests = [r_for, r_against]
            .into_iter()
            .flatten()
            .flatten()
            .filter(|t| t.by == SHOWS)
            .count();
        let tests_said = match tests {
            0 => None,
            1 => Some("assuming 1 run shows the promise it judged".to_string()),
            n => Some(format!("assuming {n} runs show the promise they judged")),
        };
        match &v.verdict {
            // What it assumes, and what a review would lift.
            Verdict::Assumed {
                links,
                requires,
                paths,
                ..
            } => {
                let many = |n: usize, one: &str, more: &str| match n {
                    1 => format!("1 {one}"),
                    _ => format!("{n} {more}"),
                };
                let mut what = Vec::new();
                if !links.is_empty() {
                    let n = many(links.len(), "link", "links");
                    what.push(format!("{n} to review"));
                }
                if !requires.is_empty() {
                    let n = many(requires.len(), "require", "requires");
                    what.push(format!("{n} the world gives"));
                }
                if !paths.is_empty() && what.is_empty() {
                    said.extend(ways_said.clone());
                } else if !what.is_empty() {
                    said.push(format!("assuming {}", what.join(" and ")));
                    if !paths.is_empty() {
                        said.extend(ways_said.clone());
                    }
                }
                said.extend(tests_said.clone());
            }
            _ if ways > 0 || tests > 0 => {
                said.extend(ways_said.clone());
                said.extend(tests_said.clone());
                if assumed > 0 {
                    said.push(format!("{assumed} only the model says"));
                }
            }
            _ if assumed > 0 => said.push(format!("{assumed} only the model says")),
            _ => {}
        }
        // Proved, and still not shown of the system: the two are apart.
        let proved = |c: &mitra_lang::columns::Column| {
            c.said == mitra_lang::columns::Said::Proved && v.prop == mitra_lang::judgement::Prop::Named(c.at.to_string())
        };
        if v.verdict == Verdict::Unsupported && e.model.columns.iter().any(proved) {
            said.push("proved in the model".to_string());
        }
        said.extend(voices);
        // A promise that does not stand: the piece under it that does not.
        let held = e.held_back.iter().find(|(at, _)| v.prop == mitra_lang::judgement::Prop::Named(at.to_string()));
        if let Some((_, (piece, broken))) = held {
            let how = if *broken { "contradicted" } else { "unsupported" };
            said.push(format!("it rests on `{piece}`, {how}"));
        }
        // A promise standing: how strong, and the first thing it lacks.
        let strength = e.strengths.iter().find(|s| v.prop == mitra_lang::judgement::Prop::Named(s.at.to_string()));
        let word = match strength {
            Some(s) => {
                if let Some(first) = s.missing().first() {
                    said.push(format!("{}: {first}", s.strength));
                }
                format!("{word} {}", s.strength)
            }
            None => word.to_string(),
        };
        out!(
            "{word:<12} {} {:.2} (b {:.2}, d {:.2}, u {:.2}: {})",
            print::print_prop(&v.prop),
            b.expected(),
            b.b,
            b.d,
            b.u,
            said.join(", ")
        );
    }
    out!();
    findings_out(&e.findings);
    for h in &e.hints {
        out!("{h}\n");
    }
    for a in &e.asks {
        out!("{a}\n");
    }
    model_out(e);
    let ignored = match ignored {
        0 => String::new(),
        k => format!("; {}", explain::ignored(k)),
    };
    out!(
        "explain: {} propositions, {explained} explained, {assumed_n} assumed ({waiting} waiting on a review), {contradicted} contradicted, {unsupported} unsupported; {} findings, {} hints, {} reviews asked{ignored}",
        e.verdicts.len(),
        // Of explain and of reading the code and the report, both
        // printed above (finding 58 B).
        e.findings.len() + read,
        e.hints.len(),
        e.asks.len()
    );
}

/// The model column (the user's rules, 2026-12-05): what Mitra's runs
/// on the model say of each statement, beside what the system was
/// measured to do, and the tests the model asks for.
fn model_out(e: &Explanation) {
    use mitra_lang::columns::Said;
    let side = &e.model;
    if side.columns.is_empty() && side.asks.is_empty() && e.model_reviews.is_empty() {
        return;
    }
    let system: std::collections::BTreeMap<String, &'static str> = e
        .verdicts
        .iter()
        .map(|v| {
            let word = match v.verdict {
                Verdict::Explained => "explained",
                Verdict::Assumed { .. } => "assumed",
                Verdict::Contradicted { .. } => "contradicted",
                Verdict::Unsupported => "unsupported",
            };
            (print::print_prop(&v.prop), word)
        })
        .collect();
    let (mut proved, mut read, mut broken, mut reviewed, mut unknown, mut lent) = (0, 0, 0, 0, 0, 0);
    out!("model column: what Mitra's runs on the model say, apart from the system");
    for c in &side.columns {
        let (word, why) = match &c.said {
            Said::Proved => {
                proved += 1;
                ("proved", None)
            }
            Said::Read { paths, why } => {
                read += 1;
                ("read", Some(format!("true on the {paths} paths read, not all: {why}")))
            }
            Said::Contradicted { why } => {
                broken += 1;
                ("contradicted", Some(why.clone()))
            }
            Said::Reviewed => {
                reviewed += 1;
                ("reviewed", None)
            }
            Said::Unknown { why } => {
                unknown += 1;
                ("unknown", Some(why.clone()).filter(|w| !w.is_empty()))
            }
        };
        let mut said = vec![c.by.join(", ")];
        if let Some(cases) = &c.cases {
            let all = match cases.whole {
                true => "",
                false => " read",
            };
            said.push(format!("{} of {} cases{all} measured on the system", cases.measured, cases.read));
        }
        if c.lent {
            lent += 1;
            said.push("lent to the system".to_string());
        }
        let at = c.at.to_string();
        let sys = system.get(&at).copied().unwrap_or("-");
        out!("{word:<12} {at} (system: {sys}; {})", said.join("; "));
        if let Some(why) = why {
            out!("             {why}");
        }
    }
    out!();
    if !e.model_reviews.is_empty() {
        let places: Vec<String> = e.model_reviews.iter().map(|i| format!("reviews::{i}")).collect();
        out!(
            "note: {} reviews name no test and no tie: they count for the model only. Add `seeing \"test:…\"` to one that read the code: {}\n",
            places.len(),
            places.join(", ")
        );
    }
    for a in side.asks.iter().take(side.shown) {
        out!("{a}\n");
    }
    out!(
        "model: {} statements, {proved} proved, {read} true on the paths read, {broken} contradicted, {reviewed} reviewed, {unknown} unknown; {lent} lent to the system; {} tests asked{}",
        side.columns.len(),
        side.asks.len(),
        match side.asks.len().saturating_sub(side.shown) {
            0 => String::new(),
            n => format!(" ({n} not shown, `[explain] asks`: `mitra asks` lists them all)"),
        }
    );
}

/// The reviews of the store that say no pin: each counts whatever the
/// model says now, so it is said, and `mitra asks` writes each with the
/// pin of what it is of now. The reader reads its ties at each run.
fn unpinned_out(model: &mitra_lang::model::Model, ledger: &evidence::Ledger, each: bool) {
    let loose: Vec<&evidence::Review> =
        ledger.reviews.iter().filter(|r| r.pin.is_none() && r.by != mitra_rust_reader::shape::VOICE).collect();
    if loose.is_empty() {
        return;
    }
    let of = match loose.len() {
        1 => "1 review has no pin: it counts whatever changed since it was written".to_string(),
        n => format!("{n} reviews have no pin: they count whatever changed since they were written"),
    };
    if !each {
        out!("note: {of}; `mitra asks` writes the pin of each, to add once it is read again\n");
        return;
    }
    out!("note: {of}. Read each again, then write it with its pin:\n");
    let pins = mitra_lang::pin::Pins::of(model);
    for r in loose {
        out!("    {}", mitra_lang::store::print_review(&evidence::Review { pin: Some(pins.pin(r)), ..r.clone() }));
    }
    out!();
}

/// `mitra asks`: every ask of explain, by kind, none left out: the
/// reviews the model needs (X012), then the tests the model says to run
/// on the system so that the two are checked to match (X017 to X020).
fn asks_out(e: &Explanation, read: usize) {
    use mitra_lang::catalogue::entry_of;
    let all: Vec<&mitra_lang::catalogue::Ask> = e.asks.iter().chain(&e.model.asks).collect();
    let mut codes: Vec<_> = all.iter().map(|a| a.code).collect();
    codes.sort();
    codes.dedup();
    for code in &codes {
        let of: Vec<&&mitra_lang::catalogue::Ask> = all.iter().filter(|a| a.code == *code).collect();
        let title = entry_of(*code).map_or("", |e| e.title);
        out!("== {code}: {title} ({})\n", of.len());
        for a in of {
            out!("{a}\n");
        }
    }
    if !e.model_reviews.is_empty() {
        let places: Vec<String> = e.model_reviews.iter().map(|i| format!("reviews::{i}")).collect();
        out!(
            "note: {} reviews name no test and no tie: they count for the model only. Add `seeing \"test:…\"` to one that read the code: {}\n",
            places.len(),
            places.join(", ")
        );
    }
    let by: Vec<String> = codes
        .iter()
        .map(|c| format!("{} {c}", all.iter().filter(|a| a.code == *c).count()))
        .collect();
    out!(
        "asks: {} ({}); not shown here: {} findings of explain, {read} of reading the code and the report (`mitra explain` shows them)",
        all.len(),
        match by.is_empty() {
            true => "none".to_string(),
            false => by.join(", "),
        },
        e.findings.len()
    );
}

/// A suspect, for a person.
fn suspect_text(ledger: &evidence::Ledger, e: &Explanation, s: &Suspect) -> String {
    match s {
        Suspect::Measurement(i) => {
            let m = &ledger.measurements[*i];
            let outputs: Vec<String> = m
                .outputs
                .iter()
                .map(|(p, v)| format!("{p} = {}", print::value(v)))
                .collect();
            let seen = if m.seen { "saw" } else { "did not see" };
            // Measurements that say the same are one suspect.
            let all: Vec<String> = match e.same.get(i) {
                Some(same) => same.iter().map(usize::to_string).collect(),
                None => vec![i.to_string()],
            };
            format!(
                "measurements::{} ({}, {seen} {})",
                all.join(" and "),
                m.by,
                outputs.join(", ")
            )
        }
        Suspect::Review(i) => {
            let r = &ledger.reviews[*i];
            let says = if r.holds { "holds" } else { "fails" };
            format!("reviews::{i} ({}: {} {says})", r.by, r.said())
        }
        Suspect::Taking(t) => {
            let source = match e.sources.get(t) {
                Some(Source::Model) | None => "only the model says it",
                Some(Source::Proof) => "a proof the checker took",
                Some(Source::Named) => "a require naming an ensure, the checker took",
                Some(Source::Link) => "a link no one reviewed, taken as written",
                Some(Source::Path(_)) => {
                    "read where the model's run called it: the code assumed to go that way"
                }
                Some(Source::Shows) => {
                    "a run that judged an ensure, assumed to show it: no one reviewed"
                }
                Some(Source::Ruling(_)) => "what a run said of an ensure",
                Some(Source::Lent) => {
                    "the model proves it on every case and a measured run took each: the code assumed to decide as the model does"
                }
                Some(Source::Written) => "a rule explain wrote, the checker took",
                Some(Source::Measurement(_) | Source::Review(_)) => "evidence",
            };
            format!("{} ({source})", print::print_prop(&t.prop))
        }
    }
}

/// Question 3.
fn blame_out(
    model: &Model,
    ledger: &evidence::Ledger,
    e: &Explanation,
    n: &Numbers,
    settings: &blame::Settings,
    unexplained: usize,
) {
    let b = blame::blame(model, e, settings);
    if b.conflicts.is_empty() {
        match unexplained {
            0 => out!("blame: nothing conflicts, nothing to blame"),
            1 => out!("blame: nothing Mitra read conflicts, but 1 failed test is not explained (R020, above): start there"),
            n => out!("blame: nothing Mitra read conflicts, but {n} failed tests are not explained (R020, above): start there"),
        }
        findings_out(&b.findings);
        return;
    }
    let ranked = n.rank(&b);
    for (i, (d, doubt)) in ranked.iter().enumerate() {
        let drop: Vec<String> = d
            .suspects
            .iter()
            .map(|s| suspect_text(ledger, e, s))
            .collect();
        out!(
            "diagnosis {} (doubt {doubt:.2}): drop {}",
            i + 1,
            drop.join("; ")
        );
    }
    out!();
    findings_out(&b.findings);
    let which = match b.complete {
        true => format!("{} diagnoses", ranked.len()),
        false => format!("the first {} diagnoses", ranked.len()),
    };
    out!("blame: {} conflicts, {which}", b.conflicts.len());
}

/// `mitra generate --out DIR`: the plan's program written as a Rust
/// crate, `DIR/Cargo.toml` and `DIR/src/main.rs`, on `mitra-std`. Refused
/// (exit 1, nothing written) when the plan or the emitter refuses.
/// `generate --out DIR`: the crate, written. `src/lib.rs` holds every
/// part; each `main` is a program on it, `src/bin/NAME.rs` (named after
/// its part, or after the crate when it is the only one); `target`
/// keeps one program (`--bin`), or none (`--lib`). Refused, nothing is
/// written.
fn emit_out(
    model: &Model,
    plan: &mitra_lang::plan::Plan,
    view: &mitra_rust_reader::ties::TiesView,
    root: &Path,
    settings: &mitra_store::settings::Generate,
    toolchain: &mitra_store::settings::Toolchain,
    manifest: &[mitra_store::settings::Dependency],
    target: Option<&Option<String>>,
    dir: &Path,
    slices: &BTreeMap<String, tasks::Slice>,
    outcomes: &BTreeMap<String, bodies::Outcome>,
    again: &str,
) -> Result<ExitCode, String> {
    // A test of an evals block tied to a test of yours is run by the
    // crate that holds yours, never called from the crate written: its
    // tie makes that crate no dependency (ouivibe's 65: your crate may be
    // built on the one written, and the two would be a cycle).
    let a_test = |item: &str| plan.steps.iter().any(|s| s.way == mitra_lang::plan::Way::Test && s.path == item);
    let mut ties: BTreeMap<String, String> = view.ties.iter().map(|t| (t.item.to_string(), t.at.path.join("/"))).filter(|(item, _)| !a_test(item)).collect();
    // Code compiled for tests only (under `#[cfg(test)]`, or in a
    // `tests` folder) can be called by no crate: an environment only
    // tests meet is no part of the program; any other function tied there
    // is to generate.
    let of_tests: BTreeSet<String> = view
        .ties
        .iter()
        .filter(|t| view.of_tests.contains(&t.at) || in_tests_folder(root, &t.at.path))
        .map(|t| t.item.to_string())
        .filter(|item| ties.contains_key(item))
        .collect();
    let mut plan = plan.clone();
    mitra_lang::plan::leave_out(model, &mut plan, &of_tests);
    for item in &of_tests {
        let place = ties.remove(item).unwrap_or_default();
        if plan.steps.iter().any(|s| s.path == *item && matches!(s.way, mitra_lang::plan::Way::Link | mitra_lang::plan::Way::World)) {
            out!("note: `{item}` is tied to `{place}`, compiled for tests only, which no program can call: generate writes it");
        }
    }
    let plan = &plan;
    // Tied code in a library crate is that crate's: the program depends
    // on it and calls it there.
    let mut crates = BTreeMap::new();
    let mut depends: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut in_programs = vec![];
    for (item, place) in &ties {
        let segs: Vec<&str> = place.split('/').collect();
        let Some(k) = segs.iter().position(|s| s.ends_with(".rs")) else { continue };
        let file = segs[..=k].join("/");
        match crate_of(&root.join(&file)) {
            Code::Library { package, dir, module } => {
                crates.insert(file, module);
                depends.insert(package, dir);
            }
            // A program's own code cannot be called by another program:
            // generate writes the function (the user's target,
            // 2026-12-19: generate writes all the program uses; a program
            // written by hand beside it is a stopgap). A body compiled is
            // written anyway: its tie is no link, said of no one.
            Code::Program => {
                let compiled = plan.steps.iter().any(|st| st.path == *item && st.way != mitra_lang::plan::Way::Link);
                in_programs.push((item.clone(), place.clone(), compiled));
            }
            Code::Loose => {}
        }
    }
    for (item, place, compiled) in &in_programs {
        if !compiled {
            out!("note: `{item}` is tied to `{place}`, a program's own code, which no other program can call: generate writes it");
        }
        ties.remove(item);
    }
    // Which inputs each linked function's code takes by reference.
    let mut borrows = BTreeMap::new();
    // And its signature, held to the model's below.
    let mut signatures: BTreeMap<String, ((Vec<String>, String), String)> = BTreeMap::new();
    // A function linked through the part it is in, tied whole, is that
    // code's own function of its name.
    let mut places = ties.clone();
    // (an environment's function too: its code may be in an impl of a
    // trait, `impl Network for Internet`).
    for step in plan.steps.iter().filter(|s| matches!(s.way, mitra_lang::plan::Way::Link | mitra_lang::plan::Way::World)) {
        if let Some((part, name)) = step.path.rsplit_once("::") {
            if let (false, Some(at)) = (places.contains_key(&step.path), ties.get(part)) {
                places.insert(step.path.clone(), format!("{at}/{name}"));
            }
        }
    }
    // Each method of a contract tied to the user's trait, read there.
    for c in &model.contracts {
        if let Some(at) = ties.get(&c.name) {
            for f in &c.functions {
                places.entry(format!("{}::{}", c.name, f.name)).or_insert(format!("{at}/{}", f.name));
            }
        }
    }
    for (item, place) in &places {
        let segs: Vec<&str> = place.split('/').collect();
        let Some(k) = segs.iter().position(|s| s.ends_with(".rs")) else { continue };
        let Ok(text) = std::fs::read_to_string(root.join(segs[..=k].join("/"))) else { continue };
        if let Some(sig) = code_signature(&text, &segs[k + 1..]) {
            signatures.insert(item.clone(), (sig, place.clone()));
        }
        if let Some(lent) = lent_inputs(&text, &segs[k + 1..]) {
            borrows.insert(item.clone(), lent);
        }
        // What it gives, when it is lent (`&T`, `Option<&T>`): the
        // calls of it make it owned, as the model gives it (ouivibe's 53).
        if let Some((_, gives)) = code_signature(&text, &segs[k + 1..]) {
            let gives = gives.replace(' ', "");
            if gives.starts_with('&') || gives.starts_with("Option<&") {
                borrows.insert(format!("->{item}"), vec![gives]);
            }
        }
    }
    // Your code linked to a function, held to the model's signature:
    // other inputs, or a number of another kind, is a disagreement of
    // yours to settle, said as such (not a fault of the emitter's later).
    // (A function with a body, tied, that the crate calls where it is, is
    // your code too.)
    let mut disagree: Vec<Error> = vec![];
    // (A test of an evals block tied to a test of yours is never called.)
    let called = |s: &&mitra_lang::plan::Step| matches!(s.way, mitra_lang::plan::Way::Link | mitra_lang::plan::Way::World) || (s.way != mitra_lang::plan::Way::Test && borrows.contains_key(&s.path));
    for step in plan.steps.iter().filter(called) {
        let (Some(((inputs, gives), place)), Some((part, name))) = (signatures.get(&step.path), step.path.rsplit_once("::")) else { continue };
        let Some(f) = model.parts.iter().find(|p| p.name == part).and_then(|p| p.functions.iter().find(|f| mitra_lang::emit::strip_instance(&f.name) == name)) else { continue };
        if !f.params.is_empty() {
            continue;
        }
        let at = mitra_lang::model::Path::to(&step.path.split("::").collect::<Vec<_>>());
        let mut say = |what: String| disagree.push(Error { code: mitra_lang::catalogue::G009, at: at.clone(), message: match what.contains(": write") {
            // The way to agree is said already.
            true => format!("your code for `{}` at `{place}` {what}", step.path),
            false => format!("your code for `{}` at `{place}` {what}: change the code or the model so that they agree", step.path),
        } });
        if inputs.len() != f.takes.len() {
            say(format!("takes {} inputs, and the model's function {}", inputs.len(), f.takes.len()));
            continue;
        }
        for (k, ((n, t), code)) in f.takes.iter().zip(inputs).enumerate() {
            // A method of your code taking first what the model's function
            // takes first: called as a function (`Failure::message(f)`).
            if k == 0 && n != "self" && code.ends_with("self") {
                continue;
            }
            if (n == "self") != code.ends_with("self") {
                say(match n == "self" {
                    true => "takes no `self`, and the model's function does".to_string(),
                    false => format!("takes `{code}` where the model's function takes `{n}`"),
                });
                break;
            }
            if let Some(why) = numbers_differ(t, code) {
                say(format!("takes `{n}` as `{code}`, {why}"));
            }
        }
        if let Some(why) = numbers_differ(&f.gives.1, gives) {
            say(format!("gives `{gives}`, {why}"));
        }
    }
    // The types of your code tied to the model's that derive `Copy`: read
    // where they are, not cloned (clippy's `clone_on_copy`).
    let mut copies = BTreeSet::new();
    for (item, place) in &ties {
        let segs: Vec<&str> = place.split('/').collect();
        let Some(k) = segs.iter().position(|s| s.ends_with(".rs")) else { continue };
        let Ok(text) = std::fs::read_to_string(root.join(segs[..=k].join("/"))) else { continue };
        if segs.last().is_some_and(|name| derives_copy(&text, name)) {
            copies.insert(item.clone());
        }
    }
    // What every type written derives besides Mitra's own: a derive of
    // another crate needs that crate allowed by mitra.toml (G013).
    for d in &settings.derives {
        let Some((owner, _)) = d.split_once("::") else { continue };
        if ["std", "core"].contains(&owner) {
            continue;
        }
        let listed = manifest.iter().find(|m| m.name.replace('-', "_") == owner);
        let why = match listed.map(|m| m.usage) {
            None => format!("`{owner}` is not in mitra.toml's `[dependencies]`: list it there, `{owner} = \"1\"`"),
            Some(mitra_store::settings::Usage::Refused) => format!("mitra.toml refuses `{owner}`: allow it, or take `{d}` out of `derives`"),
            Some(_) => continue,
        };
        out!("error[{}]: `[generate] derives` asks `{d}` of every type written, and {why}", mitra_lang::catalogue::G013);
        return Ok(ExitCode::from(1));
    }
    // Each attribute of mitra.toml on a type or a field the crate writes
    // (G014 otherwise: an attribute on nothing is said, never dropped).
    let mut types: BTreeSet<String> = BTreeSet::new();
    for p in &model.parts {
        for (name, fields) in p.records.iter().map(|r| (&r.name, r.fields.clone().unwrap_or_default().into_iter().map(|(n, _)| n).collect::<Vec<_>>())).chain(p.enums.iter().map(|e| (&e.name, vec![]))) {
            let path = match *name == p.name {
                true => p.name.clone(),
                false => mitra_lang::model::Path::to(&[&p.name, mitra_lang::model::own(name)]).to_string(),
            };
            // Your type, tied: the crate uses it, and writes no attribute.
            if ties.contains_key(&path) {
                continue;
            }
            for f in fields {
                types.insert(format!("{path}::{f}"));
            }
            types.insert(path);
        }
    }
    if let Some((at, _)) = settings.attributes.iter().find(|(at, _)| !types.contains(at)) {
        out!("error[{}]: `[generate.attributes]` gives `{at}` attributes, and the crate writes no type or field `{at}`: name a record or enum of the model (`Pairing`), or one of its fields (`Pairing::token_hash`)", mitra_lang::catalogue::G014);
        return Ok(ExitCode::from(1));
    }
    // Verus's library, which the lines for Verus read: its version goes
    // with the Verus installed, so mitra.toml says it.
    if settings.prove {
        let listed = manifest.iter().find(|m| m.name == "vstd");
        let why = match listed.map(|m| m.usage) {
            None => "`vstd`, Verus's library, is not in mitra.toml's `[dependencies]`: list it there, at the version of your Verus, `vstd = \"=0.0.0-2026-12-20-0236\"`",
            Some(mitra_store::settings::Usage::Refused) => "mitra.toml refuses `vstd`, Verus's library: allow it, or take `prove = true` out",
            Some(_) => "",
        };
        if !why.is_empty() {
            out!("error[{}]: `[generate] prove` asks Verus to prove the crate written, and {why}", mitra_lang::catalogue::G017);
            return Ok(ExitCode::from(1));
        }
    }
    let mut emitted = mitra_lang::emit::emit(model, plan, &ties, &crates, &borrows, &copies, &root.display().to_string(), &mitra_lang::emit::Asked { derives: settings.derives.clone(), attributes: settings.attributes.clone(), observe: settings.observe, prove: settings.prove });
    // A function overridden because a check refused its compiled Rust:
    // what the check said, in its task.
    for t in emitted.tasks.iter_mut().filter(|t| !t.draft.is_empty()) {
        if let Ok(said) = std::fs::read_to_string(root.join(settings.work()).join(format!("overrides/{}.txt", t.id))) {
            t.why = said;
        }
    }
    // A function tied to code that is to generate all the same: why.
    for t in emitted.tasks.iter().filter(|t| !t.why.is_empty() && t.draft.is_empty()) {
        out!("note: `{}` is tied to your code, and is to generate: {}", t.path, t.why);
    }
    // A type to write that your code already has, untied: the code you
    // link uses yours, so the crate's own would not be it. Said, with
    // the tie to write (as `mitra ties --missing` says it).
    // A type the crate writes itself, from the model, is the same.
    let (missing, _) = mitra_rust_reader::ties::missing(view);
    let written = |p: &str| model.parts.iter().any(|q| q.name == p && (!q.records.is_empty() || !q.enums.is_empty()) && !q.file.as_deref().is_some_and(|f| f.starts_with("std/")));
    let tasks: std::collections::BTreeSet<&str> = emitted.tasks.iter().filter(|t| t.record).map(|t| t.path.as_str()).collect();
    for m in missing.iter().filter(|m| tasks.contains(m.item.as_str()) || written(&m.item)) {
        let what = match tasks.contains(m.item.as_str()) {
            true => "a type to write",
            false => "a type the crate writes from the model",
        };
        for (file, line, code) in &m.at {
            out!("note: `{}` is {what}, and your code has `{code}` ({file}:{line}): tie it, `// mitra: implements {}` above it, so that the crate uses yours", m.item, m.item);
        }
    }
    let folder = std::fs::canonicalize(root).ok().and_then(|r| r.file_name().map(|n| n.to_string_lossy().to_string()));
    // Not named: the root's folder, or, when that is the crate its tied
    // code is in, that name with `-generated`.
    let name = settings.name.clone().unwrap_or_else(|| {
        let folder = folder.unwrap_or_else(|| "program".to_string());
        match depends.contains_key(&folder) {
            true => format!("{folder}-generated"),
            false => folder,
        }
    });
    let library = name.replace('-', "_");
    // Each program: its name and the call of its `main`.
    let mut programs: Vec<(String, String, String)> = emitted
        .mains
        .iter()
        .map(|(entry, call)| {
            let part = entry.rsplit_once("::").map(|(p, _)| p).unwrap_or("");
            let program = match emitted.mains.len() {
                1 => name.clone(),
                _ => mitra_lang::check::binary(part),
            };
            (program, entry.clone(), call.clone())
        })
        .collect();
    match target {
        Some(Some(chosen)) => {
            if !programs.iter().any(|(p, _, _)| p == chosen) {
                let known: Vec<String> = programs.iter().map(|(p, e, _)| format!("`{p}` (`{e}`)")).collect();
                let known = match known.is_empty() {
                    true => "none: the model has no `main`, it is a library".to_string(),
                    false => known.join(", "),
                };
                out!("error: no program `{chosen}`; the model's programs are {known}");
                return Ok(ExitCode::from(1));
            }
            programs.retain(|(p, _, _)| p == chosen);
        }
        Some(None) => programs.clear(),
        None => {}
    }
    let refused: Vec<&Error> = plan.refused.iter().chain(&disagree).chain(&emitted.refused).collect();
    if !refused.is_empty() || !plan.blocked.is_empty() {
        for e in &refused {
            out!("{e}\n");
        }
        findings_out(&plan.blocked);
        out!("generate: {} refused, {} blocked (the model contradicts itself), nothing written", refused.len(), plan.blocked.len());
        return Ok(ExitCode::from(1));
    }
    if depends.contains_key(&name) {
        out!("error: the crate written would be `{name}`, as the crate its tied code is in: name it in mitra.toml, `[generate] name = \"{name}-generated\"`");
        return Ok(ExitCode::from(1));
    }
    let std_crate = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/mitra-std");
    let std_crate = std::fs::canonicalize(std_crate).map(|p| p.display().to_string()).unwrap_or(std_crate.to_string());
    // The library is a Rust one too when it is another kind: the
    // programs are built on it.
    let mut kinds = vec!["\"rlib\"".to_string()];
    if settings.library != mitra_store::settings::Library::Rust {
        kinds.push(format!("\"{}\"", settings.library.crate_type()));
    }
    let mut cargo = format!(
        "# Written by `mitra generate`: change the model, not this file.\n[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\nautobins = false\n\n[lib]\nname = \"{library}\"\npath = \"src/lib.rs\"\ncrate-type = [{}]\n",
        kinds.join(", ")
    );
    for (program, entry, _) in &programs {
        cargo.push_str(&format!("\n# `{entry}`\n[[bin]]\nname = \"{program}\"\npath = \"src/bin/{program}.rs\"\n"));
    }
    // The crates `[generate] derives` names, their derive macros on
    // (gap 56); serde's turns on mitra-std's too (`BigInt`, `Exit`).
    let derived: BTreeSet<&str> = settings.derives.iter().filter_map(|d| d.split_once("::")).map(|(c, _)| c).filter(|c| !["std", "core"].contains(c)).collect();
    let derived: Vec<&mitra_store::settings::Dependency> = manifest.iter().filter(|m| derived.contains(m.name.replace('-', "_").as_str())).collect();
    let std_features = if derived.iter().any(|m| m.name == "serde") { ", features = [\"serde\"]" } else { "" };
    // `observe`: how the types written print themselves in a row, for the
    // tests of the crates built on this one (gap 66).
    let (observe, features) = match settings.observe {
        true => {
            let test_crate = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/mitra-rust-test");
            let test_crate = std::fs::canonicalize(test_crate).map(|p| p.display().to_string()).unwrap_or(test_crate.to_string());
            (
                format!("mitra = {{ package = \"mitra-rust-test\", path = \"{test_crate}\", optional = true }}\n"),
                "\n# For the tests of the crates built on this one: `mitra::Observe` on its types.\n[features]\nobserve = [\"dep:mitra\", \"mitra-std/observe\"]\n",
            )
        }
        false => (String::new(), ""),
    };
    cargo.push_str(&format!(
        "\n[dependencies]\nmitra-std = {{ path = \"{std_crate}\"{std_features} }}\n{observe}{}{features}\n# A fault of the model (an overflow) is a panic, in release too.\n[profile.release]\noverflow-checks = true\n\n[workspace]\n",
        depends.iter().map(|(p, d)| format!("{p} = {{ path = \"{}\" }}\n", d.display())).collect::<String>()
            // The crates mitra.toml makes mandatory: always in the build.
            + &manifest
                .iter()
                .filter(|d| (d.usage == mitra_store::settings::Usage::Mandatory || (d.name == "vstd" && !emitted.proofs.is_empty())) && !derived.iter().any(|m| m.name == d.name))
                .map(|d| format!("{} = \"{}\"\n", d.name, d.version.clone().unwrap_or_default()))
                .collect::<String>()
            + &derived.iter().map(|d| format!("{} = {{ version = \"{}\", features = [\"derive\"] }}\n", d.name, d.version.clone().unwrap_or_default())).collect::<String>()
    ));
    if !emitted.proofs.is_empty() {
        cargo = cargo.replacen("\n[dependencies]\n", "\n# Verus proves this crate, not those it uses.\n[package.metadata.verus]\nverify = true\n\n[dependencies]\n", 1);
    }
    let write = |path: &Path, text: &str| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot write {}: {e}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
    };
    // The crate: in `DIR`, and, while functions are to generate, in the
    // work folder too, where the agents write (the user's layout,
    // 2026-12-19: only checked code reaches `DIR`).
    let work = root.join(settings.work());
    tasks::STACK.store(toolchain.stack, std::sync::atomic::Ordering::Relaxed);
    // What `cargo test` runs on is what `cargo build` checked: one profile
    // (the user's, 2026-12-22).
    let (built, tested) = (mitra_store::settings::Toolchain::profile(&toolchain.build), mitra_store::settings::Toolchain::profile(&toolchain.test));
    if built != tested {
        out!(
            "warning: `build` of `[toolchain.{}]` builds with the profile `{built}`, and `test` with `{tested}`: the code tested is not the code built",
            toolchain.language
        );
    }
    // The Rust Mitra writes, formatted as the toolchain formats: the
    // checks hold it as they hold the agents' code.
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot write {}: {e}", dir.display()))?;
    let mut crates = vec![dir.to_path_buf()];
    if !emitted.tasks.is_empty() || !outcomes.is_empty() {
        crates.push(work.join("crate"));
    }
    // `Cargo.toml` is a task too (the user's, 2026-12-19): the agent may
    // adapt it within mitra.toml's `[dependencies]`; `tasks` writes it.
    for at in &crates {
        // Formatted where that crate is checked, so the formatter reads
        // the configuration `cargo fmt --check` reads there (DIR may be
        // outside the root, the work crate is under it).
        std::fs::create_dir_all(at).map_err(|e| format!("cannot write {}: {e}", at.display()))?;
        let format = |text: &str| tasks::formatted(at, toolchain, text);
        let rust = format(&emitted.rust)?;
        write(&at.join("src/lib.rs"), &rust)?;
        for (program, entry, call) in &programs {
            // `Exit` tied to the user's own type: its variants read here.
            let call = call.replace('$', &library);
            let ended = match ties.contains_key("Exit") {
                false => format!("mitra_std::exit_code({call}(&args))"),
                true => format!(
                    "match {call}(&args) {{\n        {library}::Exit::Success => std::process::ExitCode::SUCCESS,\n        {library}::Exit::Failure(code) => std::process::ExitCode::from(code),\n    }}"
                ),
            };
            let text = format!(
                "// Written by `mitra generate` from the model: change the model, not this file.\n// The program whose entry is `{entry}`.\n\nfn main() -> std::process::ExitCode {{\n    let args: Vec<String> = std::env::args().skip(1).collect();\n    {ended}\n}}\n"
            );
            write(&at.join(format!("src/bin/{program}.rs")), &format(&text)?)?;
        }
    }
    let done = tasks::run(dir, &work, &emitted.tasks, slices, outcomes, again, &tasks::Crates { manifest, base: &cargo, toolchain })?;
    for line in &done.lines {
        out!("{line}");
    }
    let count = |w: mitra_lang::plan::Way| plan.steps.iter().filter(|s| s.way == w).count();
    let shown: Vec<String> = programs.iter().map(|(p, _, _)| format!("`{p}`")).collect();
    let programs = match shown.len() {
        0 => "no program".to_string(),
        1 => format!("the program {}", shown[0]),
        _ => format!("the programs {}", shown.join(", ")),
    };
    let overridden = plan.steps.iter().filter(|s| s.overridden.is_some()).count();
    out!(
        "generate: wrote {}: the {} library `{library}` and {programs} ({} compiled, {} linked, {} generated{}: {} locked, {} to write, {} failed their check)",
        dir.display(),
        settings.library.crate_type(),
        // A body in Mitra accepted is compiled, but counted generated; a
        // function overridden is generated.
        // (An accepted body overridden is counted once, overridden.)
        count(mitra_lang::plan::Way::Compile)
            - overridden
            - outcomes
                .iter()
                .filter(|(id, o)| matches!(o, bodies::Outcome::Accepted { .. }) && !plan.steps.iter().any(|s| s.overridden.is_some() && mitra_lang::emit::task_id(&s.path) == **id))
                .count(),
        count(mitra_lang::plan::Way::Link),
        done.locked + done.pending + done.failed + done.held,
        match overridden {
            0 => String::new(),
            n => format!(", {n} of them overridden"),
        },
        done.locked,
        done.pending,
        done.failed
    );
    if work.join("compiled.md").exists() {
        // The facts and claims no test runs on the Rust written, each
        // with why.
        let left: String = emitted.bodies.iter().flat_map(|b| b.untested.iter().map(move |u| format!("- `{}`: {u}\n", b.path))).collect();
        if !left.is_empty() {
            let doc = work.join("compiled.md");
            let text = std::fs::read_to_string(&doc).unwrap_or_default();
            let _ = std::fs::write(&doc, format!("{text}\n## Facts and claims not run on the Rust written\n\n{left}"));
        }
        out!("note: the functions compiled from their body can each be overridden, its code written instead: {}", work.join("compiled.md").display());
    }
    if let Some(errors) = &done.broken {
        out!(
            "\nerror[{}]: the crate written in {} does not build where no agent writes (`src/lib.rs`, the programs, or a file still to write): a fault of Mitra's emitter\n\n{}",
            mitra_lang::catalogue::G006,
            work.join("crate").display(),
            errors.trim_end()
        );
        return Ok(ExitCode::from(1));
    }
    // A function Mitra wrote wrong: held to it, the rest checked.
    for (name, errors) in &done.faults {
        out!(
            "\nerror[{}]: Mitra wrote `{name}` of `src/lib.rs` wrong, a fault of Mitra's emitter: what reaches it is held ({} held), every other function is checked without it\n\n{}",
            mitra_lang::catalogue::G006,
            done.held,
            errors.trim_end()
        );
    }
    if !done.faults.is_empty() && done.pending + done.failed == 0 && done.cargo.is_empty() {
        return Ok(ExitCode::from(1));
    }
    // No function to generate: the crate is Mitra's alone, built and
    // held to the toolchain's checks here.
    let (mut checks, mut yours) = (done.checks.clone(), done.yours.clone());
    if emitted.tasks.is_empty() {
        let (ok, text) = tasks::command(dir, &toolchain.build, "")?;
        if !ok {
            out!(
                "\nerror[{}]: the crate written in {} does not build: a fault of Mitra's emitter\n\n{}",
                mitra_lang::catalogue::G006,
                dir.display(),
                text.trim_end()
            );
            return Ok(ExitCode::from(1));
        }
        (checks, yours) = tasks::mitra_checks(dir, toolchain)?;
    }
    // Your code the crate builds where it is: what a check says of it is
    // yours to settle, said, not refused (Mitra does not write it).
    for (check, said) in &yours {
        out!("\nnote: `{check}` fails on your code tied to the model, which the crate builds where it is: yours to fix, in your crate's own checks\n\n{said}");
    }
    // A check's fault in the Rust compiled from a body: that function is
    // overridden, a task (the user's, 2026-12-22), and the crate written
    // again; what no function holds stays Mitra's fault (G012).
    if !checks.is_empty() {
        let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap_or_default();
        let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (check, said) in &checks {
            for block in blocks_of(said) {
                if let Some(path) = owner(&lib, &block, &emitted.compiled) {
                    found.entry(path).or_default().push(format!("`{check}` fails on it:\n{block}"));
                }
            }
        }
        let mut kept = tasks::overrides(dir);
        if !found.is_empty() && found.keys().all(|p| !kept.contains(p)) {
            for (path, said) in &found {
                kept.insert(path.clone());
                let reason = work.join(format!("overrides/{}.txt", mitra_lang::emit::task_id(path)));
                let _ = std::fs::create_dir_all(work.join("overrides"));
                let _ = std::fs::write(reason, said.join("\n\n"));
                out!("note: the Rust Mitra compiles from the body of `{path}` fails a check of the toolchain: it is overridden, a task (`--compile {path}` gives it back)");
            }
            tasks::keep_overrides(dir, &kept)?;
            let mut p = plan.clone();
            mark_overrides(&mut p, &kept, dir);
            return emit_out(model, &p, view, root, settings, toolchain, manifest, target, dir, slices, outcomes, again);
        }
    }
    for (check, said) in &checks {
        out!("\nerror[{}]: `{check}` fails on code Mitra wrote, a fault of Mitra's emitter: Mitra's code is held to the checks the agents' code is\n\n{said}", mitra_lang::catalogue::G012);
    }
    if !checks.is_empty() {
        return Ok(ExitCode::from(1));
    }
    // Every function written: the facts and claims of those linked to
    // the user's code run on it (the user's V3): a disagreement refuses.
    if done.pending + done.failed == 0 && done.faults.is_empty() && done.cargo.is_empty() && emitted.links.iter().any(|l| !l.facts.is_empty()) {
        let tested = tasks::command(dir, &toolchain.test, "mitra_links::")?;
        let failed = tasks::failures(&tested.1, "mitra_links");
        if !tested.0 && failed.is_empty() {
            out!("\nerror[{}]: the crate written in {} does not build its tests: a fault of Mitra's emitter\n\n{}", mitra_lang::catalogue::G006, dir.display(), tested.1.trim_end());
            return Ok(ExitCode::from(1));
        }
        for l in emitted.links.iter().filter(|l| !l.facts.is_empty()) {
            let broken: Vec<&(String, String)> = failed.iter().filter(|(n, _)| l.facts.iter().any(|(m, _, _)| m == n)).collect();
            let claims = l.facts.iter().filter(|(_, _, s)| s.starts_with("claim ")).count();
            let body = l.facts.iter().any(|(_, _, s)| s.starts_with("the body"));
            match broken.is_empty() {
                true if body => out!(
                    "linked  {}: your code keeps its {} facts and {claims} claims, and gives what the model's body gives",
                    l.path,
                    l.facts.len() - claims - 1
                ),
                true => out!("linked  {}: your code keeps its {} facts and {claims} claims", l.path, l.facts.len() - claims),
                false => {
                    for (name, why) in broken {
                        let shown = l.facts.iter().find(|(m, _, _)| m == name).map(|(_, _, s)| s.as_str()).unwrap_or("");
                        let what = match (shown.starts_with("claim "), shown.starts_with("the body")) {
                            (true, _) => format!("its {shown}"),
                            (_, true) => shown.to_string(),
                            _ => format!("its fact {shown}"),
                        };
                        out!("\nerror[{}]: your code for `{}` breaks {what}: fix the code, or the model\n{}", mitra_lang::catalogue::G007, l.path, why);
                    }
                }
            }
        }
        if !failed.is_empty() {
            out!("generate: {} tests of your linked code failed: the code disagrees with the model", failed.len());
            return Ok(ExitCode::from(1));
        }
    }
    // Every function written: the facts and claims of those compiled from
    // their body run on the Rust written. The model keeps each, so one
    // that fails is Mitra's, or of code the body calls.
    if done.pending + done.failed == 0 && done.faults.is_empty() && done.cargo.is_empty() && emitted.bodies.iter().any(|b| !b.facts.is_empty()) {
        let tested = tasks::command(dir, &toolchain.test, "mitra_compiled::")?;
        let failed = tasks::failures(&tested.1, "mitra_compiled");
        if !tested.0 && failed.is_empty() {
            out!("\nerror[{}]: the crate written in {} does not build its tests: a fault of Mitra's emitter\n\n{}", mitra_lang::catalogue::G006, dir.display(), tested.1.trim_end());
            return Ok(ExitCode::from(1));
        }
        for (name, why) in &failed {
            let of = emitted.bodies.iter().find_map(|b| b.facts.iter().find(|(m, _, _)| m == name).map(|(_, _, s)| (&b.path, s)));
            let Some((path, shown)) = of else { continue };
            let what = if shown.starts_with("claim ") { format!("its {shown}") } else { format!("its fact {shown}") };
            out!(
                "\nerror[{}]: the Rust compiled from the body of `{path}` breaks {what}, which the body keeps: the code of a function it calls disagrees with the model, or Mitra wrote it wrong\n{why}",
                mitra_lang::catalogue::G015
            );
        }
        if !failed.is_empty() {
            out!("generate: {} tests of the compiled code failed", failed.len());
            return Ok(ExitCode::from(1));
        }
        let shown = || emitted.bodies.iter().flat_map(|b| &b.facts);
        let claims = shown().filter(|(_, _, s)| s.starts_with("claim ")).count();
        let left: usize = emitted.bodies.iter().map(|b| b.untested.len()).sum();
        let left = match left {
            0 => String::new(),
            n => format!("; {n} are not run on it: {}", work.join("compiled.md").display()),
        };
        out!(
            "compiled {} functions: the Rust written keeps their {} facts and {claims} claims{left}",
            emitted.bodies.iter().filter(|b| !b.facts.is_empty()).count(),
            shown().count() - claims
        );
    }
    // Every function written: Verus proves the claims it was given, on
    // the Rust written. One it does not prove is said, and is no reason to
    // refuse the crate: Verus may only lack a hint, and the claim is still
    // tested (the user's, 2026-12-23).
    if settings.prove && done.pending + done.failed == 0 && done.faults.is_empty() && done.cargo.is_empty() && !prove(dir, &work, &emitted, toolchain)? {
        return Ok(ExitCode::from(1));
    }
    // Every function written: the tests of the evals blocks run on the
    // whole crate, each on the world its block plays (stubs answer as
    // the givens say). A test that fails refuses: the code disagrees
    // with a scenario of the model.
    let whole = done.pending + done.failed == 0 && done.faults.is_empty() && done.cargo.is_empty();
    for t in &emitted.evals {
        for u in &t.untested {
            out!("note: the evals test `{}` is not run on the code: {u}", t.path);
        }
    }
    if whole && emitted.evals.iter().any(|t| !t.facts.is_empty()) {
        let tested = tasks::command(dir, &toolchain.test, "mitra_evals::")?;
        let failed = tasks::failures(&tested.1, "mitra_evals");
        if !tested.0 && failed.is_empty() {
            out!("\nerror[{}]: the crate written in {} does not build its tests: a fault of Mitra's emitter\n\n{}", mitra_lang::catalogue::G006, dir.display(), tested.1.trim_end());
            return Ok(ExitCode::from(1));
        }
        for t in emitted.evals.iter().filter(|t| !t.facts.is_empty()) {
            let broken: Vec<&(String, String)> = failed.iter().filter(|(n, _)| t.facts.iter().any(|(m, _, _)| m == n)).collect();
            match broken.is_empty() {
                true => out!("evals   {}: its {} rows hold on the code written, on the world its block plays", t.path, t.facts.len()),
                false => {
                    for (name, why) in broken {
                        let shown = t.facts.iter().find(|(m, _, _)| m == name).map(|(_, _, s)| s.as_str()).unwrap_or("");
                        out!("\nerror[{}]: the code written fails the evals test `{}` ({shown}): fix the code the test reaches, or the model\n{}", mitra_lang::catalogue::G008, t.path, why);
                    }
                }
            }
        }
        if !failed.is_empty() {
            out!("generate: {} tests of the evals blocks failed: the code disagrees with the model's scenarios", failed.len());
            return Ok(ExitCode::from(1));
        }
    }
    for e in &done.cargo {
        out!("task    Cargo.toml: {e}");
    }
    if done.pending + done.failed > 0 || !done.cargo.is_empty() {
        out!(
            "generate: {} left: write the code each of {} asks, then run `{again}`",
            match done.pending + done.failed + usize::from(!done.cargo.is_empty()) {
                1 => "1 task".to_string(),
                n => format!("{n} tasks"),
            },
            work.join("tasks").display()
        );
        return Ok(ExitCode::from(3));
    }
    Ok(ExitCode::SUCCESS)
}

/// The crate in `dir` put to the prover, and what it says of each claim
/// it was given: proved, not proved, or proved only if a function it calls
/// were. `false` when the prover did not run to its end.
fn prove(dir: &Path, work: &Path, emitted: &mitra_lang::emit::Emitted, toolchain: &mitra_store::settings::Toolchain) -> Result<bool, String> {
    use mitra_lang::catalogue::{G016, G017};
    // The claims it is not asked, each with why.
    let doc = work.join("proofs.md");
    let left: String = emitted.unproved.iter().map(|(path, claim, why)| format!("- `{path}`, claim `{claim}`: {why}\n")).collect();
    let text = format!("# Claims Verus is not asked to prove\n\nWritten by `mitra generate`. Each is tested, as every claim is.\n\n{left}");
    std::fs::write(&doc, text).map_err(|e| format!("cannot write {}: {e}", doc.display()))?;
    let left = match emitted.unproved.len() {
        0 => String::new(),
        n => format!("; {n} are not asked, each with why: {}", doc.display()),
    };
    if emitted.proofs.is_empty() {
        out!("proved  no claim is one Verus can be asked{left}");
        return Ok(true);
    }
    let command = toolchain.prove.join(" ");
    let (_, said) = match tasks::command(dir, &toolchain.prove, "") {
        Ok(ran) => ran,
        Err(why) => {
            out!("\nerror[{G017}]: {why}: install Verus, or say its command in mitra.toml, `[toolchain.{}] prove`", toolchain.language);
            return Ok(false);
        }
    };
    let Some(report) = proof_report(&said) else {
        out!("\nerror[{G017}]: `{command}` in {} proved nothing, it stopped before\n\n{}", dir.display(), before_report(&said).trim_end());
        return Ok(false);
    };
    let holds = |path: &str| emitted.proofs.iter().find(|p| p.path == path).is_some_and(|p| report.get(&p.rust) == Some(&true));
    let (mut proved, mut open) = (0, 0);
    for p in &emitted.proofs {
        let names = p.claims.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
        // What it stands on: every function reached by its calls.
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        let mut next: Vec<&str> = p.calls.iter().map(|c| c.as_str()).collect();
        while let Some(c) = next.pop() {
            if reached.insert(c) {
                next.extend(emitted.proofs.iter().filter(|q| q.path == c).flat_map(|q| q.calls.iter().map(|c| c.as_str())));
            }
        }
        let under: Vec<String> = reached.iter().filter(|c| !holds(c)).map(|c| format!("`{c}`")).collect();
        match (holds(&p.path), under.is_empty()) {
            (true, true) if p.claims.is_empty() => {}
            (true, true) => {
                proved += p.claims.len();
                out!("proved  {}: {names}, for every input", p.path);
            }
            (true, false) => {
                open += p.claims.len();
                if !p.claims.is_empty() {
                    out!("warning[{G016}]: {names} of `{}` would be proved if {} were, which it calls: still only tested", p.path, under.join(", "));
                }
            }
            (false, _) => {
                open += p.claims.len();
                let what = if p.claims.is_empty() { "that it gives what its body gives".to_string() } else { names };
                out!("\nwarning[{G016}]: Verus does not prove `{}`: {what}. The code may be wrong, or Verus may lack a hint: still only tested\n{}", p.path, said_of(dir, &p.path, &said));
            }
        }
    }
    out!("proved  {proved} claims on the Rust written, {open} not proved{left}");
    Ok(true)
}

/// How Verus's report begins, with `--output-json`.
const REPORT: &str = "{\n  \"func-details\"";

/// What Verus's report, a JSON object in `said`, says of each function of
/// the crate, by its name in Rust: whether it is proved. `None` when it
/// has none, or stopped before proving.
fn proof_report(said: &str) -> Option<BTreeMap<String, bool>> {
    let at = said.find(REPORT)?;
    let report: serde_json::Value = serde_json::Deserializer::from_str(&said[at..]).into_iter().next()?.ok()?;
    let results = &report["verification-results"];
    let ran = results["verified"].as_u64()? + results["errors"].as_u64()?;
    if ran == 0 || results["encountered-vir-error"].as_bool()? {
        return None;
    }
    let mut out = BTreeMap::new();
    for module in report["times-ms"]["smt"]["smt-run-module-times"].as_array()? {
        for f in module["function-breakdown"].as_array().into_iter().flatten() {
            if let (Some(name), Some(ok)) = (f["def-path"].as_str(), f["success"].as_bool()) {
                // Proved when each part of its proof is.
                *out.entry(name.to_string()).or_insert(true) &= ok;
            }
        }
    }
    Some(out)
}

/// What the prover prints before its report.
fn before_report(said: &str) -> &str {
    &said[..said.find(REPORT).unwrap_or(said.len())]
}

/// The errors of `said` in the function at `path` of the model, in the
/// library in `dir`: all of them when none is found in it.
fn said_of(dir: &Path, path: &str, said: &str) -> String {
    let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap_or_default();
    let errors: Vec<String> = blocks_of(before_report(said)).into_iter().filter(|b| b.starts_with("error") && b.contains("--> src/lib.rs:")).collect();
    let lines: Vec<&str> = lib.lines().collect();
    let of = |b: &&String| {
        let at = b.find("--> src/lib.rs:").map_or(0, |k| k + "--> src/lib.rs:".len());
        let line: usize = b[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        // An `ensures` is above its function: the tie above both is of it.
        let tie = lines[..line.min(lines.len())].iter().rev().find_map(|l| l.trim_start().strip_prefix("// mitra: implements "));
        tie == Some(path)
    };
    let own: Vec<&String> = errors.iter().filter(of).collect();
    let shown = if own.is_empty() { errors.iter().collect() } else { own };
    shown.iter().map(|b| format!("\n{b}\n")).collect()
}

/// The blocks of a check's output, each a fault (`error…`, `warning…`,
/// `Diff in …`).
fn blocks_of(said: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in said.lines() {
        if line.starts_with("error") || line.starts_with("warning") || line.starts_with("Diff in ") || out.is_empty() {
            out.push(String::new());
        }
        if let Some(b) = out.last_mut() {
            b.push_str(line);
            b.push('\n');
        }
    }
    out.into_iter().map(|b| b.trim_end().to_string()).filter(|b| !b.is_empty()).collect()
}

/// The function compiled from a body that a check's fault in
/// `src/lib.rs` is in: the method around its line, in its type's `impl`.
fn owner(lib: &str, block: &str, compiled: &[(String, String, String)]) -> Option<String> {
    // A formatter's diff is of Mitra's formatting, no function's code.
    let at = block.find("--> src/lib.rs:")? + "--> src/lib.rs:".len();
    let line: usize = block[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()?;
    let lines: Vec<&str> = lib.lines().collect();
    let above = &lines[..line.min(lines.len())];
    let k = above.iter().rposition(|l| l.starts_with("    pub fn ") || l.starts_with("    fn "))?;
    let name: String = above[k].trim_start().trim_start_matches("pub ").trim_start_matches("fn ").chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    let imp = above[..k].iter().rev().find(|l| l.starts_with("impl"))?;
    let ty = match imp.split_once(" for ") {
        Some((_, t)) => t,
        None => imp.trim_start_matches("impl").trim_start(),
    };
    let ty: String = ty.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    // The fault is in the method, not past its end.
    if lines[k + 1..line.min(lines.len())].iter().any(|l| l.starts_with('}')) {
        return None;
    }
    compiled.iter().find(|(_, t, n)| *t == ty && *n == name).map(|(p, _, _)| p.clone())
}

/// Marks the functions `DIR` overrides in the plan, each with its why:
/// the code's own `// why:` line, once written.
fn mark_overrides(plan: &mut mitra_lang::plan::Plan, kept: &BTreeSet<String>, dir: &Path) {
    for step in plan.steps.iter_mut().filter(|s| kept.contains(&s.path) && s.way == mitra_lang::plan::Way::Compile) {
        let file = dir.join(format!("src/generated/{}.rs", mitra_lang::emit::task_id(&step.path)));
        let why = std::fs::read_to_string(file).ok().and_then(|t| bodies::why(&t));
        step.overridden = Some(why.unwrap_or_else(|| "its code not written yet".to_string()));
    }
}

/// What the model says of each function to generate: its text (the
/// comment above it, its signature, its `where`), where it is written,
/// and its claims with what the prove stage made of each.
fn slices(model: &Model, project: &mitra_lang::parse::Project, source: &str, shown: &str, plan: &mitra_lang::plan::Plan) -> BTreeMap<String, tasks::Slice> {
    let mut out = BTreeMap::new();
    for step in &plan.steps {
        let Some(at) = site_of(model, project, source, shown, &step.path, None) else { continue };
        let Some((part, _)) = step.path.rsplit_once("::") else { continue };
        let Some(p) = model.parts.iter().find(|p| p.name == part) else { continue };
        let text = match &p.file {
            Some(f) if project.model.as_deref() != Some(f.as_str()) => project.files.iter().find(|(n, _)| n == f).map(|(_, t)| t.as_str()),
            _ => Some(source),
        };
        let Some(text) = text else { continue };
        let mut place = at.rsplitn(3, ':');
        let (Some(_col), Some(line)) = (place.next(), place.next().and_then(|l| l.parse::<usize>().ok())) else { continue };
        let claims = step.claims.iter().map(|(name, proof)| match proof {
                mitra_lang::plan::Proof::Proven { .. } => format!("`{name}`: proven of the model"),
                _ => format!("`{name}`: to keep for every input"),
            }).collect();
        let text = fn_text(text, line);
        let f = p.functions.iter().find(|f| step.path.ends_with(&format!("::{}", f.name)));
        let (mitra_first, reason) = match (p.kind, f) {
            (mitra_lang::model::Kind::Environment, _) => (false, "it is a function of an environment: it acts on the world, which Rust does and a body in Mitra does not".to_string()),
            (_, Some(f)) if !f.params.is_empty() || f.name.contains('#') || f.name.contains('.') => (false, "it is generic, which the Rust emitter writes from Rust only".to_string()),
            _ if step.way != mitra_lang::plan::Way::Generate => (false, "its part is tied to your code, which is Rust".to_string()),
            _ => (true, "Mitra checks it in the model, its claims proved where it can, before any Rust is written".to_string()),
        };
        out.insert(step.path.clone(), tasks::Slice { at: at.clone(), signature: bodies::signature(&text), text, claims, mitra_first, reason });
    }
    out
}

/// The text of the function whose `fn` is on `line` (from 1): the
/// comment lines right above it, and the function up to its `;` or the
/// `}` that closes it.
fn fn_text(text: &str, line: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut first = line.saturating_sub(1);
    while first > 0 && lines[first - 1].trim_start().starts_with("//") {
        first -= 1;
    }
    let mut out = vec![];
    let mut depth = 0i32;
    let mut opened = false;
    let mut quoted = false;
    'lines: for l in lines.iter().skip(first) {
        out.push(*l);
        if out.len() <= line - first {
            if out.len() < line - first {
                continue;
            }
        }
        let mut chars = l.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' if quoted => {
                    chars.next();
                }
                '"' => quoted = !quoted,
                _ if quoted => {}
                '/' if chars.peek() == Some(&'/') => break,
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '{' => {
                    depth += 1;
                    opened = true;
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 && opened {
                        break 'lines;
                    }
                }
                ';' if depth == 0 => break 'lines,
                _ => {}
            }
        }
    }
    let shared = out.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    out.iter().map(|l| l.get(shared..).unwrap_or("").trim_end()).collect::<Vec<_>>().join("\n")
}

/// What crate the code of `file` is: a module of a library (its
/// package's name, its folder, and the module's Rust path,
/// `assistant::harness::care`); a program's (`src/main.rs`, `src/bin/`);
/// or loose, in no crate with a library, taken in where it is.
enum Code {
    Library { package: String, dir: PathBuf, module: String },
    Program,
    Loose,
}

/// Whether the file a tie names is one of a crate's `tests` folder: the
/// folder beside its `Cargo.toml`.
fn in_tests_folder(root: &Path, at: &[String]) -> bool {
    let Some(k) = at.iter().position(|s| s.ends_with(".rs")) else { return false };
    let file = root.join(at[..=k].join("/"));
    let Some(dir) = file.ancestors().skip(1).find(|d| d.join("Cargo.toml").is_file()) else { return false };
    file.starts_with(dir.join("tests"))
}

fn crate_of(file: &Path) -> Code {
    library_of(file).unwrap_or(Code::Loose)
}

fn library_of(file: &Path) -> Option<Code> {
    let file = std::fs::canonicalize(file).ok()?;
    let dir = file.ancestors().skip(1).find(|d| d.join("Cargo.toml").is_file())?.to_path_buf();
    let src = dir.join("src");
    let inner = file.strip_prefix(&src).ok()?;
    if inner.starts_with("bin") || inner == Path::new("main.rs") {
        return Some(Code::Program);
    }
    if !src.join("lib.rs").is_file() {
        return None;
    }
    // `name = "…"` of the `[package]`, and of the `[lib]` when it names one.
    let toml = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let (mut section, mut package, mut lib) = (String::new(), None, None);
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.to_string();
        } else if let Some(v) = line.strip_prefix("name").map(str::trim).and_then(|v| v.strip_prefix('=')) {
            let v = v.trim().trim_matches('"').to_string();
            match section.as_str() {
                "[package]" => package = Some(v),
                "[lib]" => lib = Some(v),
                _ => {}
            }
        }
    }
    let package = package?;
    let mut module = vec![lib.unwrap_or_else(|| package.replace('-', "_"))];
    let parts: Vec<String> = inner.with_extension("").iter().map(|s| s.to_string_lossy().to_string()).collect();
    for (k, p) in parts.iter().enumerate() {
        let last = k + 1 == parts.len();
        if !(last && (p == "lib" || p == "mod")) {
            module.push(p.clone());
        }
    }
    Some(Code::Library { package, dir, module: module.join("::") })
}

/// Which inputs of the function at `item` in Rust `text` (`["Speech",
/// "bytes"]`: the `fn bytes` after `impl Speech`) are references (`&str`,
/// `&[T]`, `&self`). None when the function is not found.
/// The fields of `struct name { … }` in `text`, of those given, that are
/// not `pub`.
fn private_fields(text: &str, name: &str, fields: &[&str]) -> Vec<String> {
    let Some(at) = text.match_indices(&format!("struct {name}")).map(|(k, _)| k).find(|k| {
        let rest = text[k + 7 + name.len()..].trim_start();
        rest.starts_with('{') || rest.starts_with('<')
    }) else {
        return vec![];
    };
    let Some(open) = text[at..].find('{').map(|k| at + k) else { return vec![] };
    let Some(close) = text[open..].find("\n}").map(|k| open + k) else { return vec![] };
    let body = &text[open + 1..close];
    let mut hidden = vec![];
    for line in body.lines().map(str::trim).filter(|l| !l.starts_with("//") && !l.starts_with('#')) {
        let Some((field, _)) = line.split_once(':') else { continue };
        let field = field.trim();
        let public = field.starts_with("pub");
        let field = field.rsplit(' ').next().unwrap_or(field);
        if !public && fields.contains(&field) {
            hidden.push(field.to_string());
        }
    }
    hidden
}

/// Whether the struct or enum `name` of `text` derives `Copy`: an
/// attribute `#[derive(…, Copy, …)]` on the lines above it.
fn derives_copy(text: &str, name: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    for (k, line) in lines.iter().enumerate() {
        let words: Vec<&str> = line.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()).collect();
        let declares = words.windows(2).any(|w| (w[0] == "struct" || w[0] == "enum") && w[1] == name);
        if !declares {
            continue;
        }
        // Its attributes, one line or many (`#[derive(\n    Clone,\n    Copy,\n)]`).
        let above: Vec<&str> = lines[..k]
            .iter()
            .rev()
            .take_while(|l| {
                let l = l.trim();
                l.starts_with("#[") || l.starts_with("///") || l.starts_with("//") || l.ends_with(")]") || l.ends_with(',') || l.ends_with('(') || (!l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == ':' || c == '_'))
            })
            .copied()
            .collect();
        let attrs: String = above.iter().rev().filter(|l| !l.trim().starts_with("//")).map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        return attrs.split("derive(").skip(1).any(|d| d.split(')').next().is_some_and(|inside| inside.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "Copy")));
    }
    // Declared by a macro of the file (`enumeration!(Level { … })`): the
    // derives its `macro_rules!` writes.
    let copy_in = |body: &str| body.lines().any(|l| l.contains("derive(") && l.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "Copy"));
    for (k, _) in text.match_indices(name) {
        let before = text[..k].trim_end();
        let Some(called) = before.strip_suffix('(').or_else(|| before.strip_suffix('{')).map(str::trim_end).and_then(|b| b.strip_suffix('!')) else { continue };
        let macro_name: String = called.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
        let after = text[k + name.len()..].chars().next();
        if macro_name.is_empty() || after.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        if let Some(at) = text.find(&format!("macro_rules! {macro_name}")) {
            let body = &text[at..];
            let end = body.find("\n}").map(|e| e + 2).unwrap_or(body.len());
            return copy_in(&body[..end]);
        }
    }
    false
}

fn code_signature(text: &str, item: &[&str]) -> Option<(Vec<String>, String)> {
    let (name, owner) = match item {
        [] => return None,
        [.., owner, name] => (*name, Some(*owner)),
        [name] => (*name, None),
    };
    let opens = |at: usize| {
        let rest = &text[at + 3 + name.len()..];
        rest.trim_start().starts_with('(') || rest.starts_with('<')
    };
    let starts: Vec<usize> = text.match_indices(&format!("fn {name}")).map(|(k, _)| k).filter(|k| opens(*k)).collect();
    let at = match owner {
        Some(o) => {
            let impl_at = text.match_indices("impl").map(|(k, _)| k).find(|k| {
                let line = text[*k..].lines().next().unwrap_or("");
                line.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == o)
            });
            starts.iter().copied().find(|k| impl_at.is_none_or(|i| *k > i)).or(starts.first().copied())?
        }
        None => *starts.first()?,
    };
    // The inputs, between the first `(` and its `)`.
    let open = at + text[at..].find('(')?;
    let mut depth = 0;
    let mut inputs = vec![String::new()];
    let mut close = text.len();
    for (k, c) in text[open + 1..].char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' if depth == 0 => {
                close = open + 1 + k;
                break;
            }
            // The `>` of `->` (`impl Fn(u8) -> bool`) closes nothing.
            '>' if inputs.last().is_some_and(|l| l.ends_with('-')) => {}
            ')' | '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                inputs.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = inputs.last_mut() {
            last.push(c);
        }
    }
    // A free function asked, a method found (`fn probe(&self, …)` in an
    // impl): not it, the free function is not there.
    if owner.is_none() && inputs.first().is_some_and(|i| i.trim().ends_with("self")) {
        return None;
    }
    // What it gives: after `->`, up to its body, its `where` or its `;`.
    let after = text.get(close + 1..).unwrap_or("");
    let gives = match after.trim_start().strip_prefix("->") {
        Some(g) => {
            let end = [g.find('{'), g.find(" where"), g.find(';')].into_iter().flatten().min().unwrap_or(g.len());
            g[..end].trim().to_string()
        }
        None => "()".to_string(),
    };
    Some((
        inputs
            .iter()
            .map(|i| i.trim())
            .filter(|i| !i.is_empty())
            .map(|i| match i.ends_with("self") {
                true => i.to_string(),
                false => i.split_once(':').map_or("", |(_, t)| t.trim_start()).to_string(),
            })
            .collect(),
        gives,
    ))
}

/// Whether the model's type and the code's are numbers of other kinds,
/// and how: the model's `integer` is any whole number (`BigInt` in
/// Rust), a machine integer (`i64`) holds its range, `bool` is neither.
fn numbers_differ(model: &mitra_lang::simulation::Type, code: &str) -> Option<String> {
    use mitra_lang::simulation::Type;
    const MACHINES: [&str; 12] = ["i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize"];
    let code = code.trim_start_matches('&').trim_start_matches("mut ").trim();
    let modelled = match model {
        Type::Int => "integer".to_string(),
        Type::Machine(_) | Type::Truth => mitra_lang::print::type_(model),
        _ => return None,
    };
    fn kind(t: &str) -> Option<&str> {
        match t {
            "integer" | "BigInt" => Some("integer"),
            "bool" => Some("bool"),
            t if MACHINES.contains(&t) => Some(t),
            _ => None,
        }
    }
    let (Some(m), Some(c)) = (kind(&modelled), kind(code)) else { return None };
    (m != c).then(|| match m {
        "integer" => format!("and the model's `integer` is any whole number, which `{code}` is not: write `{code}` in the model, or `BigInt` in the code"),
        _ => format!("and the model's is `{modelled}`"),
    })
}

/// Each input's type as the code's function writes it (`&self`, `&str`).
fn code_inputs(text: &str, item: &[&str]) -> Option<Vec<String>> {
    code_signature(text, item).map(|(i, _)| i)
}

/// How the code's function takes each input, read from its signature:
/// "" given, "&T" lent (`&str`, `&[u8]`, `&Board`: what is lent), "&mut "
/// lent to change.
fn lent_inputs(text: &str, item: &[&str]) -> Option<Vec<String>> {
    Some(
        code_inputs(text, item)?
            .iter()
            .map(|t| {
                let t = t.as_str();
                // `&'a mut T`, `&mut self`: lent to change; `&T`: lent.
                let t = t.strip_prefix('&').map(|r| match r.strip_prefix('\'') {
                    Some(life) => life.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_').trim_start(),
                    None => r.trim_start(),
                });
                match t {
                    Some(r) if r.starts_with("mut ") => "&mut ".to_string(),
                    Some(r) => format!("&{r}"),
                    None => String::new(),
                }
            })
            .collect(),
    )
}

/// Runs each checker on each store tie whose file it judges: the lines
/// to print (what ran, and why an ensure failed), and what they saw.
fn run_checkers(
    model: &Model,
    root: &Path,
    checkers: &[mitra_store::settings::Checker],
    store: &str,
    text: &str,
) -> (Vec<String>, mitra_rust_reader::checked::Checked) {
    use mitra_lang::catalogue::{R015, R017};
    use mitra_lang::store::finding;
    let (mut lines, mut all) = (vec![], mitra_rust_reader::checked::Checked::default());
    let Ok((ties, _)) = mitra_lang::store::store_ties(store, text, model) else {
        return (lines, all);
    };
    for (tie, line) in ties {
        let path = &tie.at.path;
        let place = path.join("/");
        // The file: the longest start of the place that is a file.
        let file = (1..=path.len()).rev().find(|k| root.join(path[..*k].join("/")).is_file());
        let judges = |c: &&mitra_store::settings::Checker, f: &str| mitra_store::project::matches(&c.files, f);
        let Some(k) = file else {
            // No file: an actor's place, unless a checker would judge it.
            let starts: Vec<String> = (1..=path.len()).map(|k| path[..k].join("/")).collect();
            if let Some(c) = checkers.iter().find(|c| starts.iter().any(|f| judges(c, f))) {
                let message = format!("`{}` is tied to `{place}`, and there is no file there for the checker `{}`", tie.item, c.name);
                all.findings.push(finding(R015, store, line, message));
            }
            continue;
        };
        let file = path[..k].join("/");
        if file.ends_with(".rs") {
            continue;
        }
        let inside = path[k..].join("/");
        for c in checkers.iter().filter(|c| judges(c, &file)) {
            let words: Vec<String> = c
                .command
                .iter()
                .map(|w| w.replace("{file}", &file).replace("{place}", &inside).replace("{item}", &tie.item.to_string()))
                .collect();
            let ran = std::process::Command::new(&words[0]).args(&words[1..]).current_dir(root).output();
            let said = match ran {
                Err(e) => Err(format!("`{}` did not start: {e}", words.join(" "))),
                Ok(o) => {
                    let out = String::from_utf8_lossy(&o.stdout).to_string();
                    let spoke = out.lines().any(|l| l.trim().starts_with("mitra: "));
                    match o.status.success() || spoke {
                        true => Ok(out),
                        false => {
                            let err = String::from_utf8_lossy(&o.stderr);
                            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                            Err(format!("`{}` failed ({}) and said nothing: {last}", words.join(" "), o.status))
                        }
                    }
                }
            };
            let out = match said {
                Ok(out) => out,
                Err(why) => {
                    let message = format!("the checker `{}` on `{place}` said nothing of `{}`: {why}", c.name, tie.item);
                    all.findings.push(finding(R017, store, line, message));
                    continue;
                }
            };
            let got = mitra_rust_reader::checked::checked(model, &c.name, &tie, &out, store, line);
            let holds = got.rulings.iter().filter(|s| s.passed).count();
            lines.push(format!(
                "ran checker `{}` on {place}: {} rows, {holds} hold, {} fail",
                c.name,
                got.measurements.len(),
                got.rulings.len() - holds
            ));
            for (at, why) in &got.reasons {
                lines.push(match why.is_empty() {
                    true => format!("  fails {at}"),
                    false => format!("  fails {at}: {why}"),
                });
            }
            all.measurements.extend(got.measurements);
            all.rulings.extend(got.rulings);
            all.reasons.extend(got.reasons);
            all.findings.extend(got.findings);
            all.ties.extend(got.ties);
        }
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    (lines, all)
}

/// Where the toolchain's `system` command runs: the root when it is a crate, then the
/// crate of each `--code` folder (the nearest folder up from it with a
/// `Cargo.toml`, below the folder that holds both it and the root) that
/// no crate already listed holds; each once. Never a crate around the
/// root: a project inside a workspace runs its own tests, not the
/// workspace's. A crate that is a workspace of its own (what `mitra
/// generate` writes) is held by none around it: `cargo test` there does
/// not run its tests. One below a folder given is run when its files,
/// of `files` (each by its place from the root), hold a tie.
fn test_crates(root: &Path, code: &[PathBuf], files: &[(String, String)]) -> Vec<PathBuf> {
    let whole = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let top = whole(root);
    let apart = |d: &Path| std::fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|t| t.lines().any(|l| l.trim() == "[workspace]"));
    let mut crates: Vec<PathBuf> = vec![];
    if root.join("Cargo.toml").is_file() {
        crates.push(top.clone());
    }
    for dir in code {
        let dir = whole(dir);
        let home = dir
            .ancestors()
            .take_while(|d| !top.starts_with(d))
            .find(|d| d.join("Cargo.toml").is_file());
        let Some(home) = home else {
            continue;
        };
        let held = |c: &PathBuf| home.starts_with(c) && !home.ancestors().take_while(|d| *d != c).any(apart);
        if !crates.iter().any(held) {
            crates.push(home.to_path_buf());
        }
    }
    for (place, text) in files {
        if !text.contains("mitra: implements ") && !text.contains("mitra: measures ") {
            continue;
        }
        let file = whole(&top.join(place));
        if let Some(home) = file.ancestors().skip(1).take_while(|d| !top.starts_with(d)).find(|d| apart(d)) {
            if !crates.iter().any(|c| c == home) {
                crates.push(home.to_path_buf());
            }
        }
    }
    crates
}

/// `full` from the folder `root`, with `..` for code outside it
/// (`--code ../x`), so that a place reads the same in a store tie, a
/// finding and a report. Both are whole paths; on another drive, `full`.
fn relative_to(root: &Path, full: &Path) -> PathBuf {
    if let Ok(inner) = full.strip_prefix(root) {
        return inner.to_path_buf();
    }
    let ours: Vec<_> = root.components().collect();
    let theirs: Vec<_> = full.components().collect();
    let shared = ours.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return full.to_path_buf();
    }
    let mut out = PathBuf::new();
    for _ in shared..ours.len() {
        out.push("..");
    }
    for c in &theirs[shared..] {
        out.push(c.as_os_str());
    }
    out
}

#[cfg(test)]
mod tests {
    /// What a function of the user's code takes, read from its
    /// signature: given, lent, or lent to change; a `->` inside an input's
    /// type closes nothing.
    #[test]
    fn what_a_signature_takes_is_read_not_guessed() {
        let code = "impl Store {\n    pub fn put<'a>(&mut self, key: &'a str, f: impl Fn(u8) -> bool, out: &mut Vec<u8>, n: u64) -> bool { true }\n}\n";
        let read = super::lent_inputs(code, &["Store", "put"]).unwrap();
        assert_eq!(read, vec!["&mut ", "&str", "", "&mut ", ""]);
    }
}
