//! The system side of the `evals` blocks of world.mitra: what the
//! factory uses and does not own, played on the real thing. Git on a
//! repository made here, the build on crates made here, `mitra` itself,
//! a harness that is a small program, and this machine. Each test plays
//! each line of its table, prints what every `then` gave as a row
//! `mitra explain` reads, then asserts that all hold.
//!
//! `mitra` is the one built at the repository's root (`cargo build
//! --release -p mitra-cli`), or the one FACTORY_MITRA names.

use mitra_factory::briefing::Briefing;
use mitra_factory::build::Cargo;
use mitra_factory::coder::{Harness, HarnessCoder};
use mitra_factory::git::GitCli;
use mitra_factory::machine::Host;
use mitra_factory::mitra::{lost, MitraCli};
use mitra_factory::run::{run, scratch, write};
use mitra_factory::vocabulary::*;
use mitra_factory::world::{Build, Coder, Git, Machine, Mitra};
use std::path::{Path, PathBuf};

/// Prints a line of the test `at` as its row, and gives it back when a
/// `then` failed.
fn row(at: &str, line: &str, thens: &[bool]) -> Option<String> {
    let said: Vec<String> = thens.iter().map(bool::to_string).collect();
    let gave = match &said[..] {
        [one] => one.clone(),
        many => format!("({})", many.join(", ")),
    };
    println!("mitra: row {at} ({line}) -> {gave}");
    thens.contains(&false).then(|| format!("{at} ({line}): {gave}"))
}

/// Every line of a table holds: the ones that do not are all said.
fn all_hold(failed: impl IntoIterator<Item = Option<String>>) {
    let failed: Vec<String> = failed.into_iter().flatten().collect();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

// ---- The samples.

fn mitra() -> String {
    let p = std::env::var("FACTORY_MITRA").map(PathBuf::from).unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/mitra"));
    assert!(p.exists(), "no mitra at {}: build it with `cargo build --release -p mitra-cli` at the repository's root", p.display());
    p.to_string_lossy().into_owned()
}

// mitra: implements Samples::model
fn model(name: &str) -> Model {
    let toy = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("toys/counter/model.mitra")).unwrap();
    let text = match name {
        "the counter" => toy,
        "the counter, a promise reworded" => toy.replace("counting never passes the limit", "counting stops at the limit"),
        "the counter, with a scenario" => {
            toy + "\nsubject Scenario {\n    evals resets {\n        test zero {\n            when let c = Counter::reset(Counter { count: 1, limit: 2 });\n            then c.count == 0;\n        }\n    }\n}\n"
        }
        "nothing promised" => "// a tool that counts words\n".to_string(),
        "not Mitra" => "subject A {\n    ensure up: \"goes up\"\n".to_string(),
        "a promise that rests on nothing" => "subject A {\n    fn f(x: integer) -> y: integer { x }\n    ensure up: \"goes up\";\n}\n".to_string(),
        _ => panic!("no model `{name}`"),
    };
    Model { files: [("model.mitra".to_string(), text.into_bytes()), ("mitra.toml".to_string(), vec![])].into(), entry: "model.mitra".into() }
}

const CARGO: &str = "[package]\nname = \"sample\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n";

// mitra: implements Samples::tree
fn tree(name: &str) -> Tree {
    let lib = match name {
        "no code" => return Tree::default(),
        "one test" => "#[test]\nfn one() {}\n",
        "one test, not formatted" => "#[test]\nfn one( ) { }\n",
        "one test, which fails" => "#[test]\nfn one() {\n    panic!();\n}\n",
        "does not compile" => "#[test]\nfn one() {\n    missing();\n}\n",
        _ => panic!("no crate `{name}`"),
    };
    Tree { files: [("Cargo.toml".to_string(), CARGO.into()), ("src/lib.rs".to_string(), lib.into())].into() }
}

