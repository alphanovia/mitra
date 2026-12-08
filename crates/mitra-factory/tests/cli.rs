//! The factory from its command line, for the evaluation `Cli` of
//! src/cli.mitra: the real `mitra-factory` binary, run once for each
//! case of cli.cases (its name, and the stop its report should name)
//! on the toy counter in a repository of its own, its
//! sessions a shell script (the `command` harness). Each entry is the
//! exit code, whether a report was written, and what the report's JSON
//! holds. `mitra explain` takes the entries this test prints as what the
//! system gave, and runs the evaluation's tests.

mod toy;

use mitra_factory::run::scratch;
use std::path::Path;
use std::process::Command;
use toy::*;

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct Case {
    name: String,
    expected: String,
}

// mitra: implements Cli
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Cli {
    name: String,
    expected: String,
    exit: i64,
    said: bool,
    report: bool,
    branch: bool,
    stop: String,
    keys: Vec<String>,
}

/// The sessions, as one shell script for the three roles (and the
/// machine's probe, which asks for a file written): Intuition says
/// done once the counter is there, Search builds it, Compress does
/// nothing. With `idle`, no session changes anything.
fn harness(dir: &Path, idle: bool) -> String {
    let lib = LIB.replace("MITRA:", "mitra:");
    let search = if idle { String::new() } else { format!("cat > Cargo.toml <<'CARGO_EOF'\n{CARGO}CARGO_EOF\nmkdir -p src\ncat > src/lib.rs <<'LIB_EOF'\n{lib}LIB_EOF\n") };
    let script = format!(
        "#!/bin/sh\nbrief=$(cat)\ncase \"$brief\" in\n*'This checks that your shell works'*) echo ok > probe.txt; printf 'SUMMARY: probed\\n' ;;\n*'Your role: Intuition'*)\n  if [ -f src/lib.rs ]; then printf 'SUMMARY: built\\nVERDICT: done\\nFOCUS: none\\n'; else printf 'SUMMARY: nothing\\nVERDICT: go on\\nFOCUS: build the counter\\n'; fi ;;\n*'Your role: Search'*)\n{search}  printf 'SUMMARY: searched\\n' ;;\n*) printf 'SUMMARY: nothing to simplify\\n' ;;\nesac\n"
    );
    let path = dir.join(if idle { "idle.sh" } else { "harness.sh" });
    std::fs::write(&path, script).unwrap();
    Command::new("chmod").arg("+x").arg(&path).status().unwrap();
    path.to_string_lossy().into_owned()
}

fn settings(dir: &Path, repo: &Path, program: &str, mitra: &str, stall: i64, harness_name: &str) -> String {
    let agent = |role: &str| format!("[{role}]\nharness = \"{harness_name}\"\nprogram = \"{program}\"\nprompt = \"You are careful.\"\n");
    let text = format!(
        "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{mitra}\"\n\n[budget]\ncycles = 3\ntokens = 1000000\nseconds = 3600\nstall = {stall}\n\n{}\n{}\n{}",
        repo.display(),
        scratch("work").display(),
        agent("intuition"),
        agent("search"),
        agent("compress")
    );
    let path = dir.join("factory.toml");
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// The binary run once for the case, and what it left.
fn called(c: &Case) -> Cli {
    let (repo, at) = origin();
    let dir = scratch("cli");
    std::fs::create_dir_all(dir.join("model")).unwrap();
    let toy = Path::new(env!("CARGO_MANIFEST_DIR")).join("toys/counter");
    for f in ["model.mitra", "mitra.toml"] {
        std::fs::copy(toy.join(f), dir.join("model").join(f)).unwrap();
    }
    let report = dir.join("report.json");
    let s = |stall, program: &str, mitra: &str, h: &str| settings(&dir, &repo, program, mitra, stall, h);
    let builds = harness(&dir, false);
    let idle = harness(&dir, true);
    let m = mitra();
    let settings_path = match c.name.as_str() {
        "done" | "unknown_option" | "twice" | "bare" | "both_asks" | "refused" => s(2, &builds, &m, "command"),
        "stalled" => s(1, &idle, &m, "command"),
        "harness_missing" => s(2, "/nonexistent/harness", &m, "command"),
        "no_mitra" => s(2, &builds, "/nonexistent/mitra", "command"),
        "unknown_harness" => s(2, &builds, &m, "gpt"),
        "no_settings" => dir.join("none.toml").to_string_lossy().into_owned(),
        other => panic!("no case `{other}`"),
    };
    if c.name == "refused" {
        std::fs::write(dir.join("model/model.mitra"), "subject {").unwrap();
    }
    let model = dir.join("model").to_string_lossy().into_owned();
    let report_s = report.to_string_lossy().into_owned();
    let mut args: Vec<String> = ["--settings", &settings_path, "--model", &model, "--entry", "model.mitra", "--at", &at.0, "--output", "factory/counter", "--report", &report_s]
        .iter()
        .map(|a| a.to_string())
        .collect();
    match c.name.as_str() {
        "unknown_option" => args.extend(["--reprot".to_string(), "x".to_string()]),
        "twice" => args.extend(["--at".to_string(), at.0.clone()]),
        "bare" => args.push("--ask".to_string()),
        "both_asks" => args.extend(["--ask".to_string(), "a".to_string(), "--ask-file".to_string(), "b".to_string()]),
        _ => {}
    }
    let out = Command::new(env!("CARGO_BIN_EXE_mitra-factory")).args(&args).output().unwrap();
    let json: Option<serde_json::Value> = std::fs::read_to_string(&report).ok().map(|t| serde_json::from_str(&t).unwrap());
    let mut keys: Vec<String> = json.as_ref().and_then(|j| j.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    keys.sort();
    let _ = git(&repo, &["status"]);
    Cli {
        name: c.name.clone(),
        expected: c.expected.clone(),
        exit: out.status.code().unwrap_or(-1) as i64,
        said: !out.stderr.is_empty(),
        report: json.is_some(),
        branch: json.as_ref().is_some_and(|j| !j["branch"].is_null()),
        stop: json.as_ref().and_then(|j| j["stop"].as_str()).unwrap_or("").to_string(),
        keys,
    }
}

/// Runs the binary once for each case of the file, in order.
// mitra: implements Cli::from
fn run_cli(place: &str) -> Vec<Cli> {
    mitra::entries::<Case>(place).iter().map(called).collect()
}

#[test]
fn cli_read() {
    assert!(Path::new("cli.cases").exists(), "the tests run from the crate's folder");
    let runs = run_cli("cli.cases");
    for r in &runs {
        println!("{r:?}");
    }
    // The one run of the reader, printed as its row.
    mitra::row("run_cli", &mitra::Inputs::inputs(&("cli.cases",)), &runs);
}
