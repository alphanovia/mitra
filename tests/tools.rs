//! The real tools (src/world.mitra) and the program (Factory::usage), on
//! temporary git repositories, with command harnesses and a scripted
//! `mitra` where the real one is not needed.
//! Each test here is seen by a review in evidence.mitra; Mitra lists
//! them as R004 (they print no row), which only lists them.

use mitra_factory::cli;
use mitra_factory::factory::Factory;
use mitra_factory::model::*;
use mitra_factory::tools::{answer, read_tally, run, scratch, Cargo, Harness, Kind, RealGit, RealMachine, RealMitra};
use mitra_factory::world::{self, Build, Coder, Git, Machine, Mitra};
use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn sh(dir: &Path, cmd: &str) -> String {
    let o = run(dir, "sh", &["-c", cmd], None, &[]);
    assert!(o.ok, "`{cmd}` failed: {}", o.both());
    o.out.trim().to_string()
}

/// An executable script.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// A bare repository with one commit holding a crate, a model and a
/// README; and that commit.
fn repo() -> (PathBuf, String) {
    let d = scratch("repo");
    let src = d.join("src-tree");
    std::fs::create_dir_all(src.join("src")).unwrap();
    std::fs::write(src.join("README.md"), "kept\n").unwrap();
    std::fs::write(src.join("Cargo.toml"), "[package]\nname = \"old\"\n").unwrap();
    std::fs::write(src.join("src/lib.rs"), "pub fn old() {}\n").unwrap();
    std::fs::write(src.join("src/old.mitra"), "subject Old { ensure o: \"old\"; }\n").unwrap();
    sh(&src, "git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -q -m seed");
    let rev = sh(&src, "git rev-parse HEAD");
    sh(&d, "git clone -q --bare src-tree repo.git");
    (d.join("repo.git"), rev)
}

fn model(text: &str) -> Model {
    Model { entry: "src/m.mitra".into(), files: [("src/m.mitra".to_string(), text.to_string()), ("mitra.toml".to_string(), String::new())].into() }
}

fn request(rev: &str, text: &str) -> Request {
    Request { model: model(text), ask: Prompt { text: "build it".into() }, at: Revision { hash: rev.into() }, output: Location { name: "out".into() } }
}

#[test]
fn git_starts_commits_and_branches_in_its_folder() {
    let (bare, rev) = repo();
    let git = RealGit { repository: bare.to_string_lossy().into() };
    let f = Folder { path: scratch("work").join("w"), entry: "src/m.mitra".into() };
    let tip = git.start(&f, &request(&rev, "subject M { ensure m: \"m\"; }\n")).expect("started");
    // a build from scratch, the requested model written, the rest kept
    assert!(f.path.join("README.md").exists());
    assert!(!f.path.join("Cargo.toml").exists() && !f.path.join("src/lib.rs").exists());
    assert!(!f.path.join("src/old.mitra").exists());
    assert_eq!(std::fs::read_to_string(f.path.join("src/m.mitra")).unwrap(), "subject M { ensure m: \"m\"; }\n");
    assert_eq!(sh(&f.path, "git log -1 --format=%s"), "factory: the request");
    // nothing changed: no commit
    assert_eq!(git.commit(&f, &tip, Role::Intuition, &Log::of("looked")).unwrap(), tip);
    // a change: one commit, the role and summary its message; target/ is not committed
    std::fs::write(f.path.join("Cargo.toml"), "[package]\nname = \"new\"\n").unwrap();
    std::fs::create_dir_all(f.path.join("target")).unwrap();
    std::fs::write(f.path.join("target/junk"), "x").unwrap();
    let t2 = git.commit(&f, &tip, Role::Search, &Log::of("wrote the crate")).unwrap();
    assert_ne!(t2, tip);
    assert_eq!(sh(&f.path, "git log -1 --format=%s"), "factory: Search: wrote the crate");
    assert!(sh(&f.path, "git ls-files").lines().all(|l| !l.starts_with("target")));
    assert!(git.change(&f, &tip, &t2).text.contains("+name = \"new\""));
    // the branch: from the request's revision, the request's commit then the session's
    let b = git.branch(&f, &Revision { hash: rev.clone() }, &t2, &Location { name: "out".into() }).unwrap();
    println!("branch {} from {} to {}", b.name, b.from.hash, b.tip.hash);
    assert_eq!((b.name.as_str(), b.from.hash.as_str(), &b.tip), ("out", rev.as_str(), &t2));
    let log = sh(&bare, &format!("git log --format=%s {rev}..out"));
    assert_eq!(log.lines().collect::<Vec<_>>(), ["factory: Search: wrote the crate", "factory: the request"]);
    // a folder that holds something already is refused
    assert!(git.start(&f, &request(&rev, "x")).is_err());
}