/// A harness that is a program: the brief on its input, its answer on
/// its output.
// mitra: implements Samples::coder
fn coder(name: &str) -> HarnessCoder {
    let does = match name {
        "says done" => "echo 'VERDICT: done'",
        "says go on" => "echo 'VERDICT: go on'",
        "repeats its brief" => "cat",
        // The command between the first backquotes, as a shell runs it.
        "runs what it is asked" => "sh -c \"$(cut -d '`' -f 2)\"",
        "fails" => "exit 1",
        _ => panic!("no harness `{name}`"),
    };
    let dir = scratch("coder");
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("harness.sh");
    std::fs::write(&program, format!("#!/bin/sh\n{does}\n")).unwrap();
    assert!(run(&dir, "chmod", &["+x", "harness.sh"]).ok);
    HarnessCoder { harness: Harness::Command { program: program.to_string_lossy().into_owned() } }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=test", "-c", "user.email=test@localhost"];
    all.extend(args);
    let r = run(dir, "git", &all);
    assert!(r.ok, "git {args:?}: {}", r.err);
    r.out.trim().to_string()
}

/// "empty": a folder that is there and holds nothing. "the counter": one
/// not made yet, whose repository has one commit, a README.
// mitra: implements Samples::folder
fn folder(name: &str) -> Folder {
    let mut f = Folder { path: scratch("folder"), repository: String::new(), model_root: String::new(), build_root: String::new() };
    match name {
        "empty" => std::fs::create_dir_all(&f.path).unwrap(),
        "the counter" => {
            let origin = scratch("origin");
            std::fs::create_dir_all(&origin).unwrap();
            git(&origin, &["init", "--quiet", "-b", "main"]);
            std::fs::write(origin.join("README.md"), "A counter.\n").unwrap();
            git(&origin, &["add", "-A"]);
            git(&origin, &["commit", "--quiet", "-m", "start"]);
            f.repository = origin.to_string_lossy().into_owned();
        }
        _ => panic!("no folder `{name}`"),
    }
    f
}

/// The model of this name, on the repository's first commit.
// mitra: implements Samples::request
fn request(name: &str) -> Request {
    Request { model: model(name), ask: prompt("Build it in Rust."), at: Revision("origin/main".into()), output: Location("factory/counter".into()) }
}

// mitra: implements Samples::state
fn state(name: &str) -> mitra_factory::vocabulary::Run {
    mitra_factory::vocabulary::Run {
        model: model("the counter"),
        tree: tree(name),
        tip: Revision("tip".into()),
        tests: built(name),
        tally: Tally::default(),
        size: 0,
        cycles: 0,
        stall: 0,
        spent: Spent::default(),
        focus: Focus::default(),
        last: Diff::default(),
        stop: None,
        log: Log::default(),
    }
}

// Texts, each of the words given.

// mitra: implements Samples::prompt
fn prompt(words: &str) -> Prompt {
    Prompt(words.into())
}
// mitra: implements Samples::brief
fn brief(words: &str) -> Brief {
    Brief(words.into())
}
// mitra: implements Samples::focus
fn focus(words: &str) -> Focus {
    Focus(words.into())
}
// mitra: implements Samples::change
fn change(words: &str) -> Diff {
    Diff(words.into())
}
// mitra: implements Samples::log
fn log(words: &str) -> Log {
    Log::of(words)
}

// mitra: implements Samples::session
fn session(f: &Folder) {
    std::fs::write(f.path.join("notes.txt"), "a session was here\n").unwrap();
}

// mitra: implements Samples::branches
fn branches(f: &Folder) -> Vec<String> {
    let all = git(Path::new(&f.repository), &["for-each-ref", "--format=%(refname:short)"]);
    all.lines().filter(|b| *b != "main").map(String::from).collect()
}

// mitra: implements Samples::commits
fn commits(f: &Folder, at: &Revision) -> i64 {
    let at = git(&f.path, &["rev-parse", &at.0]);
    git(Path::new(&f.repository), &["rev-list", "--count", "--branches", &format!("^{at}")]).parse().unwrap()
}

// ---- What the world gave, printed before the row that read it. A value
// the model does not look into is written by a name, `#tip`.

fn given(f: &str, args: &str, gave: &str) {
    println!("mitra: given {f} ({args}) -> {gave}");
}

/// A sample taken by its name: the value is written `#` and its kind.
fn sampled(kind: &str, name: &str) {
    given(&format!("Samples::{kind}"), &format!("{name:?}"), &format!("#{kind}"));
}

