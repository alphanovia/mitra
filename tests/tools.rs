//! The real tools (src/world.mitra) and the program (Factory::usage), on
//! temporary git repositories, with command harnesses and a scripted
//! `mitra` where the real one is not needed. Each test here is seen by a
//! review in evidence.mitra.
//! Each prints the rows it saw (tests/rows).

mod rows;

use mitra_factory::cli;
use mitra_factory::factory::Factory;
use mitra_factory::model::*;
use mitra_factory::tools::{answer, read_tally, run, scratch, Cargo, Harness, Kind, RealGit, RealMachine, RealMitra};
use mitra_factory::world::{self, Build, Coder, Git, Machine, Mitra};
use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use rows::row;

fn sh(dir: &Path, cmd: &str) -> String {
    let o = run(dir, "sh", &["-c", cmd], None, &[]);
    assert!(o.ok, "{cmd}: {}", o.both());
    o.out.trim().to_string()
}

/// An executable script `name` in `dir`.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

const GIT: &str = "git -c user.name=t -c user.email=t@t -c commit.gpgsign=false";

/// A bare repository with one commit (old code, an old model and a
/// README), and that commit's hash.
fn repo() -> (PathBuf, String) {
    let d = scratch("repo");
    let src = d.join("src-repo");
    std::fs::create_dir_all(src.join("src")).unwrap();
    std::fs::write(src.join("src/lib.rs"), "pub fn old() {}\n").unwrap();
    std::fs::write(src.join("Cargo.toml"), "[package]\nname = \"old\"\n").unwrap();
    std::fs::write(src.join("old.mitra"), "subject Old { ensure o: \"o\"; }\n").unwrap();
    std::fs::write(src.join("README.md"), "kept\n").unwrap();
    sh(&src, &format!("git init -q && {GIT} add -A && {GIT} commit -q -m first && git clone -q --bare . ../origin.git"));
    let rev = sh(&src, "git rev-parse HEAD");
    (d.join("origin.git"), rev)
}

fn model(text: &str) -> Model {
    Model { entry: "m.mitra".into(), files: [("m.mitra".to_string(), text.to_string())].into() }
}

fn request(rev: &str, text: &str) -> Request {
    Request { model: model(text), ask: Prompt { text: "ask".into() }, at: Revision { hash: rev.into() }, output: Location { name: "out".into() } }
}

#[test]
fn git_starts_commits_and_branches_in_its_folder() {
    let (origin, rev) = repo();
    let git = RealGit { repository: origin.to_string_lossy().into() };
    let f = Folder { path: scratch("work").join("w"), entry: "m.mitra".into() };
    let q = request(&rev, "subject A { ensure a: \"a\"; }\n");
    let start = git.start(&f, &q);
    row("Git::start", &[&f, &q], &start);
    let start = start.expect("started");
    let p = &f.path;
    assert!(!p.join("src/lib.rs").exists() && !p.join("Cargo.toml").exists() && !p.join("old.mitra").exists(), "a build from scratch");
    assert!(p.join("README.md").exists());
    assert_eq!(std::fs::read_to_string(p.join("m.mitra")).unwrap(), q.model.files["m.mitra"]);
    assert_eq!(sh(p, "git log -1 --format=%s"), "factory: the request");
    let same = git.commit(&f, &start, Role::Intuition, &Log::of("nothing"));
    row("Git::commit", &[&f, &start, &Role::Intuition, &Log::of("nothing")], &same);
    assert_eq!(same.unwrap(), start, "unchanged: no commit");
    std::fs::write(p.join("new.rs"), "fn n() {}\n").unwrap();
    let tip = git.commit(&f, &start, Role::Search, &Log::of("added n"));
    row("Git::commit", &[&f, &start, &Role::Search, &Log::of("added n")], &tip);
    let tip = tip.unwrap();
    assert_ne!(tip, start);
    assert_eq!(sh(p, "git log -1 --format=%s"), "factory: Search: added n");
    let change = git.change(&f, &start, &tip);
    row("Git::change", &[&f, &start, &tip], &change);
    assert!(change.text.contains("+fn n() {}"));
    let b = git.branch(&f, &q.at, &tip, &q.output);
    row("Git::branch", &[&f, &q.at, &tip, &q.output], &b);
    let b = b.expect("pushed");
    assert_eq!(b, Branch { name: "out".into(), from: Revision { hash: rev.clone() }, tip: tip.clone() });
    assert_eq!(sh(&origin, "git rev-parse out"), tip.hash);
    assert_eq!(sh(&origin, &format!("git rev-list --count {rev}..out")), "2", "the request's commit, then one per session that changed something");
    let again = git.start(&f, &q);
    row("Git::start", &[&f, &q], &again);
    assert!(again.is_err(), "a folder not empty is refused");
}