#[test]
fn lost_promises_and_the_models_diff() {
    let old = model("// a comment: ensure nothing;\nsubject A {\n    ensure kept: \"k\";\n    ensure gone: \"g\";\n    fn f(x: integer) -> y: integer { x } where {\n        claim same: y == x;\n    }\n}\n");
    let new = model("subject A {\n    ensure kept:   \"k\";\n    fn f(x: integer) -> y: integer { x } where {\n        claim same: y >= x;\n    }\n}\n");
    let lost = world::lost(&old, &new);
    println!("lost: {lost:?}");
    assert_eq!(
        lost.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
        ["claim same: y == x;", "ensure gone: \"g\";"]
    );
    assert!(world::lost(&old, &old).is_empty());
    let d = world::diff(&old, &new);
    println!("{}", d.text);
    assert!(d.text.starts_with("--- src/m.mitra\n+++ src/m.mitra\n"));
    for l in ["-// a comment: ensure nothing;", "-    ensure kept: \"k\";", "+    ensure kept:   \"k\";", "-    ensure gone: \"g\";", "-        claim same: y == x;", "+        claim same: y >= x;"] {
        assert!(d.text.lines().any(|x| x == l), "{l}");
    }
    assert!(!d.text.contains("fn f"));
    assert!(world::diff(&old, &old).text.is_empty());
    // the default verbs of the tools are these
    struct G;
    impl Git for G {
        fn start(&self, _: &Folder, _: &Request) -> Result<Revision, Log> { unreachable!() }
        fn commit(&self, _: &Folder, _: &Revision, _: Role, _: &Log) -> Result<Revision, Log> { unreachable!() }
        fn change(&self, _: &Folder, _: &Revision, _: &Revision) -> Diff { unreachable!() }
        fn branch(&self, _: &Folder, _: &Revision, _: &Revision, _: &Location) -> Result<Branch, Log> { unreachable!() }
    }
    assert_eq!(G.diff(&old, &new), d);
}

#[test]
fn mitra_checks_and_explains_through_its_program() {
    let d = scratch("mitra");
    let p = script(
        &d,
        "mitra",
        "echo \"$@\" > \"$(dirname \"$0\")/args\"\ncase \"$1\" in\ncheck) grep -q refuse \"$2\" && { echo 'error: refused'; exit 1; }; echo 'check: well formed';;\n\
         explain) echo 'unsupported  A::kept 0.50'; echo 'explain: 7 propositions, 4 explained, 1 assumed (0 waiting on a review), 1 contradicted, 1 unsupported; 0 findings';;\nesac\n",
    );
    let folder = Folder { path: d.join("w"), entry: "src/m.mitra".into() };
    std::fs::create_dir_all(folder.path.join("src")).unwrap();
    let m = RealMitra { program: p.to_string_lossy().into(), folder: folder.clone() };
    let good = model("subject A { ensure kept: \"k\"; }");
    assert_eq!(m.check(&good), Ok(good.clone()));
    assert!(m.check(&model("subject A { ensure refuse: \"k\"; }")).unwrap_err().text().contains("refused"));
    // a model that promises nothing is refused
    assert!(m.check(&model("// only words\nsubject A { }")).unwrap_err().text().contains("promises nothing"));
    let mut with_store = good.clone();
    with_store.files.insert("evidence.mitra".into(), String::new());
    let y = m.explain(&with_store, &Tree::default(), &Tests { run: 1, failed: 0, said: Log::of("test result: ok.") });
    println!("{y:?}");
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (4, 1, 1, 1));
    assert_eq!(y.said.lines, ["unsupported  A::kept 0.50"]);
    let args = std::fs::read_to_string(d.join("args")).unwrap();
    assert!(args.starts_with("explain src/m.mitra --code src --report ") && args.trim_end().ends_with("--store evidence.mitra"), "{args}");
    // a mitra that gives no verdict explains nothing
    let none = RealMitra { program: "/nonexistent/mitra".into(), folder };
    let y = none.explain(&good, &Tree::default(), &Tests::default());
    assert_eq!((y.explained, y.unsupported), (0, 1));
    assert!(read_tally("nothing").is_none());
}

