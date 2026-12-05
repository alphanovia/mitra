//! The real tools, on temporary git repositories, with `command` harnesses
//! and a stand-in `mitra` written as shell scripts.

use mitra_factory::tools::*;
use mitra_factory::*;
use std::fs;
use std::path::{Path, PathBuf};

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn script(p: &Path, body: &str) -> PathBuf {
    write(p, &format!("#!/bin/sh\n{body}\n"));
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    p.to_path_buf()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let r = sh(dir, "git", args, None);
    assert!(r.ok, "git {args:?}: {}", r.said());
    r.out.trim().to_string()
}

const MODEL: &str = "subject S {\n    fn f(x: integer) -> y: integer { x }\n    ensure kept: \"f keeps x\";\n    ensure gone: \"something the next model drops\";\n}\n";

/// A bare repository whose one commit holds an old build and an old
/// model; a requested model beside it; and where the work folder goes.
struct World {
    dir: PathBuf,
    repo: PathBuf,
    at: String,
    model: PathBuf,
    folder: Folder,
}

fn world() -> World {
    let dir = scratch("test");
    let seed = dir.join("seed");
    write(&seed.join("README.md"), "seed\n");
    write(&seed.join("Cargo.toml"), "[package]\nname = \"old\"\n");
    write(&seed.join("src/old.rs"), "fn old() {}\n");
    write(&seed.join("src/old.mitra"), "subject Old { ensure old: \"old\"; }\n");
    git(&seed, &["init", "-q", "-b", "main"]);
    git(&seed, &["-c", "user.name=t", "-c", "user.email=t@t", "add", "-A"]);
    git(&seed, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "seed"]);
    let at = git(&seed, &["rev-parse", "HEAD"]);
    let repo = dir.join("repo.git");
    git(&dir, &["clone", "-q", "--bare", seed.to_str().unwrap(), repo.to_str().unwrap()]);
    let model = dir.join("model");
    write(&model.join("mitra.toml"), "");
    write(&model.join("src/m.mitra"), MODEL);
    write(&model.join("evidence.mitra"), "// reviews\n");
    let folder = Folder { path: dir.join("work"), entry: "src/m.mitra".into() };
    World { dir, repo, at, model, folder }
}

fn request(w: &World, output: &str) -> Request {
    Request {
        model: Model(w.model.join("src/m.mitra").display().to_string()),
        ask: Prompt::new("in Rust"),
        at: Revision(w.at.clone()),
        output: Location::new(output),
    }
}

/// A stand-in `mitra`: `check` passes, `explain` tells the counts it is given.
fn fake_mitra(dir: &Path, explained: u64, unsupported: u64) -> PathBuf {
    script(
        &dir.join("mitra"),
        &format!("case \"$1\" in check) echo 'check: well formed';; explain) echo 'explain: 9 propositions, {explained} explained, 0 assumed (0 waiting on a review), 0 contradicted, {unsupported} unsupported; 0 findings';; esac"),
    )
}