#[test]
fn lost_promises_and_the_models_diff() {
    let old = model("// a comment: ensure nothing;\nsubject A {\n    ensure kept: \"k\";\n    ensure gone: \"g\";\n    fn f(x: integer) -> y: integer { x } where {\n        claim same: y == x;\n    }\n}\n");
    let new = model("subject A {\n    ensure kept:   \"k\";\n    fn f(x: integer) -> y: integer { x } where {\n        claim same: y >= x;\n    }\n}\n");
    let ps = world::lost(&old, &new);
    row("Mitra::lost", &[&old, &new], &ps);
    let lost: Vec<String> = ps.into_iter().map(|p| p.text).collect();
    assert_eq!(lost, ["claim same: y == x;", "ensure gone: \"g\";"]);
    let d = world::diff(&old, &new);
    row("Git::diff", &[&old, &new], &d);
    assert!(d.text.starts_with("--- m.mitra\n+++ m.mitra\n"));
    for l in ["-// a comment: ensure nothing;", "-    ensure gone: \"g\";", "-        claim same: y == x;", "+        claim same: y >= x;"] {
        assert!(d.text.lines().any(|x| x == l), "{l}");
    }
    assert!(!d.text.contains("fn f"), "unchanged lines are not in the diff");
    assert!(world::diff(&old, &old).text.is_empty());

    // The trait's default verbs are these.
    struct G;
    impl Git for G {
        fn start(&self, _: &Folder, _: &Request) -> Result<Revision, Log> { unreachable!() }
        fn commit(&self, _: &Folder, _: &Revision, _: Role, _: &Log) -> Result<Revision, Log> { unreachable!() }
        fn change(&self, _: &Folder, _: &Revision, _: &Revision) -> Diff { unreachable!() }
        fn branch(&self, _: &Folder, _: &Revision, _: &Revision, _: &Location) -> Result<Branch, Log> { unreachable!() }
    }
    assert_eq!(G.diff(&old, &new), d);
}

/// A scripted `mitra`: `check` refuses a model with `bad` in it; `explain`
/// says what it was given, then its summary line.
fn scripted_mitra(dir: &Path) -> PathBuf {
    script(
        dir,
        "mitra",
        "case \"$1\" in\n\
         --version) echo 'mitra 0';;\n\
         check) if grep -q bad \"$2\"; then echo 'error: bad model'; exit 1; fi; echo ok;;\n\
         explain) echo \"args: $*\"; echo \"report: $(cat \"$(echo \"$*\" | sed 's/.*--report \\([^ ]*\\).*/\\1/')\")\"; \
         echo 'unsupported  A::e 0.50'; echo 'explain: 5 propositions, 3 explained, 1 assumed (x), 0 contradicted, 1 unsupported; done';;\n\
         esac\n",
    )
}