/// What a call that may fail gave: `Ok` of what it is, or `Err(#why)`.
fn result<T, E>(r: &Result<T, E>, ok: &str) -> String {
    match r {
        Ok(_) => format!("Ok({ok})"),
        Err(_) => "Err(#why)".to_string(),
    }
}

// ---- Git::writes.

const REQUEST: &str = "Request { model: #model, ask: #ask, at: #at, output: #output }";

/// A request started, on a repository of its own.
fn started() -> (Folder, Request, Result<Revision, Log>) {
    let (f, q) = (folder("the counter"), request("the counter"));
    let start = GitCli.start(&f, &q);
    sampled("folder", "the counter");
    given("Samples::request", "\"the counter\"", REQUEST);
    given("Git::start", &format!("#folder, {REQUEST}"), &result(&start, "#tip"));
    (f, q, start)
}

/// The folder committed on `tip`: the same revision, or another.
fn committed(f: &Folder, tip: &Revision) -> Result<Revision, Log> {
    let end = GitCli.commit(f, tip, &log("a session"));
    let same = end.as_ref() == Ok(tip);
    given("Git::commit", "#folder, #tip, #message", &result(&end, if same { "#tip" } else { "#next" }));
    end
}

// mitra: implements Git::unchanged
#[test]
fn unchanged() {
    let (f, _, start) = started();
    let tip = start.unwrap();
    let end = committed(&f, &tip);
    all_hold([row("Git::unchanged", "#message", &[end == Ok(tip)])]);
}

// mitra: implements Git::changed
#[test]
fn changed() {
    let (f, q, start) = started();
    let tip = start.unwrap();
    session(&f);
    given("Samples::session", "#folder", "()");
    let end = committed(&f, &tip);
    let out = end.as_ref().map_err(Log::clone).and_then(|tip| GitCli.branch(&f, &q.at, tip, &q.output));
    let (all, ahead) = (branches(&f), commits(&f, &q.at));
    given("Git::branch", "#folder, #at, #next, #output", &result(&out, "#branch"));
    given("Samples::branches", "#folder", &format!("{all:?}"));
    given("Samples::commits", "#folder, #at", &ahead.to_string());
    let thens = [end != Ok(tip), out.is_ok(), all == ["factory/counter"], ahead == 2];
    all_hold([row("Git::changed", "#message", &thens)]);
}

// mitra: implements Git::taken
#[test]
fn taken() {
    let f = folder("empty");
    session(&f);
    let r = GitCli.start(&f, &request("the counter"));
    sampled("folder", "empty");
    given("Samples::session", "#folder", "()");
    given("Samples::request", "\"the counter\"", REQUEST);
    given("Git::start", &format!("#folder, {REQUEST}"), &result(&r, "#tip"));
    all_hold([row("Git::taken", "", &[r.is_err()])]);
}

// ---- Mitra::judges and Mitra::compares.

// mitra: implements Mitra::checked
#[test]
fn checked() {
    let m = MitraCli { program: mitra() };
    let lines = [("the counter", true), ("nothing promised", false), ("not Mitra", false), ("a promise that rests on nothing", false)];
    all_hold(lines.map(|(name, passes)| {
        let r = m.check(&model(name));
        sampled("model", name);
        given("Mitra::check", "#model", &result(&r, "#model"));
        row("Mitra::checked", &format!("{name:?}, {passes}"), &[r.is_ok() == passes])
    }));
}

// mitra: implements Mitra::tallied
#[test]
fn tallied() {
    const NONE: &str = "Tests { run: 0, failed: 0, lint: 0, said: Log { .. }, .. }";
    let m = MitraCli { program: mitra() };
    let lines = [("the counter", 0), ("the counter, with a scenario", 1)];
    all_hold(lines.map(|(name, scenarios)| {
        let (f, asked) = (folder("empty"), model(name));
        write(&f.path, &asked.files).unwrap();
        let y = m.explain(&f, &asked, &tree("no code"), &Tests::default());
        sampled("model", name);
        sampled("tree", "no code");
        let tally = format!(
            "Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, unmeasured: {}, said: #said }}",
            y.explained, y.assumed, y.contradicted, y.unsupported, y.unmeasured
        );
        given("Mitra::explain", &format!("#model, #tree, {NONE}"), &tally);
        row("Mitra::tallied", &format!("{name:?}, {scenarios}, {NONE}"), &[y.unsupported > 0, y.contradicted == 0, y.unmeasured == scenarios])
    }));
}

