//! The machine and the sessions on it, for the evaluation `Sessions` of
//! src/sessions.mitra: the real factory (real git, cargo and mitra, on
//! the toy counter) run once for each case of machine.cases, every
//! session a fake `claude`: a shell script that takes the factory's real
//! Claude Code command line, writes down what it was given and where it
//! ran, does the scripted work, and answers in Claude Code's JSON with a
//! token count of its own. Each case says whether the machine is ready.

mod toy;

use mitra_factory::build::{checks, Cargo};
use mitra_factory::coder::{Harness, HarnessCoder};
use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::git::GitCli;
use mitra_factory::machine::Host;
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::scratch;
use mitra_factory::vocabulary as v;
use std::path::Path;
use std::rc::Rc;
use toy::*;

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct Case {
    name: String,
    ready: bool,
}

// mitra: implements Call
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Call {
    probe: bool,
    args: Vec<String>,
    in_folder: bool,
    history: i64,
    nested: bool,
    awake: bool,
    said_tokens: i64,
    logged_tokens: i64,
}

// mitra: implements Sessions
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Sessions {
    name: String,
    want_ready: bool,
    ready: bool,
    sleeps: bool,
    calls: Vec<Call>,
}

/// The fake `claude`: every call written down in `calls.txt` beside it
/// (a field a tab: the call's number, its arguments a unit separator
/// apart, its folder, `CLAUDECODE` as it saw it, the commits it could
/// read, whether a keep-awake process ran, whether it was the probe, its
/// tokens), then the probe's file (unless `probe` is false) or the
/// role's scripted work, and Claude Code's JSON answer.
fn fake(dir: &Path, probe: bool) -> String {
    let lib = LIB.replace("MITRA:", "mitra:");
    let calls = dir.join("calls.txt");
    let count = dir.join("count.txt");
    let write_probe = if probe { "echo ok > probe.txt" } else { ":" };
    let script = format!(
        r#"#!/bin/sh
n=$(cat '{count}' 2>/dev/null || echo 0); n=$((n+1)); echo $n > '{count}'
brief=$(cat)
args=$(printf '%s\037' "$@")
commits=$(git rev-list --count HEAD 2>/dev/null || echo 0)
if pgrep -f 'systemd-inhibit --what=sleep|caffeinate -i' >/dev/null 2>&1; then awake=1; else awake=0; fi
tokens=$((1000 + n))
case "$brief" in
*'This checks that your shell works'*) {write_probe}; probe=1; text='SUMMARY: probed' ;;
*'Your role: Intuition'*) probe=0
  if [ -f src/lib.rs ]; then text='SUMMARY: built\nVERDICT: done\nFOCUS: none'; else text='SUMMARY: nothing\nVERDICT: go on\nFOCUS: build the counter'; fi ;;
*'Your role: Search'*) probe=0
cat > Cargo.toml <<'CARGO_EOF'
{CARGO}CARGO_EOF
mkdir -p src
cat > src/lib.rs <<'LIB_EOF'
{lib}LIB_EOF
  text='SUMMARY: the counter' ;;
*) probe=0; text='SUMMARY: nothing to simplify' ;;
esac
printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$n" "$args" "$(pwd)" "${{CLAUDECODE:-}}" "$commits" "$awake" "$probe" "$tokens" >> '{calls}'
printf '{{"is_error":false,"result":"%s","usage":{{"input_tokens":%d,"output_tokens":0}}}}\n' "$text" "$tokens"
"#,
        count = count.display(),
        calls = calls.display(),
    );
    let path = dir.join("claude");
    std::fs::write(&path, script).unwrap();
    std::process::Command::new("chmod").arg("+x").arg(&path).status().unwrap();
    path.to_string_lossy().into_owned()
}

fn ran(c: &Case) -> Sessions {
    let (repo, at) = origin();
    let dir = scratch("machine");
    std::fs::create_dir_all(&dir).unwrap();
    let program = fake(&dir, c.name != "no_probe");
    let work = scratch("work");
    let (machine_mitra, machine_checks) = match c.name.as_str() {
        "no_mitra" => ("/nonexistent/mitra".to_string(), checks()),
        "bad_check" => (mitra(), vec!["false".to_string()]),
        _ => (mitra(), checks()),
    };
    let claude = || Agent { coder: Rc::new(HarnessCoder { harness: Harness::Claude { program: program.clone(), model: None } }), prompt: v::Prompt("You are careful.".into()) };
    let f = Factory {
        folder: v::Folder { path: work.clone(), repository: repo.to_string_lossy().into_owned(), model_root: String::new(), build_root: String::new() },
        agents: Agents { intuition: claude(), search: claude(), compress: claude() },
        budget: v::Budget { cycles: 2, tokens: 1_000_000, seconds: 3600, stall: 2 },
        git: Box::new(GitCli),
        mitra: Box::new(MitraCli { program: mitra() }),
        build: Box::new(Cargo { checks: checks() }),
        machine: Box::new(Host { mitra: machine_mitra, checks: machine_checks }),
    };
    let q = v::Request { model: counter(), ask: v::Prompt("Build it in Rust.".into()), at, output: v::Location("factory/counter".into()) };
    // The factory may itself run inside Claude Code: a session must not
    // take that for its own.
    std::env::set_var("CLAUDECODE", "1");
    let r = match f.run(&q) {
        Ok(d) => d.report,
        Err(r) => r,
    };
    let logged: Vec<i64> = r.log.0.iter().filter_map(|l| cost(l)).map(|(_, t, _)| t).collect();
    let text = std::fs::read_to_string(dir.join("calls.txt")).unwrap_or_default();
    let work = std::fs::canonicalize(&work).unwrap_or(work);
    let mut k = 0;
    let calls = text
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let probe = f[6] == "1";
            let logged_tokens = if probe {
                0
            } else {
                k += 1;
                logged.get(k - 1).copied().unwrap_or(-1)
            };
            Call {
                probe,
                args: f[1].split('\u{1f}').filter(|a| !a.is_empty()).map(String::from).collect(),
                in_folder: Path::new(f[2]) == work,
                history: f[4].parse().unwrap_or(0),
                nested: !f[3].is_empty(),
                awake: f[5] == "1",
                said_tokens: f[7].parse().unwrap(),
                logged_tokens,
            }
        })
        .collect();
    // Something puts the machine to sleep: macOS, or Linux under systemd.
    let sleeps = cfg!(target_os = "macos") || (cfg!(target_os = "linux") && Path::new("/run/systemd/system").exists());
    Sessions { name: c.name.clone(), want_ready: c.ready, ready: r.stop != v::Stop::Failed(v::Failure::Environment), sleeps, calls }
}

/// Runs the factory once for each case of the file, in order.
// mitra: implements Sessions::from
fn run_machines(place: &str) -> Vec<Sessions> {
    mitra::entries::<Case>(place).iter().map(ran).collect()
}

#[test]
fn sessions_read() {
    assert!(Path::new("sessions.cases").exists(), "the tests run from the crate's folder");
    let runs = run_machines("sessions.cases");
    for m in &runs {
        println!("{} ready {} (want {}): {} calls", m.name, m.ready, m.want_ready, m.calls.len());
        for c in &m.calls {
            println!("  probe {} folder {} history {} nested {} awake {} tokens {}/{} args {:?}", c.probe, c.in_folder, c.history, c.nested, c.awake, c.said_tokens, c.logged_tokens, c.args);
        }
    }
    // The one run of the reader, printed as its row.
    mitra::row("run_machines", &mitra::Inputs::inputs(&("sessions.cases",)), &runs);
}