#[test]
fn mitra_checks_and_explains_through_its_program() {
    let d = scratch("mitra");
    let program = scripted_mitra(&d).to_string_lossy().into_owned();
    let work = d.join("work");
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::create_dir_all(work.join("tests")).unwrap();
    let m = RealMitra { program, folder: Folder { path: work, entry: "m.mitra".into() } };
    let check = |text: &str| {
        let (q, r) = (model(text), m.check(&model(text)));
        row("Mitra::check", &[&q], &r);
        r
    };
    assert!(check("subject A { ensure e: \"e\"; }").is_ok());
    assert!(check("subject A { ensure bad: \"e\"; }").unwrap_err().text().contains("bad model"));
    assert!(check("// only words\nsubject A { }").unwrap_err().text().contains("promises nothing"));
    let mut with_store = model("subject A { ensure e: \"e\"; }");
    with_store.files.insert("evidence.mitra".into(), "".into());
    let t = Tests { run: 1, failed: 0, said: Log::of("test e ... ok") };
    let y = m.explain(&with_store, &Tree::default(), &t);
    row("Mitra::explain", &[&with_store, &Tree::default(), &t], &y);
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (3, 1, 0, 1));
    assert_eq!(y.said.lines, ["unsupported  A::e 0.50"]);
    let unread = read_tally("nothing here");
    assert!(unread.is_none());
    let none = RealMitra { program: "/nonexistent/mitra".into(), folder: m.folder.clone() };
    let y = none.explain(&with_store, &Tree::default(), &Tests::default());
    row("Mitra::explain", &[&with_store, &Tree::default(), &Tests::default()], &y);
    assert!(y.unsupported > 0 && y.explained == 0, "a model Mitra cannot read explains nothing");
}

/// The real `mitra`, where one is on the path.
fn real_mitra() -> Option<String> {
    let o = run(Path::new("."), "sh", &["-c", "command -v mitra"], None, &[]);
    let p = o.out.trim().to_string();
    (o.ok && !p.is_empty() && run(Path::new("."), &p, &["--version"], None, &[]).ok).then_some(p)
}

#[test]
fn real_mitra_where_there_is_one() {
    let Some(program) = real_mitra() else {
        println!("no mitra on the path: nothing to check");
        return;
    };
    let work = scratch("real-mitra");
    let m = RealMitra { program, folder: Folder { path: work.clone(), entry: "m.mitra".into() } };
    let text = "subject calc {\n    fn double(x: integer) -> y: integer { x + x } where {\n        claim even: y == x + x;\n    }\n    ensure fast: \"doubling is quick\";\n}\n";
    std::fs::write(work.join("m.mitra"), text).unwrap();
    let c = m.check(&model(text));
    row("Mitra::check", &[&model(text)], &c);
    assert!(c.is_ok());
    let y = m.explain(&model(text), &Tree::default(), &Tests::default());
    row("Mitra::explain", &[&model(text), &Tree::default(), &Tests::default()], &y);
    assert!(y.explained + y.assumed + y.contradicted + y.unsupported > 0);
    let mut bad = model("");
    bad.files.insert("m.mitra".into(), "subject x { fn f( }".into());
    let c = m.check(&bad);
    row("Mitra::check", &[&bad], &c);
    assert!(c.is_err());
}

#[test]
fn the_build_runs_cargo_test_itself() {
    let d = scratch("build");
    let f = Folder { path: d.clone(), entry: "m.mitra".into() };
    let b = Cargo { program: "cargo".into(), folder: f };
    let built = |b: &Cargo| {
        let t = b.run(&Tree::default());
        row("Build::run", &[&Tree::default()], &t);
        t
    };
    let t = built(&b);
    assert_eq!((t.run, t.failed), (0, 1), "no Cargo.toml: a failed build");
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(d.join("src/lib.rs"), "#[test]\nfn good() { println!(\"mitra: row seen\"); }\n#[test]\nfn bad() { assert!(false); }\n").unwrap();
    let t = built(&b);
    assert_eq!((t.run, t.failed), (2, 1));
    assert!(t.said.text().contains("mitra: row seen") && t.said.text().contains("---- good stdout ----"), "passing tests' output is kept, for Mitra");
    std::fs::write(d.join("src/lib.rs"), "fn broken( {}\n").unwrap();
    let t = built(&b);
    assert_eq!((t.run, t.failed), (0, 1), "a build that fails is a failed test");
    let m = model("subject A {\n\n  // c\n  ensure e: \"e\";\n}\n");
    let tree = Tree { files: [("src/lib.rs".to_string(), "fn a() {}\n// c\n".to_string()), ("README.md".to_string(), "x\n".to_string())].into() };
    let n = b.size(&m, &tree);
    row("Build::size", &[&m, &tree], &n);
    assert_eq!(n, 4);
}