/// The real `mitra`, when the environment has one: `MITRA`, or on the PATH.
fn real_mitra() -> Option<String> {
    if let Ok(p) = std::env::var("MITRA") {
        return Some(p);
    }
    let o = run(Path::new("."), "sh", &["-c", "command -v mitra"], None, &[]);
    o.ok.then(|| o.out.trim().to_string())
}

#[test]
fn real_mitra_where_there_is_one() {
    let Some(program) = real_mitra() else {
        println!("no mitra here: nothing to check");
        return;
    };
    let d = scratch("real-mitra");
    let folder = Folder { path: d.clone(), entry: "m.mitra".into() };
    let text = "subject calc {\n    fn double(x: integer) -> y: integer { x + x } where {\n        claim even: y == x + x;\n    }\n    ensure fast: \"doubling is quick\";\n}\n";
    let mut m = Model { entry: "m.mitra".into(), files: [("m.mitra".to_string(), text.to_string()), ("mitra.toml".to_string(), String::new())].into() };
    std::fs::write(d.join("m.mitra"), text).unwrap();
    std::fs::write(d.join("mitra.toml"), "").unwrap();
    let mitra = RealMitra { program, folder };
    assert_eq!(mitra.check(&m), Ok(m.clone()));
    let y = mitra.explain(&m, &Tree::default(), &Tests::default());
    println!("{y:?}");
    assert_eq!((y.explained, y.unsupported), (0, 2));
    assert!(y.said.lines.iter().any(|l| l.starts_with("ask[X012]")));
    std::fs::write(d.join("evidence.mitra"), "review calc::fast holds by \"human:t\";\nreview calc::double::even holds by \"human:t\";\n").unwrap();
    m.files.insert("evidence.mitra".into(), String::new());
    let y = mitra.explain(&m, &Tree::default(), &Tests::default());
    assert_eq!((y.explained, y.unsupported), (2, 0));
    m.files.insert("m.mitra".into(), "subject x { fn f( }".into());
    assert!(mitra.check(&m).is_err());
}

#[test]
fn the_build_runs_cargo_test_itself() {
    let d = scratch("build");
    let f = Folder { path: d.clone(), entry: "m.mitra".into() };
    let cargo = Cargo { program: "cargo".into(), folder: f };
    let t = cargo.run(&Tree::default());
    assert_eq!((t.run, t.failed), (0, 1));
    assert!(t.said.text().contains("no Cargo.toml"));
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(d.join("src/lib.rs"), "#[test]\nfn good() { println!(\"mitra: row seen\"); }\n#[test]\nfn bad() { assert!(false); }\n").unwrap();
    let t = cargo.run(&Tree::default());
    println!("{} run, {} failed", t.run, t.failed);
    assert_eq!((t.run, t.failed), (2, 1));
    // the output Mitra reads, what the tests printed among it
    assert!(t.said.text().contains("mitra: row seen") && t.said.text().contains("---- good stdout ----"));
    std::fs::write(d.join("src/lib.rs"), "fn broken( {}\n").unwrap();
    let t = cargo.run(&Tree::default());
    assert_eq!((t.run, t.failed), (0, 1));
    // the size: lines of the model and of the Rust code, blanks and comments aside
    let m = Model { entry: "m.mitra".into(), files: [("m.mitra".to_string(), "// c\nsubject A {\n\n}\n".to_string())].into() };
    let tree = Tree { files: [("src/lib.rs".to_string(), "fn a() {}\n// c\n".to_string()), ("README.md".to_string(), "x\n".to_string())].into() };
    assert_eq!(cargo.size(&m, &tree), 3);
}

