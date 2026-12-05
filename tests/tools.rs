//! The real tools, and the program, in scratch folders.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use mitra_factory::cli::{parse_args, parse_settings, Args};
use mitra_factory::tools::*;
use mitra_factory::*;

fn sh(dir: &Path, cmd: &str) -> String {
    let o = Command::new("sh").current_dir(dir).args(["-c", cmd]).output().unwrap();
    assert!(o.status.success(), "{cmd}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn script(path: &Path, body: &str) -> PathBuf {
    write(path, &format!("#!/bin/sh\n{body}\n"));
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

const MODEL: &str = "subject A {\n    fn f(x: integer) -> y: integer { x } where {\n        claim same: y == x;\n    }\n    ensure kept: \"it keeps\";\n}\n";

/// A bare repository with an old build and an old model; its revision.
fn repository() -> (PathBuf, String) {
    let dir = scratch("repo-src");
    write(&dir.join("Cargo.toml"), "[package]\nname = \"old\"\n");
    write(&dir.join("src/lib.rs"), "pub fn old() {}\n");
    write(&dir.join("src/old.mitra"), "subject Old { ensure old: \"old\"; }\n");
    write(&dir.join("README.md"), "kept\n");
    sh(&dir, "git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm base");
    let rev = sh(&dir, "git rev-parse HEAD").trim().to_string();
    let bare = scratch("repo").join("repo.git");
    sh(&dir, &format!("git clone -q --bare . {}", bare.display()));
    (bare, rev)
}

/// A model folder: its entry, store and mitra.toml.
fn model(text: &str) -> Model {
    let dir = scratch("model");
    write(&dir.join("src/m.mitra"), text);
    write(&dir.join("evidence.mitra"), "// reviews\n");
    write(&dir.join("mitra.toml"), "");
    Model { dir, entry: PathBuf::from("src/m.mitra") }
}

// mitra: supports Git::writes
#[test]
fn git_starts_commits_and_branches_in_its_folder() {
    let (repo, rev) = repository();
    let root = scratch("work").join("w");
    let f = Folder { root: root.clone(), repository: repo.display().to_string(), entry: PathBuf::from("src/m.mitra") };
    let q = Request { model: model(MODEL), ask: Prompt::default(), at: Revision { hash: rev.clone() }, output: Location { name: "out".into() } };
    let g = RealGit;
    let tip = g.start(&f, &q).expect("started");
    println!("mitra: saw the request committed at {}", tip.hash);
    assert!(root.join("src/m.mitra").is_file() && root.join("evidence.mitra").is_file());
    assert!(!root.join("Cargo.toml").exists() && !root.join("src/lib.rs").exists(), "the build is cleared");
    assert!(!root.join("src/old.mitra").exists(), "the old model is replaced");
    assert!(root.join("README.md").is_file(), "the rest is kept");
    assert!(g.start(&f, &q).is_err(), "a folder not empty is refused");
    // Nothing changed: no commit.
    assert_eq!(g.commit(&f, &tip, Role::Intuition, &Log::of("looked")), Ok(tip.clone()));
    write(&root.join("src/lib.rs"), "pub fn new() {}\n");
    fs::create_dir_all(root.join("target")).unwrap();
    write(&root.join("target/junk"), "built");
    let next = g.commit(&f, &tip, Role::Search, &Log::of("built it")).expect("committed");
    assert_ne!(next, tip);
    let log = sh(&root, &format!("git log --format=%s {rev}..HEAD"));
    assert_eq!(log, "factory: Search: built it\nfactory: the request\n");
    assert!(!sh(&root, "git ls-files").contains("target/"), "the build's output is not committed");
    assert!(g.change(&f, &tip, &next).text.contains("+pub fn new() {}"));
    let b = g.branch(&f, &q.at, &next, &q.output).expect("branched");
    assert_eq!(b, Branch { name: "out".into(), from: q.at.clone(), tip: next.clone() });
    let pushed = sh(&repo, "git rev-parse out").trim().to_string();
    assert_eq!(pushed, next.hash);
}

// mitra: supports Mitra::compares
// mitra: supports Git::diffs
#[test]
fn lost_promises_and_the_models_diff() {
    let old = model(&format!("{MODEL}// ensure in a comment: \"none\";\nsubject B {{ ensure gone: \"it goes; now\"; require kept_too: A::kept; }}\n"));
    let new = model(&format!("// a new comment\n{}subject B {{ require kept_too: A::kept; }}\n", MODEL.replace("    ", "  ")));
    let m = RealMitra { program: PathBuf::from("mitra") };
    let lost = m.lost(&old, &new);
    println!("mitra: saw lost {lost:?}");
    assert_eq!(lost, vec![Promise { text: "ensure gone: \"it goes; now\"".into() }]);
    assert!(m.lost(&old, &old).is_empty());
    assert_eq!(promises(MODEL).len(), 2);
    let d = RealGit.diff(&old, &new);
    println!("mitra: saw diff {}", d.text.lines().next().unwrap_or(""));
    assert!(d.text.contains("a/src/m.mitra") && d.text.contains("b/src/m.mitra"), "{}", d.text);
    assert!(d.text.contains("-subject B { ensure gone") && d.text.contains("+// a new comment"));
    assert!(!d.text.contains("evidence.mitra"), "same store, no diff");
    assert!(RealGit.diff(&old, &old).text.is_empty());
}

fn fake_mitra(dir: &Path) -> PathBuf {
    script(
        &dir.join("mitra"),
        "case \"$1\" in\n\
         check) if [ -f \"$2\" ]; then echo well formed; else echo \"cannot read $2\"; exit 1; fi;;\n\
         explain) echo \"args: $*\"; echo 'explained    A::f'; echo 'unsupported  A::kept'; \
         echo 'explain: 7 propositions, 4 explained, 1 assumed (0 waiting on a review), 1 contradicted, 1 unsupported; 0 findings';;\n\
         esac",
    )
}

// mitra: supports Mitra::judges
#[test]
fn mitra_checks_and_explains_through_its_program() {
    let m = RealMitra { program: fake_mitra(&scratch("bin")) };
    let good = model(MODEL);
    assert_eq!(m.check(&good), Ok(good.clone()));
    let missing = Model { entry: PathBuf::from("src/none.mitra"), ..good.clone() };
    assert!(m.check(&missing).unwrap_err().text().contains("cannot read"));
    let empty = model("// only words\nsubject A { fn f() -> x: integer; }\n");
    assert!(m.check(&empty).unwrap_err().text().contains("promises nothing"));
    let code = Tree { dir: good.dir.clone() };
    fs::create_dir_all(good.dir.join("tests")).unwrap();
    let ran = Tests { run: 2, failed: 0, said: Log::of("test result: ok. 2 passed; 0 failed") };
    let y = m.explain(&good, &code, &ran);
    println!(
        "mitra: saw tally {} explained, {} assumed, {} contradicted, {} unsupported",
        y.explained, y.assumed, y.contradicted, y.unsupported
    );
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (4, 1, 1, 1));
    let args = y.said.lines[0].clone();
    assert!(args.contains("explain src/m.mitra") && args.contains("--report") && args.contains("--store"), "{args}");
    assert!(args.contains("--code") && args.ends_with("evidence.mitra") && args.contains("/src --code"), "{args}");
    assert!(m.explain(&good, &code, &Tests::default()).said.lines[0].contains("--no-test"));
    // A model Mitra cannot read explains nothing, and is never done.
    let unread = tally("error: cannot read the model");
    assert_eq!((unread.explained, unread.unsupported), (0, 1));
    let none = RealMitra { program: PathBuf::from("/no/such/mitra") }.explain(&good, &code, &ran);
    assert_eq!(none.explained, 0);
    assert!(!Judge::holds(&ran, &none));
}

/// The `mitra` program: `$MITRA`, or `mitra` on the path.
fn real_mitra() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MITRA") {
        return Some(PathBuf::from(p));
    }
    let o = Command::new("sh").args(["-c", "command -v mitra"]).output().ok()?;
    o.status.success().then(|| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
}