// mitra: supports Git::writes
#[test]
fn git_starts_commits_and_branches_in_its_folder() {
    let w = world();
    let g = ProcGit { repository: w.repo.clone() };
    let q = request(&w, "out");
    let tip = g.start(&w.folder, &q).expect("started");
    let p = &w.folder.path;
    let has = |f: &str| p.join(f).exists();
    println!("mitra: row Git::start (seed with an old build and model) -> README {}, old.rs {}, Cargo.toml {}, old.mitra {}, m.mitra {}, evidence {}",
        has("README.md"), has("src/old.rs"), has("Cargo.toml"), has("src/old.mitra"), has("src/m.mitra"), has("evidence.mitra"));
    assert!(has("README.md") && has("src/m.mitra") && has("mitra.toml") && has("evidence.mitra"));
    assert!(!has("src/old.rs") && !has("Cargo.toml") && !has("src/old.mitra"));
    assert_eq!(git(p, &["log", "-1", "--format=%s"]), "factory: the request");
    assert_eq!(git(p, &["rev-parse", "HEAD~1"]), w.at);

    // Started again on a folder that holds something: refused.
    assert!(g.start(&w.folder, &q).is_err());

    let same = g.commit(&w.folder, &tip, Role::Search, &Log::new("nothing")).unwrap();
    println!("mitra: row Git::commit (unchanged) -> same tip {}", same == tip);
    assert_eq!(same, tip);

    // The build's output is never committed.
    write(&p.join("target/debug/x"), "binary");
    write(&p.join("src/lib.rs"), "pub fn f() {}\n");
    let next = g.commit(&w.folder, &tip, Role::Search, &Log::new("a lib")).unwrap();
    println!("mitra: row Git::commit (a file added) -> new tip {}", next != tip);
    assert_ne!(next, tip);
    assert_eq!(git(p, &["log", "-1", "--format=%s"]), "factory: search: a lib");
    assert_eq!(git(p, &["show", "--name-only", "--format=", "HEAD"]), "src/lib.rs");
    assert!(g.change(&w.folder, &tip, &next).0.contains("+pub fn f() {}"));

    let b = g.branch(&w.folder, &q.at, &next, &q.output).expect("branched");
    println!("mitra: row Git::branch (out) -> {} at {}", b.name, b.tip.0);
    assert_eq!(git(&w.repo, &["rev-parse", "out"]), next.0);
    assert_eq!(git(&w.repo, &["rev-list", "--count", &format!("{}..out", w.at)]), "2");
    // Only the output branch is written in the repository.
    assert_eq!(git(&w.repo, &["for-each-ref", "--format=%(refname)"]), "refs/heads/main\nrefs/heads/out");

    // A tip that does not come from the request's revision: no branch.
    assert!(g.branch(&w.folder, &next, &tip, &Location::new("back")).is_err());
    let _ = fs::remove_dir_all(&w.dir);
}

// mitra: supports Mitra::compares
// mitra: supports Git::diffs
#[test]
fn lost_promises_and_the_models_diff() {
    let w = world();
    let new = w.dir.join("new");
    write(&new.join("mitra.toml"), "");
    write(&new.join("src/m.mitra"), &MODEL.replace("    ensure gone: \"something the next model drops\";\n", "").replace("f keeps x", "f keeps  x"));
    write(&new.join("src/extra.mitra"), "subject T { ensure more: \"more\"; }\n");
    let old_m = request(&w, "out").model;
    let new_m = Model(new.join("src/m.mitra").display().to_string());
    let lost = ProcMitra { program: "mitra".into() }.lost(&old_m, &new_m);
    println!("mitra: row Mitra::lost (gone dropped, kept respaced) -> {lost:?}");
    assert_eq!(lost, vec![Promise::new("S: ensure gone: \"something the next model drops\";")]);
    assert_eq!(promises(&new_m).len(), 2);

    let d = ProcGit { repository: w.repo.clone() }.diff(&old_m, &new_m);
    println!("mitra: row Git::diff (old, new) -> {} lines", d.0.lines().count());
    assert!(d.0.contains("-    ensure gone"));
    assert!(d.0.contains("+subject T"));
    let _ = fs::remove_dir_all(&w.dir);
}