/// A command harness: the brief on its input, its answer on its output.
fn harness(program: &Path) -> Harness {
    Harness { kind: Kind::Command, program: program.to_string_lossy().into(), model: None }
}

#[test]
fn a_command_harness_works_from_its_brief() {
    let d = scratch("harness");
    let p = script(
        &d,
        "agent",
        "cat > brief.txt\nmkdir -p src\necho 'subject B { ensure b: \"b\"; }' > src/m.mitra\necho 'pub fn b() {}' > src/lib.rs\n\
         echo 'I worked.'\necho 'VERDICT: done'\necho 'FOCUS: the judge,'\necho 'then the factory'\necho 'SUMMARY: wrote b'\n",
    );
    let f = Folder { path: d.join("w"), entry: "src/m.mitra".into() };
    std::fs::create_dir_all(&f.path).unwrap();
    let s = harness(&p).work(&Brief { text: "do b".into() }, &f).expect("a session");
    println!("{s:?}");
    assert_eq!(std::fs::read_to_string(f.path.join("brief.txt")).unwrap(), "do b");
    assert!(s.done);
    assert_eq!(s.focus.text, "the judge,\nthen the factory");
    assert_eq!(s.summary.lines, ["wrote b"]);
    assert_eq!(s.spent.tokens, 0);
    assert_eq!(s.model.files.keys().collect::<Vec<_>>(), ["src/m.mitra"]);
    assert_eq!(s.model.entry, "src/m.mitra");
    assert!(s.tree.files.contains_key("src/lib.rs") && s.tree.files.contains_key("brief.txt"));
    // go on, and an answer with no summary gives its last line
    let (done, focus, summary) = answer("VERDICT: go on\nFOCUS: x\n");
    assert!(!done && focus.text == "x" && summary.lines == ["FOCUS: x"]);
    // a harness that fails is a fault, its time counted
    let bad = script(&d, "bad", "echo 'out of credit' >&2\nexit 3\n");
    let e = harness(&bad).work(&Brief::default(), &f).unwrap_err();
    assert!(e.said.text().contains("out of credit"));
    assert!(harness(Path::new("/nonexistent/agent")).work(&Brief::default(), &f).is_err());
}

#[test]
fn the_harnesses_run_bare() {
    let claude = Harness { kind: Kind::Claude, program: "claude".into(), model: Some("m1".into()) };
    let (p, args, envs) = claude.command_line();
    println!("{p} {args:?} {envs:?}");
    assert_eq!(p, "claude");
    for a in ["-p", "--dangerously-skip-permissions", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence"] {
        assert!(args.iter().any(|x| x == a), "{a}");
    }
    // no user settings: only the project's own (the work folder holds none)
    let i = args.iter().position(|x| x == "--setting-sources").unwrap();
    assert_eq!(args[i + 1], "project");
    assert!(args.windows(2).any(|w| w == ["--model", "m1"]));
    assert!(envs.iter().any(|(k, v)| k == "CLAUDE_CODE_DISABLE_AUTO_MEMORY" && v == "1"));
    let open = Harness { kind: Kind::Opencode, program: "opencode".into(), model: None };
    let (p, args, envs) = open.command_line();
    assert_eq!((p.as_str(), args), ("opencode", vec!["run".to_string()]));
    assert!(envs.iter().any(|(k, _)| k == "OPENCODE_DISABLE_PROJECT_CONFIG"));
    let (p, args, envs) = harness(Path::new("/bin/agent")).command_line();
    assert_eq!((p.as_str(), args.len(), envs.len()), ("/bin/agent", 0, 0));
}