// mitra: implements Mitra::compared
#[test]
fn compared() {
    let lines = [("the counter", 0), ("the counter, a promise reworded", 1), ("nothing promised", 6)];
    all_hold(lines.map(|(name, n)| {
        let gone = lost(&model("the counter"), &model(name));
        let new = if name == "the counter" { "#model" } else { "#new" };
        sampled("model", "the counter");
        given("Samples::model", &format!("{name:?}"), new);
        let names: Vec<String> = (1..=gone.len()).map(|k| format!("#p{k}")).collect();
        given("Mitra::lost", &format!("#model, {new}"), &format!("[{}]", names.join(", ")));
        row("Mitra::compared", &format!("{name:?}, {n}"), &[gone.len() == n])
    }));
}

// ---- Build::tested.

/// The build run on the crate of this name, its format checked.
fn built(name: &str) -> Tests {
    let (f, t) = (folder("empty"), tree(name));
    write(&f.path, &t.files).unwrap();
    Cargo { checks: vec!["cargo fmt --check".into()] }.run(&f, &t)
}

// mitra: implements Build::read
#[test]
fn read() {
    let lines = [("one test", 1, 0, 0), ("one test, not formatted", 1, 0, 1), ("one test, which fails", 1, 1, 0), ("does not compile", 0, 1, 0)];
    all_hold(lines.map(|(name, ran, failed, lint)| {
        let r = built(name);
        sampled("tree", name);
        given("Build::run", "#tree", &format!("Tests {{ run: {}, failed: {}, lint: {}, said: #said, .. }}", r.run, r.failed, r.lint));
        row("Build::read", &format!("{name:?}, {ran}, {failed}, {lint}"), &[r.run == ran, r.failed == failed, r.lint == lint])
    }));
}

// ---- Coder::works.

/// One session of the harness of this name, told `build it`.
fn worked(name: &str) -> Result<Session, Fault> {
    let r = coder(name).work(&brief("build it"), &folder("empty"), "");
    sampled("coder", name);
    given("Samples::brief", "\"build it\"", "#brief");
    sampled("folder", "empty");
    if r.is_ok() {
        given("Samples::log", "\"build it\"", "#heard");
    }
    let spent = |s: &Spent| format!("Spent {{ tokens: {}, seconds: {} }}", s.tokens, s.seconds);
    let gave = match &r {
        Ok(x) => {
            let summary = if x.summary == log("build it") { "#heard" } else { "#summary" };
            format!("Ok(Session {{ model: #model, tree: #tree, done: {}, focus: #focus, summary: {summary}, spent: {} }})", x.done, spent(&x.spent))
        }
        Err(e) => format!("Err(Fault {{ said: #said, spent: {} }})", spent(&e.spent)),
    };
    given("Coder::work", "#coder, #brief, #folder", &gave);
    r
}

// mitra: implements Coder::answered
#[test]
fn answered() {
    let lines = [("says done", true, false), ("says go on", false, false), ("repeats its brief", false, true)];
    all_hold(lines.map(|(name, done, heard)| {
        let r = worked(name);
        let thens = [r.as_ref().is_ok_and(|x| x.done == done), r.as_ref().is_ok_and(|x| (x.summary == log("build it")) == heard)];
        row("Coder::answered", &format!("{name:?}, {done}, {heard}"), &thens)
    }));
}

// mitra: implements Coder::broken
#[test]
fn broken() {
    all_hold([row("Coder::broken", "", &[worked("fails").is_err_and(|e| e.spent.tokens == 0)])]);
}

// ---- Machine::ready.