fn harness(program: &Path) -> Harness {
    Harness { kind: Kind::Command, program: program.to_string_lossy().into(), model: None }
}

#[test]
fn a_command_harness_works_from_its_brief() {
    let d = scratch("harness");
    let work = d.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let h = harness(&script(
        &d,
        "agent",
        "cat > brief.txt\nmkdir -p src\necho 'subject B { ensure b: \"b\"; }' > src/m.mitra\necho 'pub fn b() {}' > src/lib.rs\n\
         echo 'I looked.'\necho 'VERDICT: go on'\necho 'FOCUS: the Judge'\necho 'and its tests'\necho 'SUMMARY: wrote b'\n",
    ));
    let f = Folder { path: work.clone(), entry: "src/m.mitra".into() };
    let x = h.work(&Brief { text: "do b".into() }, &f);
    row("Coder::work", &[&rows::Coder, &Brief::default(), &f], &x);
    let x = x.expect("a session");
    assert_eq!(std::fs::read_to_string(work.join("brief.txt")).unwrap().trim(), "do b", "the brief on its input");
    assert!(!x.done);
    assert_eq!(x.focus.text, "the Judge\nand its tests");
    assert_eq!(x.summary.lines, ["wrote b"]);
    assert_eq!(x.model.entry, "src/m.mitra");
    assert!(x.model.files.contains_key("src/m.mitra") && x.tree.files.contains_key("src/lib.rs") && !x.tree.files.contains_key("src/m.mitra"));
    assert_eq!(x.spent.tokens, 0);
    assert!(answer("**VERDICT: done**\nSUMMARY: all good").0);
    assert_eq!(answer("no tags\nlast line").2.lines, ["last line"]);
    let broken = harness(&script(&d, "broken", "echo 'out of credit' >&2\nexit 3\n"));
    let e = broken.work(&Brief::default(), &f);
    row("Coder::work", &[&rows::Coder, &Brief::default(), &f], &e);
    let e = e.expect_err("a fault");
    assert!(e.said.text().contains("out of credit"));
}