/// A harness that runs the shell command it is asked to.
fn obliging(d: &Path) -> PathBuf {
    script(d, "obliging", "cat > /dev/null\necho ok > probe.txt\necho 'SUMMARY: probed'\n")
}

fn machine(mitra: &str, awake: Option<Vec<String>>) -> RealMachine {
    RealMachine { cargo: "cargo".into(), mitra: mitra.into(), awake, held: RefCell::new(None) }
}

#[test]
fn the_machine_is_probed_before_any_session() {
    let d = scratch("machine");
    let f = Folder { path: d.join("w"), entry: "m.mitra".into() };
    let mitra = script(&d, "mitra", "exit 2\n");
    let good = harness(&obliging(&d));
    let lazy = harness(&script(&d, "lazy", "cat > /dev/null\necho 'SUMMARY: did nothing'\n"));
    let m = machine(&mitra.to_string_lossy(), None);
    assert_eq!(m.probe(&f, &[&good, &good]), Ok(f.clone()));
    let e = m.probe(&f, &[&good, &lazy]).unwrap_err();
    println!("{}", e.text());
    assert!(e.text().contains("harness 2 ran no shell command"));
    assert!(machine("/nonexistent/mitra", None).probe(&f, &[&good]).unwrap_err().text().contains("mitra is not there"));
    let mut no_cargo = machine(&mitra.to_string_lossy(), None);
    no_cargo.cargo = "/nonexistent/cargo".into();
    assert!(no_cargo.probe(&f, &[&good]).unwrap_err().text().contains("the build does not test"));
    // in a run, a machine that fails stops it before any session
    let s = cli::Settings {
        repository: "/nonexistent/repo.git".into(),
        folder: d.join("run"),
        mitra: "/nonexistent/mitra".into(),
        budget: Budget { cycles: 1, tokens: 10, seconds: 10, stall: 1 },
        intuition: role(&obliging(&d)),
        search: role(&obliging(&d)),
        compress: role(&obliging(&d)),
    };
    let f: Factory = cli::factory(&s, "m.mitra");
    let q = Request { model: model("subject A { ensure a: \"a\"; }"), ..request("HEAD", "") };
    let f = Factory { mitra: Box::new(Agreeing), ..f };
    let r = f.run(&q).unwrap_err();
    assert_eq!(r.stop, Stop::Failed(Failure::Environment));
    assert!(!d.join("run").exists());
}

/// A Mitra that takes every model.
struct Agreeing;
impl Mitra for Agreeing {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        Ok(m.clone())
    }
    fn explain(&self, _: &Model, _: &Tree, _: &Tests) -> Tally {
        Tally::default()
    }
}

fn role(program: &Path) -> cli::Role {
    cli::Role { harness: Kind::Command, program: program.to_string_lossy().into(), model: None, prompt: "p".into() }
}