// mitra: supports Mitra::judges
#[test]
fn real_mitra_where_there_is_one() {
    let Some(program) = real_mitra() else {
        println!("mitra: saw no mitra program ($MITRA or on the path): nothing to run");
        return;
    };
    let m = RealMitra { program };
    let good = model(MODEL);
    assert_eq!(m.check(&good), Ok(good.clone()));
    let y = m.explain(&good, &Tree { dir: good.dir.clone() }, &Tests::default());
    println!("mitra: saw the real mitra: {} explained, {} unsupported", y.explained, y.unsupported);
    assert!(y.explained + y.assumed + y.contradicted + y.unsupported > 0, "{}", y.said.text());
    assert!(m.check(&model("subject A { fn f( }")).is_err());
}

fn krate(lib: &str) -> Tree {
    let dir = scratch("crate");
    write(&dir.join("Cargo.toml"), "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n");
    write(&dir.join("src/lib.rs"), lib);
    Tree { dir }
}

// mitra: supports Build::tested
#[test]
fn the_build_runs_cargo_test_itself() {
    let b = CargoBuild;
    let mixed = b.run(&krate("// a comment\n#[test]\nfn good() {}\n\n#[test]\nfn bad() { panic!(\"no\") }\n"));
    println!("mitra: saw {} run, {} failed", mixed.run, mixed.failed);
    assert_eq!((mixed.run, mixed.failed), (2, 1));
    assert!(mixed.said.text().contains("test bad ... FAILED"));
    let good = b.run(&krate("#[test]\nfn good() { println!(\"mitra: row A::f (1) -> 1\"); }\n"));
    assert_eq!((good.run, good.failed), (1, 0));
    assert!(good.said.text().contains("mitra: row A::f (1) -> 1"), "the output is shown");
    let broken = b.run(&krate("fn f( {}\n"));
    assert_eq!((broken.run, broken.failed), (0, 1), "a failed build is a failed test");
    let none = b.run(&Tree { dir: scratch("empty") });
    assert_eq!((none.run, none.failed), (0, 1));
    assert_eq!(none.said.text(), "there is no Cargo.toml to build");
    let t = krate("// a comment\n\npub fn f() {}\n");
    let m = Model { dir: t.dir.clone(), entry: PathBuf::from("m.mitra") };
    write(&t.dir.join("m.mitra"), "// words\nsubject A {\n}\n");
    assert_eq!(b.size(&m, &t), 3);
    assert_eq!(tests(true, "test result: ok. 3 passed; 0 failed;\ntest result: FAILED. 1 passed; 2 failed;"), Tests {
        run: 6,
        failed: 2,
        said: Log::of("test result: ok. 3 passed; 0 failed;\ntest result: FAILED. 1 passed; 2 failed;")
    });
}