// mitra: implements Machine::probed
#[test]
fn probed() {
    let m = Host { mitra: mitra(), checks: vec!["cargo fmt --check".into()] };
    let lines = [("runs what it is asked", true), ("says done", false), ("fails", false)];
    all_hold(lines.map(|(name, ready)| {
        let r = m.probe(&folder("empty"), &[&coder(name)]);
        sampled("folder", "empty");
        sampled("coder", name);
        given("Machine::probe", "#folder, [#coder]", &result(&r, "#folder"));
        row("Machine::probed", &format!("{name:?}, {ready}"), &[r.is_ok() == ready])
    }));
}

// ---- Briefing::told and Briefing::guided.

// mitra: implements Briefing::says
fn says(b: &Brief, words: &str) -> bool {
    b.0.contains(words)
}

/// Whether the brief written `name` holds the words, printed as given.
fn heard(name: &str, b: &Brief, words: &str) -> bool {
    let s = says(b, words);
    given("Briefing::says", &format!("{name}, {words:?}"), &s.to_string());
    s
}

/// The brief of a role, each given the same state, and what it was made
/// of, printed.
fn briefed(role: Role) -> (&'static str, Brief) {
    let (p, ask) = (prompt("You are careful."), prompt("Build it in Rust."));
    let (f, w) = (folder("empty"), state("one test, which fails"));
    let run = "Run { model: #model, tree: #tree, tip: #start, tests: Tests { run: 1, failed: 1, lint: 0, said: #said, .. }, tally: Tally { explained: 0, assumed: 0, contradicted: 0, unsupported: 0, unmeasured: 0, said: #none }, size: 0, cycles: 0, stall: 0, spent: Spent { tokens: 0, seconds: 0 }, focus: #nowhere, last: #nothing, stop: None, log: #none }";
    given("Samples::prompt", "\"You are careful.\"", "#prompt");
    given("Samples::prompt", "\"Build it in Rust.\"", "#ask");
    sampled("folder", "empty");
    given("Samples::state", "\"one test, which fails\"", run);
    match role {
        Role::Intuition => {
            given("Briefing::intuition", &format!("#prompt, #ask, #folder, {run}"), "#intuition");
            ("#intuition", Briefing::intuition(&p, &ask, &f, &w))
        }
        Role::Search => {
            given("Samples::focus", "\"the Judge\"", "#focus");
            given("Briefing::search", &format!("#prompt, #ask, #focus, #folder, {run}"), "#search");
            ("#search", Briefing::search(&p, &ask, &focus("the Judge"), &f, &w))
        }
        Role::Compress => {
            given("Samples::change", "\"+ one line\"", "#change");
            given("Briefing::compress", &format!("#prompt, #ask, #change, #folder, {run}"), "#compress");
            ("#compress", Briefing::compress(&p, &ask, &change("+ one line"), &f, &w))
        }
    }
}

/// What every brief of `role` is told, then the words of its own.
fn told(at: &str, (name, b): &(&str, Brief), role: &str, own: &str) {
    let every = [role, "You are careful.", "Build it in Rust."].map(|w| heard(name, b, w));
    let thens = [!every.contains(&false), heard(name, b, "Tests: 1 run, 1 failed"), heard(name, b, own)];
    all_hold([row(at, "", &thens)]);
}

// mitra: implements Briefing::intuition_told
#[test]
fn intuition_told() {
    told("Briefing::intuition_told", &briefed(Role::Intuition), "# Your role: Intuition", "VERDICT: done");
}

// mitra: implements Briefing::search_told
#[test]
fn search_told() {
    told("Briefing::search_told", &briefed(Role::Search), "# Your role: Search", "the Judge");
}

// mitra: implements Briefing::compress_told
#[test]
fn compress_told() {
    told("Briefing::compress_told", &briefed(Role::Compress), "# Your role: Compress", "+ one line");
}

// mitra: implements Briefing::guided_all
#[test]
fn guided_all() {
    let all = [Role::Intuition, Role::Search, Role::Compress].map(briefed);
    let every = |words: &str| all.iter().filter(|(name, b)| heard(name, b, words)).count() == all.len();
    all_hold([row("Briefing::guided_all", "", &[every("They block done; meet them first"), every("is advice, to take once nothing blocks")])]);
}