#[test]
fn the_harnesses_run_bare() {
    let d = scratch("bare");
    let fake = script(
        &d,
        "fake-claude",
        "echo \"$*\" > args.txt\nenv > env.txt\ncat > /dev/null\n\
         printf '%s\\n' '{\"result\": \"VERDICT: done\\nSUMMARY: bare\", \"usage\": {\"input_tokens\": 5, \"output_tokens\": 7, \"cache_creation_input_tokens\": 1}}'\n",
    );
    let h = Harness { kind: Kind::Claude, program: fake.to_string_lossy().into(), model: Some("m1".into()) };
    let f = Folder { path: d.clone(), entry: "m.mitra".into() };
    let x = h.work(&Brief { text: "b".into() }, &f);
    row("Coder::work", &[&rows::Coder, &Brief::default(), &f], &x);
    let x = x.expect("a session");
    let args = std::fs::read_to_string(d.join("args.txt")).unwrap();
    let env = std::fs::read_to_string(d.join("env.txt")).unwrap();
    for a in ["-p", "--setting-sources project", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--model m1"] {
        assert!(args.contains(a), "{a}");
    }
    assert!(env.contains("CLAUDE_CODE_DISABLE_AUTO_MEMORY=1"));
    assert!(x.done && x.summary.lines == ["bare"] && x.spent.tokens == 13);
    let o = Harness { kind: Kind::Opencode, program: "opencode".into(), model: None };
    let (p, args, envs) = o.command_line();
    assert_eq!((p.as_str(), args), ("opencode", vec!["run".to_string()]));
    assert!(envs.contains(&("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into())));
    let (_, args, envs) = harness(&fake).command_line();
    assert!(args.is_empty() && envs.is_empty(), "a command is run as it is");
}

/// A harness that runs any shell command its brief gives in backquotes.
fn obliging(d: &Path) -> PathBuf {
    script(d, "obliging", "cmd=$(sed -n 's/.*`\\(echo [^`]*\\)`.*/\\1/p' | head -1)\nsh -c \"$cmd\"\necho 'SUMMARY: done'\n")
}

/// A probe of `m` with `cs`, its row printed.
fn probe(m: &RealMachine, f: &Folder, cs: &[&dyn Coder]) -> Result<Folder, Log> {
    let r = m.probe(f, cs);
    row("Machine::probe", &[f, &vec![rows::Coder; cs.len()]], &r);
    r
}

fn machine(mitra: &str, awake: Option<Vec<String>>) -> RealMachine {
    RealMachine { cargo: "cargo".into(), mitra: mitra.into(), awake, held: RefCell::new(None) }
}

#[test]
fn the_machine_is_probed_before_any_session() {
    let d = scratch("machine");
    let mitra = scripted_mitra(&d).to_string_lossy().into_owned();
    let f = Folder { path: d.join("work"), entry: "m.mitra".into() };
    let good = harness(&obliging(&d));
    let lazy = harness(&script(&d, "lazy", "cat > /dev/null\necho 'SUMMARY: did nothing'\n"));
    assert_eq!(probe(&machine(&mitra, None), &f, &[&good, &good]).expect("ready"), f);
    let e = probe(&machine(&mitra, None), &f, &[&good, &lazy]).expect_err("harness 2 runs no shell");
    assert!(e.text().contains("harness 2"), "{}", e.text());
    let e = probe(&machine("/nonexistent/mitra", None), &f, &[&good]).expect_err("no mitra");
    assert!(e.text().contains("mitra"));
    let e = probe(&RealMachine::new("/nonexistent/cargo", &mitra), &f, &[]).expect_err("no build");
    assert!(e.text().contains("build"));

    // A factory whose machine is not ready runs no session.
    let mut s = cli::read_settings(&settings_text(&d, "/nonexistent/mitra", &good.program, &d.join("w"))).unwrap();
    s.budget.cycles = 1;
    let factory = cli::factory(&s, "m.mitra");
    let factory = Factory { mitra: Box::new(Agreeing), ..factory };
    let q = Request { model: model("subject A { ensure a: \"a\"; }"), ..Request::default() };
    let r = factory.run(&q);
    row("Factory::run", &[&factory, &q], &r);
    let r = r.expect_err("no run");
    assert_eq!(r.stop, Stop::Failed(Failure::Environment));
    assert!(!d.join("w").exists(), "nothing cloned");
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

#[test]
fn the_machine_is_kept_awake_until_the_run_ends() {
    let d = scratch("awake");
    let mitra = scripted_mitra(&d).to_string_lossy().into_owned();
    let f = Folder { path: d.join("work"), entry: "m.mitra".into() };
    let m = machine(&mitra, Some(vec!["sleep".into(), "300".into()]));
    assert!(!m.awake_now());
    probe(&m, &f, &[]).expect("ready");
    assert!(m.awake_now(), "kept awake from the probe on");
    probe(&m, &f, &[]).expect("ready");
    m.release();
    assert!(!m.awake_now(), "the run ended: it may sleep");
    let unready = machine("/nonexistent/mitra", Some(vec!["sleep".into(), "300".into()]));
    assert!(probe(&unready, &f, &[]).is_err());
    assert!(!unready.awake_now(), "not kept awake when not ready");
}

/// Settings as factory.example.toml shows, every role a command.
fn settings_text(d: &Path, mitra: &str, program: &str, folder: &Path) -> String {
    let origin = d.join("origin.git");
    format!(
        "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{mitra}\"\n[budget]\ncycles = 2\ntokens = 1000\nseconds = 600\nstall = 2\n\
         [intuition]\nharness = \"command\"\nprogram = \"{program}\"\nprompt = \"You are I.\"\n\
         [search]\nharness = \"command\"\nprogram = \"{program}\"\nprompt = \"You are S.\"\n\
         [compress]\nharness = \"command\"\nprogram = \"{program}\"\nprompt = \"You are C.\"\n",
        origin.display(),
        folder.display()
    )
}

#[test]
fn the_program_reads_its_command_line_and_settings() {
    let args: Vec<String> = "--settings s.toml --model m --entry src/m.mitra --at abc --output out --ask hello --report r.json"
        .split(' ')
        .map(String::from)
        .collect();
    let a = cli::parse_args(&args).expect("read");
    assert_eq!(
        a,
        cli::Args {
            settings: "s.toml".into(),
            model: "m".into(),
            entry: "src/m.mitra".into(),
            at: "abc".into(),
            output: "out".into(),
            ask: "hello".into(),
            report: Some("r.json".into())
        }
    );
    let d = scratch("cli");
    std::fs::write(d.join("ask.txt"), "from a file\n").unwrap();
    let mut with_file = args[..10].to_vec();
    with_file.extend(["--ask-file".to_string(), d.join("ask.txt").to_string_lossy().into()]);
    assert_eq!(cli::parse_args(&with_file).unwrap().ask, "from a file\n");
    assert!(cli::parse_args(&args[..8]).unwrap_err().contains("--output is missing"));
    assert!(cli::parse_args(&["--nope".into(), "x".into()]).unwrap_err().contains("is no option"));
    assert!(cli::parse_args(&["--settings".into()]).unwrap_err().contains("needs a value"));
    assert_eq!(cli::main_with(&["--settings".into()]), 2);

    let example = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml")).unwrap();
    let s = cli::read_settings(&example).expect("the example reads");
    let f = cli::factory(&s, "m.mitra");
    for k in [Role::Intuition, Role::Search, Role::Compress] {
        row("Factory::agent", &[&f, &k], f.agent(k));
    }
    assert_eq!(f.budget, s.budget);
    assert_eq!(f.agent(Role::Search).prompt.text, s.search.prompt);
    assert_eq!(s.budget, Budget { cycles: 8, tokens: 2_000_000, seconds: 5400, stall: 2 });
    assert_eq!((s.intuition.harness.clone(), s.intuition.program.as_str(), s.intuition.model.clone()), (Kind::Claude, "claude", None));
    assert!(s.search.prompt.starts_with("You are the Search"));
    let s = cli::read_settings(&settings_text(&d, "mitra", "/bin/agent", &d.join("w"))).unwrap();
    assert_eq!((s.compress.harness.clone(), s.compress.program.as_str()), (Kind::Command, "/bin/agent"));
    assert!(cli::read_settings(&settings_text(&d, "mitra", "/bin/agent", &d.join("w")).replace("\"command\"", "\"vim\"")).unwrap_err().contains("none of"));
    assert!(cli::read_settings("folder = \"x\"").unwrap_err().contains("repository"));
}

/// The report the program wrote, back from its JSON (the opaque parts
/// left empty).
fn read_report(r: &serde_json::Value) -> Report {
    let n = |v: &serde_json::Value| v.as_i64().unwrap();
    let stop = match r["stop"].as_str().unwrap() {
        "Done" => Stop::Done,
        "OutOfBudget" => Stop::OutOfBudget,
        "Stalled" => Stop::Stalled,
        s => panic!("not a stop this test makes: {s}"),
    };
    Report {
        stop,
        cycles: n(&r["cycles"]),
        spent: Spent { tokens: n(&r["spent"]["tokens"]), seconds: n(&r["spent"]["seconds"]) },
        tests: Tests { run: n(&r["tests"]["run"]), failed: n(&r["tests"]["failed"]), said: Log::default() },
        tally: Tally {
            explained: n(&r["tally"]["explained"]),
            assumed: n(&r["tally"]["assumed"]),
            contradicted: n(&r["tally"]["contradicted"]),
            unsupported: n(&r["tally"]["unsupported"]),
            said: Log::default(),
        },
        input: Model::default(),
        output: Model::default(),
        change: Diff::default(),
        lost: r["lost"].as_array().unwrap().iter().map(|p| Promise { text: p.as_str().unwrap().into() }).collect(),
        log: Log::default(),
    }
}

#[test]
fn the_program_runs_a_request_end_to_end() {
    let (origin, rev) = repo();
    let d = origin.parent().unwrap().to_path_buf();
    let mitra = scripted_mitra(&d);
    let agent = script(
        &d,
        "agent",
        &format!(
            "brief=$(cat)\nn=$(ls {log}/brief-* 2>/dev/null | wc -l)\nprintf '%s' \"$brief\" > {log}/brief-$n\n\
             case \"$brief\" in\n\
             *'echo ok > probe.txt'*) echo ok > probe.txt; echo 'SUMMARY: probed';;\n\
             *'# Your role: Intuition'*) if [ -f Cargo.toml ]; then echo 'VERDICT: done'; else echo 'VERDICT: go on'; fi; echo 'FOCUS: write the crate'; echo 'SUMMARY: looked';;\n\
             *'# Your role: Search'*) mkdir -p src; printf '[package]\\nname = \"e\"\\nversion = \"0.1.0\"\\nedition = \"2021\"\\n' > Cargo.toml; printf '#[test]\\nfn e() {{}}\\n' > src/lib.rs; echo 'SUMMARY: wrote the crate';;\n\
             *) echo 'SUMMARY: nothing to simplify';;\n\
             esac\n",
            log = d.display()
        ),
    );
    // The scripted mitra leaves one item unsupported: done is never held.
    let settings = d.join("settings.toml");
    let folder = d.join("work");
    std::fs::write(&settings, settings_text(&d, &mitra.to_string_lossy(), &agent.to_string_lossy(), &folder)).unwrap();
    let model_dir = d.join("model");
    std::fs::create_dir_all(&model_dir).unwrap();
    std::fs::write(model_dir.join("m.mitra"), "subject A { ensure e: \"e\"; }\n").unwrap();
    let report = d.join("report.json");
    let args: Vec<String> = [
        "--settings",
        &settings.to_string_lossy(),
        "--model",
        &model_dir.to_string_lossy(),
        "--entry",
        "m.mitra",
        "--at",
        &rev,
        "--output",
        "built",
        "--ask",
        "in Rust",
        "--report",
        &report.to_string_lossy(),
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(cli::main_with(&args), 0, "a branch delivered");
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let factory = cli::factory(&cli::read_settings(&std::fs::read_to_string(&settings).unwrap()).unwrap(), "m.mitra");
    let q = Request { model: cli::read_model(&model_dir, "m.mitra"), ask: Prompt { text: "in Rust".into() }, at: Revision { hash: rev.clone() }, output: Location { name: "built".into() } };
    row("Factory::run", &[&factory, &q], &Ok::<_, Report>(Delivery { branch: Branch::default(), report: read_report(&r) }));
    assert_eq!(r["branch"]["name"], "built");
    assert_eq!(r["branch"]["from"], rev.as_str());
    assert_eq!(r["stop"], "OutOfBudget");
    assert_eq!(r["cycles"], 2);
    assert_eq!(r["tests"]["run"], 1);
    assert_eq!(r["tests"]["failed"], 0);
    assert_eq!(r["tally"]["unsupported"], 1);
    assert_eq!(r["lost"].as_array().unwrap().len(), 0);
    assert_eq!(r["change"], "");
    let log: Vec<&str> = r["log"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(log.len(), 6);
    assert!(log[0].starts_with("cycle 1 Intuition: 0 tokens, ") && log[1].starts_with("cycle 1 Search:") && log[5].starts_with("cycle 2 Compress:"));
    assert_eq!(sh(&origin, "git log --format=%s built"), format!("factory: Search: wrote the crate\nfactory: the request\nfirst"));
    assert_eq!(r["branch"]["tip"].as_str().unwrap(), sh(&origin, "git rev-parse built"));

    // What each session was told, in order (the probe's three first).
    let told: Vec<String> = (3..9).map(|i| std::fs::read_to_string(d.join(format!("brief-{i}"))).unwrap()).collect();
    assert!(told[0].contains("# Your role: Intuition") && told[0].contains("in Rust") && told[0].contains("You are I.") && told[0].contains("there is no Cargo.toml"));
    assert!(told[1].contains("# Your role: Search") && told[1].contains("## Your focus\nwrite the crate") && told[1].contains("You are S."));
    assert!(told[2].contains("# Your role: Compress") && told[2].contains("+fn e() {}"));
    assert!(told[3].contains("### The last cycle's log") && told[3].contains("unsupported  A::e"));
}