// mitra: supports Coder::works
#[test]
fn a_command_harness_works_from_its_brief() {
    let bin = scratch("bin");
    let seen = bin.join("brief.txt");
    let program = script(
        &bin.join("harness"),
        &format!(
            "cat > {}\necho made > made.txt\nprintf 'thinking\\n**VERDICT: done**\\nFOCUS: the parser\\nand its tests\\nSUMMARY: made a file\\n'",
            seen.display()
        ),
    );
    let root = scratch("folder");
    let f = Folder { root: root.clone(), repository: String::new(), entry: PathBuf::from("src/m.mitra") };
    let c = HarnessCoder { harness: Harness::Command(program), model: None };
    let s = c.work(&Brief { text: "the brief".into() }, &f).expect("a session");
    println!("mitra: saw done {}, focus {:?}, summary {:?}", s.done, s.focus.text, s.summary.text());
    assert_eq!(fs::read_to_string(&seen).unwrap(), "the brief");
    assert!(root.join("made.txt").is_file(), "it works in the folder");
    assert!(s.done);
    assert_eq!(s.focus.text, "the parser\nand its tests");
    assert_eq!(s.summary, Log::of("made a file"));
    assert_eq!(s.spent.tokens, 0);
    assert_eq!(s.model, Model { dir: root.clone(), entry: f.entry.clone() });
    assert_eq!(s.tree, Tree { dir: root.clone() });
    let failing = HarnessCoder { harness: Harness::Command(script(&bin.join("bad"), "echo out of credit >&2; exit 3")), model: None };
    let e = failing.work(&Brief { text: "x".into() }, &f).expect_err("a fault");
    assert!(e.said.text().contains("out of credit"), "{}", e.said.text());
    let missing = HarnessCoder { harness: Harness::Command(bin.join("none")), model: None };
    assert!(missing.work(&Brief { text: "x".into() }, &f).is_err());
    // The answers' parts, and Claude Code's JSON.
    let (done, focus, summary) = answer_parts("VERDICT: go on\nFOCUS: tests\nSUMMARY: looked");
    assert!(!done && focus.text == "tests" && summary == Log::of("looked"));
    assert_eq!(answer_parts("just words\nlast line").2, Log::of("last line"));
    let json = r#"{"result":"ok\nSUMMARY: s","is_error":false,"usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":3,"cache_read_input_tokens":1000}}"#;
    assert_eq!(claude_answer(json), Ok(("ok\nSUMMARY: s".to_string(), 18)));
    assert!(claude_answer(r#"{"result":"limit","is_error":true}"#).is_err());
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

// mitra: supports Factory::usage
#[test]
fn the_program_reads_its_command_line_and_settings() {
    let a = parse_args(&args(&["--settings", "s.toml", "--model", "m", "--entry", "src/factory.mitra", "--at", "abc", "--output", "out", "--ask", "Rust", "--report", "r.json"]));
    assert_eq!(a, Ok(Args {
        settings: "s.toml".into(),
        model: "m".into(),
        entry: "src/factory.mitra".into(),
        at: "abc".into(),
        output: "out".into(),
        ask: "Rust".into(),
        report: Some("r.json".into()),
    }));
    let ask = scratch("ask").join("ask.txt");
    write(&ask, "from a file");
    let a = parse_args(&args(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--ask-file", ask.to_str().unwrap()])).unwrap();
    assert_eq!((a.ask.as_str(), a.report), ("from a file", None));
    assert!(parse_args(&args(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a"])).unwrap_err().contains("--output is missing"));
    assert!(parse_args(&args(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--ask", "x", "--ask-file", "y"])).is_err());
    assert!(parse_args(&args(&["--nope", "x"])).is_err());
    let example = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml")).unwrap();
    let s = parse_settings(&example).expect("the example reads");
    println!("mitra: saw settings {:?} {:?}", s.budget, s.intuition.harness);
    assert_eq!(s.budget, Budget { cycles: 8, tokens: 2_000_000, seconds: 5400, stall: 2 });
    assert_eq!((s.intuition.harness.clone(), s.search.harness.clone(), s.compress.harness.clone()), (Harness::Claude, Harness::Claude, Harness::Claude));
    assert!(s.intuition.prompt.starts_with("You are the Intuition"));
    assert_eq!(s.intuition.model, None);
    let command = example.replace("[search]\nharness = \"claude\"", "[search]\nharness = \"command\"\nprogram = \"/bin/agent\"\nmodel = \"m1\"");
    let s = parse_settings(&command).unwrap();
    assert_eq!((s.search.harness, s.search.model), (Harness::Command("/bin/agent".into()), Some("m1".into())));
    assert!(parse_settings(&example.replace("[search]\nharness = \"claude\"", "[search]\nharness = \"command\"")).is_err());
    assert!(parse_settings(&example.replace("[search]\nharness = \"claude\"", "[search]\nharness = \"vi\"")).is_err());
}

/// A harness for the program's run: it runs the probe's command, else
/// keeps its brief, writes a crate of one test, and says done.
fn harness(bin: &Path) -> PathBuf {
    script(
        &bin.join("agent"),
        &format!(
            "brief=$(cat)\n\
             cmd=$(printf '%s\\n' \"$brief\" | sed -n 's/^COMMAND: //p')\n\
             if [ -n \"$cmd\" ]; then sh -c \"$cmd\"; echo 'SUMMARY: probed'; exit 0; fi\n\
             n=$(ls {briefs} | wc -l); printf '%s' \"$brief\" > {briefs}/$n.txt\n\
             mkdir -p src && printf '[package]\\nname = \"built\"\\nversion = \"0.0.0\"\\nedition = \"2021\"\\n\\n[workspace]\\n' > Cargo.toml\n\
             printf '#[test]\\nfn built() {{}}\\n' > src/lib.rs\n\
             printf 'VERDICT: done\\nFOCUS: nothing\\nSUMMARY: built a crate\\n'",
            briefs = bin.join("briefs").display()
        ),
    )
}

// mitra: supports Factory::usage
// mitra: supports Briefing::told
#[test]
fn the_program_runs_a_request_end_to_end() {
    let (repo, rev) = repository();
    let bin = scratch("bin");
    fs::create_dir_all(bin.join("briefs")).unwrap();
    let agent = harness(&bin);
    let mitra = script(
        &bin.join("mitra"),
        "case \"$1\" in check) echo ok;; explain) echo 'explain: 3 propositions, 3 explained, 0 assumed (0 waiting on a review), 0 contradicted, 0 unsupported; 0 findings';; esac",
    );
    let m = model(MODEL);
    let work = scratch("work").join("w");
    let role = |name: &str| format!("[{name}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are the {name}.\"\n", agent.display());
    let settings = bin.join("settings.toml");
    write(
        &settings,
        &format!(
            "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{}\"\n[budget]\ncycles = 3\ntokens = 1000\nseconds = 600\nstall = 2\n{}{}{}",
            repo.display(), work.display(), mitra.display(), role("intuition"), role("search"), role("compress")
        ),
    );
    let report = bin.join("report.json");
    let o = Command::new(env!("CARGO_BIN_EXE_mitra-factory"))
        .args(["--settings", settings.to_str().unwrap(), "--model", m.dir.to_str().unwrap(), "--entry", "src/m.mitra"])
        .args(["--at", &rev, "--output", "built", "--ask", "Build it in Rust, please.", "--report", report.to_str().unwrap()])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    println!("mitra: saw the program say {out}");
    assert!(o.status.success(), "{out}{}", String::from_utf8_lossy(&o.stderr));
    let r: serde_json::Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(r["stop"], "Done");
    assert_eq!(r["cycles"], 1);
    assert_eq!(r["branch"]["name"], "built");
    assert_eq!(r["branch"]["from"], rev.as_str());
    assert_eq!((r["tests"]["run"].as_i64(), r["tests"]["failed"].as_i64()), (Some(1), Some(0)));
    assert_eq!(r["tally"]["explained"], 3);
    assert_eq!(r["spent"]["tokens"], 0);
    assert_eq!(r["lost"], serde_json::json!([]));
    assert_eq!(r["change"], "");
    let log = r["log"].as_array().unwrap();
    assert_eq!(log.len(), 1);
    assert!(log[0].as_str().unwrap().starts_with("cycle 1 Intuition: 0 tokens, "), "{}", log[0]);
    assert!(log[0].as_str().unwrap().ends_with("; built a crate"));
    let tip = r["branch"]["tip"].as_str().unwrap();
    assert_eq!(sh(&repo, "git rev-parse built").trim(), tip);
    assert_eq!(sh(&repo, &format!("git log --format=%s {rev}..built")), "factory: Intuition: built a crate\nfactory: the request\n");
    let brief = fs::read_to_string(bin.join("briefs/0.txt")).unwrap();
    assert!(brief.starts_with("You are the intuition.") && brief.contains("# Your role: Intuition"));
    assert!(brief.contains("## The ask\nBuild it in Rust, please.") && brief.contains("src/m.mitra"));
    assert!(brief.contains("Tests: 0 run, 1 failed."));
    // Asked wrong: no run.
    let o = Command::new(env!("CARGO_BIN_EXE_mitra-factory")).arg("--settings").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("usage: mitra-factory"));
}

// mitra: supports Machine::ready
#[test]
fn the_machine_is_probed_before_any_session() {
    let bin = scratch("bin");
    let mitra = fake_mitra(&bin);
    let good = harness(&bin);
    fs::create_dir_all(bin.join("briefs")).unwrap();
    let lazy = script(&bin.join("lazy"), "cat > /dev/null; echo 'SUMMARY: did nothing'");
    let f = Folder { root: scratch("w"), repository: String::new(), entry: PathBuf::from("src/m.mitra") };
    let coder = |p: &PathBuf| HarnessCoder { harness: Harness::Command(p.clone()), model: None };
    let (good, lazy) = (coder(&good), coder(&lazy));
    let ok = RealMachine::new(mitra.clone(), None).probe(&f, &[&good, &good]);
    println!("mitra: saw the probe give {ok:?}");
    assert_eq!(ok, Ok(f.clone()));
    assert_eq!(fs::read_dir(bin.join("briefs")).unwrap().count(), 0, "the probe is no session");
    let no_mitra = RealMachine::new(bin.join("no-mitra"), None).probe(&f, &[&good]);
    assert!(no_mitra.unwrap_err().text().contains("mitra is not there"));
    let no_shell = RealMachine::new(mitra, None).probe(&f, &[&good, &lazy]);
    assert!(no_shell.unwrap_err().text().contains("did not run a shell command"));
}

// mitra: supports Machine::ready
#[test]
fn the_harnesses_run_bare() {
    let claude = HarnessCoder { harness: Harness::Claude, model: Some("claude-x".into()) };
    let (program, login, _) = claude.command(false);
    println!("mitra: saw claude run as {program:?} {login:?}");
    assert_eq!(program, PathBuf::from("claude"));
    for a in ["-p", "--dangerously-skip-permissions", "--no-session-persistence", "--strict-mcp-config"] {
        assert!(login.contains(&a.to_string()), "{a}");
    }
    let sources = login.iter().position(|a| a == "--setting-sources").expect("the settings' sources");
    assert_eq!(login[sources + 1], "project", "none of the user's own settings or hooks");
    assert!(login.windows(2).any(|w| w == ["--model", "claude-x"]));
    assert!(!login.contains(&"--bare".to_string()), "a login is no API key");
    let (_, key, _) = claude.command(true);
    assert!(key.contains(&"--bare".to_string()), "with an API key, bare: no CLAUDE.md, memory, hooks or plugins");
    let (program, _, env) = HarnessCoder { harness: Harness::Opencode, model: None }.command(false);
    assert_eq!(program, PathBuf::from("opencode"));
    assert!(env.contains(&("OPENCODE_CONFIG_CONTENT".to_string(), "{}".to_string())));
    let (program, a, env) = HarnessCoder { harness: Harness::Command("/bin/agent".into()), model: None }.command(true);
    assert_eq!((program, a.len(), env.len()), (PathBuf::from("/bin/agent"), 0, 0));
}

// mitra: supports Machine::ready
#[test]
fn the_machine_is_kept_awake_until_the_run_ends() {
    let bin = scratch("bin");
    let said = bin.join("pid.txt");
    let awake = vec!["sh".to_string(), "-c".into(), format!("echo {{pid}} > {}; exec sleep 300", said.display())];
    let machine = RealMachine::new(fake_mitra(&bin), Some(awake));
    assert_eq!(machine.awake_pid(), None, "not before the probe");
    let f = Folder { root: scratch("w"), repository: String::new(), entry: PathBuf::from("m.mitra") };
    machine.probe(&f, &[]).expect("probed");
    let pid = machine.awake_pid().expect("kept awake");
    println!("mitra: saw the machine kept awake by {pid}");
    assert!(Path::new(&format!("/proc/{pid}")).exists());
    assert_eq!(fs::read_to_string(&said).unwrap().trim(), std::process::id().to_string(), "it watches the factory");
    drop(machine);
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "no longer once the run ends");
    // Where nothing can keep it awake (no session bus), the run goes on.
    let none = RealMachine::new(fake_mitra(&bin), Some(vec!["false".into()]));
    assert!(none.probe(&f, &[]).is_ok());
    assert_eq!(none.awake_pid(), None);
}