// mitra: supports Mitra::judges
#[test]
fn mitra_checks_and_explains_through_its_program() {
    let w = world();
    let m = request(&w, "out").model;
    let mitra = ProcMitra { program: fake_mitra(&w.dir, 7, 2) };
    assert_eq!(mitra.check(&m), Ok(m.clone()));

    write(&w.dir.join("empty/mitra.toml"), "");
    write(&w.dir.join("empty/src/e.mitra"), "// only words\nsubject E { fn f() -> x: integer; }\n");
    let empty = Model(w.dir.join("empty/src/e.mitra").display().to_string());
    let refused = mitra.check(&empty);
    println!("mitra: row Mitra::check (a model that promises nothing) -> {refused:?}");
    assert!(refused.is_err());

    let refusing = ProcMitra { program: script(&w.dir.join("no"), "echo 'error: bad model'; exit 1") };
    assert!(refusing.check(&m).unwrap_err().0.contains("bad model"));

    let y = mitra.explain(&m, &Tree::default(), &Tests::default());
    println!("mitra: row Mitra::explain (7 explained, 2 unsupported) -> {} {} {} {}", y.explained, y.assumed, y.contradicted, y.unsupported);
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (7, 0, 0, 2));

    let y = refusing.explain(&m, &Tree::default(), &Tests::default());
    println!("mitra: row Mitra::explain (unreadable) -> {} unsupported", y.unsupported);
    assert!(y.unsupported > 0 && !judge::holds(&Tests { run: 1, failed: 0, said: Log::default() }, &y));
    let _ = fs::remove_dir_all(&w.dir);
}

/// The real `mitra`: where `MITRA` names it, else on the `PATH`, else
/// beside the `mitra-factory` that runs these tests (its process or an
/// ancestor's). None found is a failure: the machine needs one.
fn real_mitra() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("MITRA") {
        return Some(p.into());
    }
    let on_path = std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join("mitra")).find(|m| m.is_file()));
    if on_path.is_some() {
        return on_path;
    }
    let mut pid = std::process::id().to_string();
    for _ in 0..16 {
        if let Ok(exe) = fs::read_link(format!("/proc/{pid}/exe")) {
            let beside = exe.with_file_name("mitra");
            if exe.file_name().is_some_and(|n| n == "mitra-factory") && beside.is_file() {
                return Some(beside);
            }
        }
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // pid (comm) state ppid ...: the comm may hold spaces.
        pid = stat.rsplit(')').next()?.split_whitespace().nth(1)?.to_string();
        if pid == "0" {
            break;
        }
    }
    None
}

/// The real `mitra` reads the counts back.
// mitra: supports Mitra::judges
#[test]
fn real_mitra_where_there_is_one() {
    let program = real_mitra().expect("a real mitra: set MITRA, put it on the PATH, or run under mitra-factory");
    println!("real mitra: {}", program.display());
    let w = world();
    let m = request(&w, "out").model;
    let mitra = ProcMitra { program: program.into() };
    assert!(mitra.check(&m).is_ok());
    let y = mitra.explain(&m, &Tree::default(), &Tests::default());
    println!("mitra: row Mitra::explain (real, no code) -> {y:?}");
    assert!(y.explained + y.assumed + y.contradicted + y.unsupported > 0);
    let _ = fs::remove_dir_all(&w.dir);
}