#[test]
fn the_machine_is_kept_awake_until_the_run_ends() {
    let d = scratch("awake");
    let f = Folder { path: d.join("w"), entry: "m.mitra".into() };
    let mitra = script(&d, "mitra", "exit 2\n");
    let m = machine(&mitra.to_string_lossy(), Some(vec!["sleep".into(), "1000".into()]));
    assert!(!m.awake_now());
    m.probe(&f, &[&harness(&obliging(&d))]).unwrap();
    let pid = m.held.borrow().as_ref().unwrap().id();
    println!("kept awake by {pid}");
    assert!(m.awake_now());
    drop(m); // the run ended
    assert!(!Path::new(&format!("/proc/{pid}")).exists() || std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z"));
    // the real machine finds what keeps it awake where there is one
    let real = RealMachine::new("cargo", "mitra");
    println!("awake by {:?}", real.awake);
}

#[test]
fn the_program_reads_its_command_line_and_settings() {
    let args: Vec<String> = "--settings s.toml --model m --entry src/f.mitra --at abc --output out --ask hi --report r.json"
        .split(' ')
        .map(String::from)
        .collect();
    let a = cli::parse_args(&args).unwrap();
    assert_eq!(
        a,
        cli::Args {
            settings: "s.toml".into(),
            model: "m".into(),
            entry: "src/f.mitra".into(),
            at: "abc".into(),
            output: "out".into(),
            ask: "hi".into(),
            report: Some("r.json".into())
        }
    );
    assert!(cli::parse_args(&args[..8]).unwrap_err().contains("--output is missing"));
    assert!(cli::parse_args(&["--bogus".into(), "x".into()]).is_err());
    assert_eq!(cli::main_with(&[]), 2);
    let s = cli::read_settings(include_str!("../factory.example.toml")).unwrap();
    println!("{s:?}");
    assert_eq!(s.budget, Budget { cycles: 8, tokens: 2_000_000, seconds: 5400, stall: 2 });
    assert_eq!((s.repository.as_str(), s.mitra.as_str()), ("/path/to/repo.git", "/path/to/mitra"));
    assert_eq!(s.intuition.harness, Kind::Claude);
    assert!(s.compress.prompt.starts_with("You are the Compress"));
    let cmd = cli::read_settings(&include_str!("../factory.example.toml").replace("[search]\nharness = \"claude\"", "[search]\nharness = \"command\"\nprogram = \"/bin/a\"")).unwrap();
    assert_eq!((cmd.search.harness, cmd.search.program.as_str()), (Kind::Command, "/bin/a"));
    assert!(cli::read_settings("repository = 1").is_err());
    // the report's JSON
    let r = Report {
        stop: Stop::Failed(Failure::Git),
        cycles: 2,
        spent: Spent { tokens: 5, seconds: 6 },
        tests: Tests { run: 3, failed: 1, said: Log::default() },
        tally: Tally { explained: 1, assumed: 2, contradicted: 3, unsupported: 4, said: Log::default() },
        input: Model::default(),
        output: Model::default(),
        change: Diff { text: "d".into() },
        lost: vec![Promise { text: "ensure a: \"a\";".into() }],
        log: Log::of("cycle 1 Intuition: 5 tokens, 6 s; x"),
    };
    let j = cli::report_json(None, &r);
    assert_eq!(
        j,
        serde_json::json!({ "branch": null, "stop": "Failed(Git)", "cycles": 2, "spent": { "tokens": 5, "seconds": 6 },
            "tests": { "run": 3, "failed": 1 }, "tally": { "explained": 1, "assumed": 2, "contradicted": 3, "unsupported": 4 },
            "lost": ["ensure a: \"a\";"], "change": "d", "log": ["cycle 1 Intuition: 5 tokens, 6 s; x"] })
    );
    let b = Branch { name: "o".into(), from: Revision { hash: "a".into() }, tip: Revision { hash: "b".into() } };
    assert_eq!(cli::report_json(Some(&b), &r)["branch"], serde_json::json!({ "name": "o", "from": "a", "tip": "b" }));
}

#[test]
fn the_program_runs_a_request_end_to_end() {
    let (bare, rev) = repo();
    let d = scratch("e2e");
    let briefs = d.join("briefs");
    std::fs::create_dir_all(&briefs).unwrap();
    let agent = script(
        &d,
        "agent",
        &format!(
            "brief=$(cat)\nn=$(ls {b} | wc -l)\nprintf '%s' \"$brief\" > {b}/$n\ncase \"$brief\" in\n\
             *'This is a check'*) echo ok > probe.txt; echo 'SUMMARY: probed';;\n\
             *'# Your role: Intuition'*) if [ -f Cargo.toml ]; then echo 'VERDICT: done'; else echo 'VERDICT: go on'; fi; echo 'FOCUS: write the crate'; echo 'SUMMARY: looked';;\n\
             *'# Your role: Search'*) mkdir -p src; printf '[package]\\nname = \"e\"\\nversion = \"0.1.0\"\\nedition = \"2021\"\\n' > Cargo.toml; printf '#[test]\\nfn e() {{}}\\n' > src/lib.rs; echo 'SUMMARY: wrote the crate';;\n\
             *) echo 'SUMMARY: nothing to compress';;\nesac\n",
            b = briefs.display()
        ),
    );
    let mitra = script(
        &d,
        "mitra",
        "case \"$1\" in\ncheck) echo 'check: well formed';;\nexplain) if [ -f Cargo.toml ]; then echo 'explain: 3 propositions, 3 explained, 0 assumed (0 waiting on a review), 0 contradicted, 0 unsupported; 0 findings'; \
         else echo 'unsupported  A::a'; echo 'explain: 1 propositions, 0 explained, 0 assumed (0 waiting on a review), 0 contradicted, 1 unsupported; 0 findings'; fi;;\nesac\n",
    );
    let model_dir = d.join("model");
    std::fs::create_dir_all(model_dir.join("src")).unwrap();
    std::fs::write(model_dir.join("src/m.mitra"), "subject A { ensure a: \"a\"; }\n").unwrap();
    std::fs::write(model_dir.join("mitra.toml"), "").unwrap();
    let settings = d.join("settings.toml");
    let role = |r: &str| format!("[{r}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are the {r}.\"\n", agent.display());
    std::fs::write(
        &settings,
        format!(
            "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{}\"\n[budget]\ncycles = 4\ntokens = 1000\nseconds = 600\nstall = 2\n{}{}{}",
            bare.display(),
            d.join("work").display(),
            mitra.display(),
            role("intuition"),
            role("search"),
            role("compress")
        ),
    )
    .unwrap();
    let report = d.join("report.json");
    let args: Vec<String> = [
        "--settings",
        &settings.to_string_lossy(),
        "--model",
        &model_dir.to_string_lossy(),
        "--entry",
        "src/m.mitra",
        "--at",
        &rev,
        "--output",
        "built",
        "--ask",
        "in Rust, please",
        "--report",
        &report.to_string_lossy(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let code = cli::main_with(&args);
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&j).unwrap());
    assert_eq!(code, 0);
    assert_eq!(j["stop"], "Done");
    assert_eq!(j["cycles"], 2);
    assert_eq!(j["tests"], serde_json::json!({ "run": 1, "failed": 0 }));
    assert_eq!(j["tally"]["unsupported"], 0);
    assert_eq!(j["branch"]["name"], "built");
    assert_eq!(j["branch"]["from"], rev.as_str());
    assert_eq!(j["lost"], serde_json::json!([]));
    let log: Vec<String> = j["log"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert_eq!(log.len(), 4);
    assert!(log[0].starts_with("cycle 1 Intuition: 0 tokens, ") && log[0].contains("tests 0 run, 1 failed;") && log[0].ends_with("says go on; looked"));
    assert!(log[1].starts_with("cycle 1 Search: 0 tokens, ") && log[1].contains("tests 1 run, 0 failed; 3 explained"));
    assert!(log[3].starts_with("cycle 2 Intuition:") && log[3].contains("says done"));
    // the branch: the request's commit, then the search's
    let subjects = sh(&bare, &format!("git log --format=%s {rev}..built"));
    assert_eq!(subjects.lines().collect::<Vec<_>>(), ["factory: Search: wrote the crate", "factory: the request"]);
    // each session was told its role, the ask and its state (the probes first)
    let mut told: Vec<String> = (0..std::fs::read_dir(&briefs).unwrap().count()).map(|i| std::fs::read_to_string(briefs.join(i.to_string())).unwrap()).collect();
    told.retain(|b| !b.contains("This is a check"));
    assert_eq!(told.len(), 4);
    assert!(told[0].contains("You are the intuition.") && told[0].contains("in Rust, please") && told[0].contains("Tests: 0 run, 1 failed.") && told[0].contains("unsupported  A::a"));
    assert!(told[1].contains("# Your role: Search") && told[1].contains("## Your focus\nwrite the crate"));
    assert!(told[2].contains("# Your role: Compress") && told[2].contains("+fn e() {}"));
    assert!(told[3].contains("Tests: 1 run, 0 failed.") && told[3].contains("cycle 1 Compress:"));
}