fn krate(dir: &Path, tests: &str) {
    write(&dir.join("Cargo.toml"), "[package]\nname = \"k\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    write(&dir.join("src/lib.rs"), "// a lib\n\npub fn one() -> u8 { 1 }\n");
    write(&dir.join("tests/t.rs"), tests);
}

// mitra: supports Build::tested
#[test]
fn the_build_runs_cargo_test_itself() {
    let dir = scratch("build");
    krate(&dir, "#[test]\nfn a() { assert_eq!(k::one(), 1); }\n#[test]\nfn b() { assert_eq!(k::one(), 2); }\n");
    let t = ProcBuild.run(&Tree(dir.display().to_string()));
    println!("mitra: row Build::run (one passes, one fails) -> {} run, {} failed", t.run, t.failed);
    assert_eq!((t.run, t.failed), (2, 1));
    assert!(t.said.0.contains("test result:"));

    write(&dir.join("src/lib.rs"), "pub fn one() -> u8 { not rust }\n");
    let t = ProcBuild.run(&Tree(dir.display().to_string()));
    println!("mitra: row Build::run (does not build) -> {} run, {} failed", t.run, t.failed);
    assert!(t.failed > 0);

    let t = ProcBuild.run(&Tree::default());
    println!("mitra: row Build::run (no code) -> {} run, {} failed", t.run, t.failed);
    assert!(!judge::holds(&t, &Tally::default()));

    write(&dir.join("src/lib.rs"), "// a lib\n\npub fn one() -> u8 { 1 }\n");
    write(&dir.join("m/mitra.toml"), "");
    write(&dir.join("m/a.mitra"), "// words\n\nsubject A {\n}\n");
    let n = ProcBuild.size(&Model(dir.join("m/a.mitra").display().to_string()), &Tree(dir.display().to_string()));
    println!("mitra: row Build::size (1 + 4 code lines, 2 model lines) -> {n}");
    assert_eq!(n, 1 + 4 + 2);
    let _ = fs::remove_dir_all(&dir);
}

// mitra: supports Coder::works
#[test]
fn a_command_harness_works_from_its_brief() {
    let dir = scratch("coder");
    let folder = Folder { path: dir.join("work"), entry: "src/m.mitra".into() };
    fs::create_dir_all(&folder.path).unwrap();
    let prog = script(
        &dir.join("agent"),
        "brief=$(cat); echo \"$brief\" > made.txt; echo 'I worked.'; echo 'VERDICT: done'; echo 'FOCUS: the parser'; echo 'and its tests'; echo 'SUMMARY: wrote made.txt'",
    );
    let c = ProcCoder { harness: Harness::Command(prog), model: None };
    let x = c.work(&Brief::new("make it"), &folder).expect("a session");
    println!("mitra: row Coder::work (command) -> done {}, focus {:?}, summary {:?}, {:?}", x.done, x.focus.0, x.summary.0, x.spent);
    assert_eq!(fs::read_to_string(folder.path.join("made.txt")).unwrap(), "make it\n");
    assert!(x.done);
    assert_eq!(x.focus.0, "the parser\nand its tests");
    assert_eq!(x.summary.0, "wrote made.txt");
    assert_eq!(x.spent.tokens, 0);
    assert_eq!(x.model, folder.model());
    assert_eq!(x.tree.0, folder.path.display().to_string());

    let (done, _, summary) = answer("VERDICT: go on\nFOCUS: x\nlast words");
    assert!(!done && summary.0 == "last words");

    let failing = ProcCoder { harness: Harness::Command(script(&dir.join("bad"), "echo lost >&2; exit 3")), model: None };
    let e = failing.work(&Brief::new("make it"), &folder).unwrap_err();
    println!("mitra: row Coder::work (exits 3) -> fault {:?}", e.said.0);
    assert!(e.said.0.contains("lost"));
    let _ = fs::remove_dir_all(&dir);
}

/// A harness that, as any agent asked, runs the probe's shell command.
const OBEYS: &str = "brief=$(cat); case \"$brief\" in *'echo probed > probe.txt'*) echo probed > probe.txt; echo 'SUMMARY: probed'; exit 0;; esac";

// mitra: supports Machine::ready
#[test]
fn the_machine_is_probed_before_any_session() {
    let dir = scratch("machine");
    let mitra = fake_mitra(&dir, 1, 0);
    let folder = Folder { path: dir.join("work"), entry: "src/m.mitra".into() };
    let obeys = ProcCoder { harness: Harness::Command(script(&dir.join("obeys"), OBEYS)), model: None };
    let idle = ProcCoder { harness: Harness::Command(script(&dir.join("idle"), "cat > /dev/null; echo 'SUMMARY: nothing'")), model: None };

    let m = ProcMachine::new(mitra.clone());
    let r = m.probe(&folder, &[&obeys, &obeys, &obeys]);
    println!("mitra: row Machine::probe (all there) -> {:?}", r.as_ref().map(|_| "ready"));
    assert_eq!(r, Ok(folder.clone()));

    let r = ProcMachine::new(mitra.clone()).probe(&folder, &[&obeys, &idle, &obeys]);
    println!("mitra: row Machine::probe (a harness runs no shell) -> {r:?}");
    assert!(r.unwrap_err().0.contains("harness 1"));

    let r = ProcMachine::new(dir.join("no-mitra")).probe(&folder, &[&obeys]);
    println!("mitra: row Machine::probe (no mitra) -> {r:?}");
    assert!(r.is_err());
    // The probe leaves the work folder untouched.
    assert!(!folder.path.exists());
    let _ = fs::remove_dir_all(&dir);
}

/// Each harness runs bare: Claude Code with the project's settings only,
/// no MCP server, no session kept; opencode with an empty config folder
/// and none of its config variables.
// mitra: supports Machine::ready
#[test]
fn the_harnesses_run_bare() {
    let b = Brief("the brief".into());
    let bare = Path::new("/tmp/empty");
    let claude = ProcCoder { harness: Harness::Claude, model: Some("m1".into()) }.call(&b, bare);
    println!("harness claude: {} {}", claude.program, claude.args.join(" "));
    assert_eq!(claude.program, "claude");
    assert_eq!(
        claude.args.join(" "),
        "-p --output-format json --dangerously-skip-permissions --setting-sources project --strict-mcp-config --no-session-persistence --model m1"
    );
    assert_eq!(claude.input.as_deref(), Some("the brief"));

    let opencode = ProcCoder { harness: Harness::Opencode, model: Some("p/m2".into()) }.call(&b, bare);
    println!("harness opencode: {:?} {} {}", opencode.env, opencode.program, opencode.args.join(" "));
    assert_eq!(opencode.program, "opencode");
    assert_eq!(opencode.args, argv(&["run", "-m", "p/m2", "the brief"]));
    assert!(opencode.env.contains(&("XDG_CONFIG_HOME".into(), Some("/tmp/empty".into()))));
    for k in OPENCODE_OWN {
        assert!(opencode.env.contains(&(k.into(), None)));
    }

    // The bare environment is the one the harness sees.
    let dir = scratch("bare");
    let shows = script(&dir.join("shows"), "echo \"$XDG_CONFIG_HOME|${OPENCODE_CONFIG:-unset}\"");
    let call = Call { program: shows.display().to_string(), ..opencode };
    std::env::set_var("OPENCODE_CONFIG", "/home/someone/opencode.json");
    let r = call.run(&dir);
    std::env::remove_var("OPENCODE_CONFIG");
    println!("harness opencode sees: {}", r.out.trim());
    assert_eq!(r.out.trim(), "/tmp/empty|unset");
    let _ = fs::remove_dir_all(&dir);
}

/// Once probed, the machine is kept awake (the first keeper that starts:
/// systemd-inhibit, else caffeinate) until the run ends.
// mitra: supports Machine::ready
#[test]
fn the_machine_is_kept_awake_until_the_run_ends() {
    let lines: Vec<String> = keep_awake().iter().map(|l| l.join(" ")).collect();
    println!("keep awake: {lines:?}");
    assert_eq!(lines, ["systemd-inhibit --what=idle:sleep --who=mitra-factory --why=a run sleep infinity", "caffeinate -i"]);

    let dir = scratch("awake");
    let mitra = fake_mitra(&dir, 1, 0);
    let folder = Folder { path: dir.join("work"), entry: "src/m.mitra".into() };
    let obeys = ProcCoder { harness: Harness::Command(script(&dir.join("obeys"), OBEYS)), model: None };
    let mut m = ProcMachine::new(mitra);
    m.keep = vec![argv(&["/no/such/keeper"]), argv(&["sleep", "600"])];
    assert_eq!(m.awake(), None);
    assert!(m.probe(&folder, &[&obeys]).is_ok());
    let pid = m.awake().expect("a keeper");
    let alive = |pid: u32| Path::new(&format!("/proc/{pid}")).exists();
    println!("keeper while the run lasts: pid {pid}, alive {}", alive(pid));
    assert!(alive(pid));
    drop(m);
    println!("keeper once the run ended: alive {}", alive(pid));
    assert!(!alive(pid));
    let _ = fs::remove_dir_all(&dir);
}

// ---- The program.

fn argv(s: &[&str]) -> Vec<String> {
    s.iter().map(|x| x.to_string()).collect()
}

// mitra: supports Factory::usage
#[test]
fn the_program_reads_its_command_line_and_settings() {
    let a = cli::args(&argv(&["--settings", "s.toml", "--model", "m", "--entry", "src/f.mitra", "--at", "abc", "--output", "out", "--ask", "in Rust", "--report", "r.json"])).unwrap();
    println!("mitra: row Factory::usage (all options) -> {a:?}");
    assert_eq!(a.ask, "in Rust");
    assert_eq!(a.report, Some(PathBuf::from("r.json")));
    assert_eq!(cli::request(&a).model, Model::new("m/src/f.mitra"));
    for bad in [
        vec!["--settings", "s.toml"],
        vec!["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--ask", "x", "--ask-file", "f"],
        vec!["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--colour", "red"],
        vec!["--settings"],
    ] {
        let e = cli::args(&argv(&bad));
        println!("mitra: row Factory::usage ({bad:?}) -> refused {}", e.is_err());
        assert!(e.unwrap_err().contains("usage: mitra-factory"));
    }
    assert_eq!(cli::main(&argv(&["--settings"])), 2);

    let example = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/factory.example.toml")).unwrap();
    let s = cli::settings(&example).expect("the example reads");
    println!("mitra: row Factory::usage (factory.example.toml) -> {:?}, {:?}", s.budget, s.intuition.coder);
    assert_eq!(s.budget, Budget { cycles: 8, tokens: 2_000_000, seconds: 5400, stall: 2 });
    assert_eq!(s.search.coder.harness, Harness::Claude);
    assert!(s.compress.prompt.contains("Compress"));
    let opencode = example.replacen("harness = \"claude\"", "harness = \"opencode\"\nmodel = \"m1\"", 1);
    let s = cli::settings(&opencode).unwrap();
    assert_eq!((s.intuition.coder.harness, s.intuition.coder.model.as_deref()), (Harness::Opencode, Some("m1")));
    assert!(cli::settings(&example.replacen("harness = \"claude\"", "harness = \"command\"", 1)).is_err());
    assert!(cli::settings(&example.replace("harness = \"claude\"", "harness = \"vim\"")).is_err());
    assert!(cli::settings(&example.replace("[budget]", "[budgets]")).is_err());
}

// mitra: supports Factory::usage
// mitra: supports Briefing::told
#[test]
fn the_program_runs_a_request_end_to_end() {
    let w = world();
    let briefs = w.dir.join("briefs");
    fs::create_dir_all(&briefs).unwrap();
    let mitra = fake_mitra(&w.dir, 5, 0);
    let b = briefs.display();
    let intuition = script(
        &w.dir.join("intuition"),
        &format!("{OBEYS}\necho \"$brief\" > {b}/intuition.txt\nif [ -f Cargo.toml ]; then echo 'VERDICT: done'; else echo 'VERDICT: go on'; fi\necho 'FOCUS: write the crate'\necho 'SUMMARY: looked'"),
    );
    let search = script(
        &w.dir.join("search"),
        &format!(
            "{OBEYS}\necho \"$brief\" > {b}/search.txt\nmkdir -p src tests\nprintf '[package]\\nname = \"k\"\\nversion = \"0.1.0\"\\nedition = \"2021\"\\n' > Cargo.toml\necho 'pub fn f() -> u8 {{ 1 }}' > src/lib.rs\necho '#[test] fn t() {{ assert_eq!(k::f(), 1); }}' > tests/t.rs\necho 'SUMMARY: the crate'"
        ),
    );
    let compress = script(&w.dir.join("compress"), &format!("{OBEYS}\necho \"$brief\" > {b}/compress.txt\necho 'SUMMARY: nothing to cut'"));
    let settings = w.dir.join("settings.toml");
    let role = |name: &str, p: &Path| format!("[{name}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are the {name}.\"\n", p.display());
    write(
        &settings,
        &format!(
            "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{}\"\n[budget]\ncycles = 4\ntokens = 1000\nseconds = 600\nstall = 2\n{}{}{}",
            w.repo.display(), w.folder.path.display(), mitra.display(),
            role("intuition", &intuition), role("search", &search), role("compress", &compress)
        ),
    );
    let report = w.dir.join("report.json");
    let code = cli::main(&argv(&[
        "--settings", settings.to_str().unwrap(), "--model", w.model.to_str().unwrap(), "--entry", "src/m.mitra",
        "--at", &w.at, "--output", "built", "--ask", "in Rust, please", "--report", report.to_str().unwrap(),
    ]));
    let r: serde_json::Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    println!("mitra: row Factory::usage (a request, command harnesses) -> exit {code}, {r}");
    assert_eq!(code, 0);
    assert_eq!(r["stop"], "Done");
    assert_eq!(r["cycles"], 2);
    assert_eq!(r["branch"]["name"], "built");
    assert_eq!(r["branch"]["from"], w.at.as_str());
    assert_eq!(r["tests"]["run"], 1);
    assert_eq!(r["tests"]["failed"], 0);
    assert_eq!(r["tally"]["explained"], 5);
    assert_eq!(r["lost"], serde_json::json!([]));
    assert_eq!(r["spent"]["tokens"], 0);
    let log: Vec<&str> = r["log"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(log.len(), 4);
    assert!(log[0].starts_with("cycle 1 Intuition: 0 tokens, "), "{}", log[0]);
    assert!(log[1].starts_with("cycle 1 Search:") && log[1].ends_with("the crate"));
    assert!(log[3].starts_with("cycle 2 Intuition:"));
    // The branch: the request's commit, then the search's; the others changed nothing.
    let tip = r["branch"]["tip"].as_str().unwrap();
    assert_eq!(git(&w.repo, &["rev-parse", "built"]), tip);
    assert_eq!(git(&w.repo, &["log", "--format=%s", &format!("{}..built", w.at)]), "factory: search: the crate\nfactory: the request");

    // Each brief names its role and the ask; Search its focus; Compress
    // what the search changed.
    let read = |n: &str| fs::read_to_string(briefs.join(n)).unwrap();
    let (i, s, c) = (read("intuition.txt"), read("search.txt"), read("compress.txt"));
    println!("mitra: row Briefing::told (search's brief) -> focus told {}", s.contains("write the crate"));
    assert!(i.contains("# Your role: Intuition") && i.contains("You are the intuition.") && i.contains("Tests: 1 run, 0 failed"));
    assert!(s.contains("# Your role: Search") && s.contains("## Your focus\nwrite the crate"));
    assert!(c.contains("# Your role: Compress") && c.contains("+pub fn f() -> u8 { 1 }"));
    assert!([&i, &s, &c].iter().all(|b| b.contains("in Rust, please") && b.contains("`src/m.mitra`")));

    // The work folder is used: run again, no branch, and why.
    let code = cli::main(&argv(&[
        "--settings", settings.to_str().unwrap(), "--model", w.model.to_str().unwrap(), "--entry", "src/m.mitra",
        "--at", &w.at, "--output", "again", "--report", report.to_str().unwrap(),
    ]));
    let r: serde_json::Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    println!("mitra: row Factory::usage (the folder is not empty) -> exit {code}, stop {}, branch {}", r["stop"], r["branch"]);
    assert_eq!(code, 1);
    assert_eq!(r["stop"], "Failed(Git)");
    assert!(r["branch"].is_null());
    let _ = fs::remove_dir_all(&w.dir);
}
