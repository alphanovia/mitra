//! The real tools (git, mitra, cargo, the harnesses, the machine) and the
//! program, on temporary repositories, scripts standing in for mitra and
//! the harnesses. The reviews in `evidence.mitra` cite these tests by name.
//! R004 ("measures nothing the reader knows") lists these tests; it is
//! not a fault and counts in no verdict. Do not tie them with
//! `// mitra: supports` to an ensure: each such tie stays assumed until a
//! human reviews it (X012), while the ensures already rest, by their
//! `from`, on the claims and reviews that cite these tests.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use mitra_factory::cli::{main_with, parse_args, parse_settings, report_json};
use mitra_factory::tools::*;
use mitra_factory::*;

fn sh(dir: &Path, cmd: &str) -> String {
    let o = Command::new("sh").current_dir(dir).args(["-c", cmd]).output().expect("sh");
    assert!(o.status.success(), "`{cmd}` failed: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn script(path: &Path, text: &str) -> PathBuf {
    write(path, text);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

const MODEL: &str = "// A toy model.\nsubject A {\n    fn f(x: integer) -> y: integer { x }\n    ensure kept: \"A keeps x\";\n}\n";

/// A bare repository whose `main` holds an old build and an old model.
fn repository(root: &Path) -> (PathBuf, String) {
    let seed = root.join("seed");
    write(&seed.join("README.md"), "kept\n");
    write(&seed.join("Cargo.toml"), "[package]\nname = \"old\"\n");
    write(&seed.join("src/lib.rs"), "pub fn old() {}\n");
    write(&seed.join("src/old.mitra"), "ensure old: \"old\";\n");
    sh(&seed, "git init -q -b main && git -c user.name=t -c user.email=t@t add -A && git -c user.name=t -c user.email=t@t commit -q -m seed");
    let bare = root.join("repo.git");
    sh(root, &format!("git clone -q --bare {} {}", seed.display(), bare.display()));
    let at = sh(&seed, "git rev-parse HEAD");
    (bare, at)
}

/// A model folder: its entry and its store.
fn model(root: &Path, text: &str) -> Model {
    let dir = root.join("model");
    write(&dir.join("src/a.mitra"), text);
    write(&dir.join("evidence.mitra"), "// reviews\n");
    Model { dir, entry: PathBuf::from("src/a.mitra") }
}

fn folder(root: &Path, repo: &Path) -> Folder {
    Folder { root: root.join("work"), repository: repo.display().to_string(), entry: PathBuf::from("src/a.mitra") }
}

/// A harness script: runs the probe's command, else plays its role.
fn harness(root: &Path) -> PathBuf {
    let briefs = root.join("briefs.txt");
    script(
        &root.join("harness.sh"),
        &format!(
            r##"#!/bin/sh
brief=$(cat)
printf '%s\n=====\n' "$brief" >> {briefs}
case "$brief" in
  *"COMMAND: "*) sh -c "$(printf '%s\n' "$brief" | sed -n 's/^COMMAND: //p')"; echo "SUMMARY: probed";;
  *"# Your role: Intuition"*)
    if [ -f Cargo.toml ]; then echo "VERDICT: done"; else echo "VERDICT: go on"; fi
    echo "FOCUS: write the crate"; echo "SUMMARY: looked";;
  *"# Your role: Search"*)
    mkdir -p src
    printf '[package]\nname = "out"\nversion = "0.0.0"\nedition = "2021"\n' > Cargo.toml
    printf '#[test]\nfn works() {{}}\n' > src/lib.rs
    echo "SUMMARY: wrote the crate";;
  *) echo "SUMMARY: nothing to simplify";;
esac
"##,
            briefs = briefs.display()
        ),
    )
}

/// A mitra: `check` accepts, `explain` says its arguments, then all
/// explained when given a test report, else one unsupported.
fn fake_mitra(root: &Path) -> PathBuf {
    script(
        &root.join("mitra"),
        r#"#!/bin/sh
case "$1" in
check) [ -f "$2" ] || { echo "cannot read $2"; exit 1; }; echo "well formed";;
explain) echo "args: $*"
  case "$*" in
  *--report*) echo 'explain: 3 propositions, 3 explained, 0 assumed (0 waiting on a review), 0 contradicted, 0 unsupported; 0 findings';;
  *) echo 'unsupported  A::kept'; echo 'explain: 3 propositions, 2 explained, 0 assumed (0 waiting on a review), 0 contradicted, 1 unsupported; 0 findings';;
  esac;;
esac
"#,
    )
}

#[test]
fn git_starts_commits_and_branches_in_its_folder() {
    let root = scratch("t-git");
    let (bare, at) = repository(&root);
    let m = model(&root, MODEL);
    let f = folder(&root, &bare);
    let q = Request { model: m, ask: Prompt::default(), at: Revision::of(&at), output: Location { name: "out".into() } };
    let r0 = RealGit.start(&f, &q).expect("a start");
    let left: Vec<String> = sh(&f.root, "git ls-files").lines().map(String::from).collect();
    println!("mitra: saw the request's commit holding {left:?}");
    assert_eq!(left, vec!["README.md", "evidence.mitra", "src/a.mitra"]);
    assert_eq!(sh(&f.root, "git log -1 --format=%s"), "factory: the request");
    assert_eq!(RealGit.commit(&f, &r0, Role::Compress, &Log::of("nothing")).unwrap(), r0, "nothing changed, no commit");
    write(&f.root.join("src/lib.rs"), "pub fn new() {}\n");
    let r1 = RealGit.commit(&f, &r0, Role::Search, &Log::of("wrote\nthe lib")).unwrap();
    assert_ne!(r1, r0);
    assert_eq!(sh(&f.root, "git log -1 --format=%s"), "factory: Search: wrote the lib");
    assert!(RealGit.change(&f, &r0, &r1).text.contains("+pub fn new() {}"));
    let b = RealGit.branch(&f, &Revision::of(&at), &r1, &Location { name: "out".into() }).unwrap();
    assert_eq!(b.tip, r1);
    assert_eq!(sh(&bare, "git rev-parse out"), r1.hash);
    assert_eq!(sh(&bare, "git branch --format='%(refname:short)' | sort | tr '\\n' ' '"), "main out", "only the output branch is written");
    assert!(RealGit.start(&f, &q).is_err(), "a work folder that is not empty");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lost_promises_and_the_models_diff() {
    let root = scratch("t-lost");
    let old = model(&root.join("old"), "subject A {\n  ensure kept: \"kept\";\n  // ensure commented: \"no\";\n  ensure gone: \"it goes\"\n     from (x);\n}\n");
    let new = model(&root.join("new"), "subject A {\n  ensure   kept:\n \"kept\";\n  ensure added: \"new\";\n}\n");
    let mitra = RealMitra { program: PathBuf::from("/nonexistent") };
    let lost = mitra.lost(&old, &new);
    println!("mitra: saw lost {lost:?}");
    assert_eq!(lost, vec![Promise { text: "ensure gone: \"it goes\" from (x)".into() }]);
    assert!(mitra.lost(&old, &old).is_empty());
    let d = RealGit.diff(&old, &new);
    println!("mitra: saw the diff\n{}", d.text);
    assert!(d.text.contains("a/src/a.mitra") && d.text.contains("b/src/a.mitra"));
    assert!(d.text.contains("-  ensure gone: \"it goes\"") && d.text.contains("+  ensure added: \"new\";"));
    assert!(RealGit.diff(&old, &old).text.is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn mitra_checks_and_explains_through_its_program() {
    let root = scratch("t-mitra");
    let mitra = RealMitra { program: fake_mitra(&root) };
    let m = model(&root, MODEL);
    assert_eq!(mitra.check(&m), Ok(m.clone()));
    let empty = model(&root.join("empty"), "// only words\n");
    assert!(mitra.check(&empty).unwrap_err().text().contains("promises nothing"));
    let missing = Model { entry: PathBuf::from("src/none.mitra"), ..m.clone() };
    assert!(mitra.check(&missing).unwrap_err().text().contains("cannot read"));

    let code = root.join("code");
    fs::create_dir_all(code.join("src")).unwrap();
    let t = Tree { dir: code.clone() };
    let y = mitra.explain(&m, &t, &Tests { run: 2, failed: 0, said: Log::of("test result: ok. 2 passed") });
    println!("mitra: saw {}\n{}", y.counts(), y.said.text());
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (3, 0, 0, 0));
    let args = &y.said.lines[0];
    assert!(args.contains("explain src/a.mitra") && args.contains(&format!("--code {}", code.join("src").display())));
    assert!(args.contains("--report") && args.contains(&format!("--store {}", m.dir.join("evidence.mitra").display())));
    let none = mitra.explain(&m, &t, &Tests { run: 0, failed: 1, said: Log::default() });
    assert!(none.said.lines[0].contains("--no-test"));
    assert_eq!(none.unsupported, 1);
    assert_eq!(tally("mitra: cannot read the model").unsupported, 1, "what Mitra cannot read is never explained");
    let _ = fs::remove_dir_all(&root);
}

/// The `mitra` program: `$MITRA`, else one on the PATH.
fn real_mitra() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MITRA") {
        return Some(PathBuf::from(p));
    }
    let o = Command::new("sh").args(["-c", "command -v mitra"]).output().ok()?;
    let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
    // A stand-in a test left behind is no real mitra.
    (o.status.success() && !p.is_empty() && !p.contains("mitra-factory-")).then(|| PathBuf::from(p))
}

#[test]
fn real_mitra_where_there_is_one() {
    let Some(program) = real_mitra() else {
        println!("mitra: saw no real mitra ($MITRA or the PATH): nothing to check");
        return;
    };
    let root = scratch("t-real-mitra");
    let m = model(&root, MODEL);
    write(&m.dir.join("mitra.toml"), "");
    let mitra = RealMitra { program };
    assert_eq!(mitra.check(&m), Ok(m.clone()));
    let y = mitra.explain(&m, &Tree { dir: root.join("none") }, &Tests::default());
    println!("mitra: saw the real mitra say {}\n{}", y.counts(), y.said.text());
    assert!(y.explained + y.assumed + y.contradicted + y.unsupported > 0, "a verdict for each thing it judges");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_build_runs_cargo_test_itself() {
    let root = scratch("t-build");
    assert_eq!(CargoBuild.run(&Tree { dir: root.clone() }).failed, 1, "no Cargo.toml: a failed build");
    write(&root.join("Cargo.toml"), "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n");
    write(&root.join("src/lib.rs"), "// a comment\n\n#[test]\nfn passes() {}\n#[test]\nfn fails() { panic!(\"no\") }\n");
    let t = CargoBuild.run(&Tree { dir: root.clone() });
    println!("mitra: saw {}", t.counts());
    assert_eq!((t.run, t.failed), (2, 1));
    let m = Model { dir: root.join("m"), entry: PathBuf::from("a.mitra") };
    write(&m.dir.join("a.mitra"), "// words\nensure a: \"a\";\n\n");
    assert_eq!(CargoBuild.size(&m, &Tree { dir: root.clone() }), 1 + 4);
    write(&root.join("src/lib.rs"), "fn broken( {}\n");
    let b = CargoBuild.run(&Tree { dir: root.clone() });
    assert!(b.failed >= 1, "a build that fails is a failed test");
    assert_eq!(tests(true, "test result: ok. 3 passed; 0 failed; 0 ignored\ntest result: FAILED. 1 passed; 2 failed;").failed, 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_command_harness_works_from_its_brief() {
    let root = scratch("t-harness");
    let program = script(
        &root.join("h.sh"),
        "#!/bin/sh\ncat > brief.txt\necho thinking\necho '**VERDICT: done**'\necho 'FOCUS: the parser'\necho 'and its tests'\necho 'SUMMARY: wrote the brief down'\n",
    );
    let work = root.join("work");
    fs::create_dir_all(&work).unwrap();
    let f = Folder { root: work.clone(), repository: String::new(), entry: PathBuf::from("src/a.mitra") };
    let c = HarnessCoder { harness: Harness::Command(program), model: None };
    let s = c.work(&Brief { text: "the brief".into() }, &f).expect("a session");
    println!("mitra: saw done {}, focus {:?}, summary {:?}", s.done, s.focus.text, s.summary.text());
    assert_eq!(fs::read_to_string(work.join("brief.txt")).unwrap(), "the brief");
    assert!(s.done);
    assert_eq!(s.focus.text, "the parser\nand its tests");
    assert_eq!(s.summary, Log::of("wrote the brief down"));
    assert_eq!((s.spent.tokens, s.tree.dir.clone(), s.model.entry.clone()), (0, work.clone(), f.entry.clone()));
    let bad = HarnessCoder { harness: Harness::Command(script(&root.join("bad.sh"), "#!/bin/sh\necho out of credit\nexit 3\n")), model: None };
    let e = bad.work(&Brief::default(), &f).expect_err("a fault");
    assert!(e.said.text().contains("out of credit"));
    let (answer, tokens) = claude_answer(r#"{"result":"VERDICT: go on","usage":{"input_tokens":3,"output_tokens":4,"cache_read_input_tokens":100,"cache_creation_input_tokens":5}}"#).unwrap();
    assert_eq!((answer.as_str(), tokens), ("VERDICT: go on", 12));
    assert!(claude_answer(r#"{"is_error":true,"result":"no"}"#).is_err());
    assert_eq!(answer_parts("a\nlast words\n").2, Log::of("last words"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_harnesses_run_bare() {
    let claude = HarnessCoder { harness: Harness::Claude, model: Some("m".into()) };
    let (p, args, _) = claude.command(false);
    println!("mitra: saw claude {}", args.join(" "));
    assert_eq!(p, PathBuf::from("claude"));
    for a in ["-p", "--no-session-persistence", "--strict-mcp-config", "--dangerously-skip-permissions"] {
        assert!(args.iter().any(|x| x == a), "{a}");
    }
    assert!(args.windows(2).any(|w| w == ["--setting-sources", "project"]), "none of the user's own settings");
    assert!(args.windows(2).any(|w| w == ["--model", "m"]));
    assert!(!args.contains(&"--bare".to_string()));
    assert!(claude.command(true).1.contains(&"--bare".to_string()), "bare where an API key is the auth");
    let (p, args, env) = HarnessCoder { harness: Harness::Opencode, model: None }.command(false);
    println!("mitra: saw opencode {} with {env:?}", args.join(" "));
    assert_eq!((p, args), (PathBuf::from("opencode"), vec!["run".to_string()]));
    assert_eq!(env, vec![("OPENCODE_CONFIG_CONTENT".to_string(), "{}".to_string())], "no config of the user's");
    let (p, args, env) = HarnessCoder { harness: Harness::Command("/bin/x".into()), model: None }.command(false);
    assert_eq!((p, args.len(), env.len()), (PathBuf::from("/bin/x"), 0, 0));
}

#[test]
fn the_machine_is_probed_before_any_session() {
    let root = scratch("t-probe");
    let f = Folder { root: root.join("work"), repository: String::new(), entry: PathBuf::from("src/a.mitra") };
    let good = HarnessCoder { harness: Harness::Command(harness(&root)), model: None };
    let idle = HarnessCoder { harness: Harness::Command(script(&root.join("idle.sh"), "#!/bin/sh\ncat >/dev/null\necho SUMMARY: did nothing\n")), model: None };
    let none = RealMachine::new(root.join("no-mitra"), None);
    assert!(none.probe(&f, &[]).unwrap_err().text().contains("mitra is not there"));
    let m = RealMachine::new(fake_mitra(&root), None);
    let lazy = m.probe(&f, &[&good, &idle]).unwrap_err();
    println!("mitra: saw a harness that runs no shell: {}", lazy.text());
    assert!(lazy.text().contains("did not run a shell command"));
    assert_eq!(m.probe(&f, &[&good, &good, &good]), Ok(f.clone()));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_machine_is_kept_awake_until_the_run_ends() {
    let root = scratch("t-awake");
    let f = Folder { root: root.join("work"), repository: String::new(), entry: PathBuf::from("src/a.mitra") };
    let m = RealMachine::new(fake_mitra(&root), Some(vec!["sleep".into(), "30".into()]));
    assert_eq!(m.awake_pid(), None, "not before the probe");
    m.probe(&f, &[]).expect("a ready machine");
    let pid = m.awake_pid().expect("kept awake");
    println!("mitra: saw the machine kept awake by {pid}");
    assert!(Path::new(&format!("/proc/{pid}")).exists() || cfg!(not(target_os = "linux")));
    drop(m);
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "no longer once the run ends");
    let quick = RealMachine::new(fake_mitra(&root), Some(vec!["true".into()]));
    quick.probe(&f, &[]).unwrap();
    assert_eq!(quick.awake_pid(), None, "an inhibitor that stops at once keeps nothing");
    let _ = fs::remove_dir_all(&root);
}

fn settings(root: &Path, repo: &Path, mitra: &Path, program: &Path) -> PathBuf {
    let role = |name: &str| format!("[{name}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are the {name}.\"\n", program.display());
    let text = format!(
        "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{}\"\n[budget]\ncycles = 3\ntokens = 1000\nseconds = 600\nstall = 2\n{}{}{}",
        repo.display(),
        root.join("work").display(),
        mitra.display(),
        role("intuition"),
        role("search"),
        role("compress")
    );
    let path = root.join("factory.toml");
    write(&path, &text);
    path
}

#[test]
fn the_program_reads_its_command_line_and_settings() {
    let args = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let a = parse_args(&args("--settings s.toml --model m --entry src/a.mitra --at main --output out --ask hello --report r.json")).unwrap();
    println!("mitra: saw {a:?}");
    assert_eq!((a.ask.as_str(), a.at.as_str(), a.output.as_str()), ("hello", "main", "out"));
    assert_eq!(a.report, Some(PathBuf::from("r.json")));
    assert!(parse_args(&args("--model m")).unwrap_err().contains("--settings is missing"));
    assert!(parse_args(&args("--settings s --model m --entry e --at a --output o --ask x --ask-file f")).is_err());
    assert!(parse_args(&args("--what x")).unwrap_err().contains("usage:"));
    let example = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml")).unwrap();
    let s = parse_settings(&example).expect("the example reads");
    assert_eq!(s.budget, Budget { cycles: 8, tokens: 2_000_000, seconds: 5400, stall: 2 });
    assert_eq!(s.search.harness, Harness::Claude);
    assert!(s.intuition.prompt.starts_with("You are the Intuition"));
    let command = example.replacen("harness = \"claude\"", "harness = \"command\"\nprogram = \"/bin/h\"", 1);
    assert_eq!(parse_settings(&command).unwrap().intuition.harness, Harness::Command("/bin/h".into()));
    assert!(parse_settings(&example.replace("\"opencode\"", "").replacen("\"claude\"", "\"vim\"", 1)).is_err());
    let r: Result<Delivery, Report> = Err(Factory::stopped(
        &Request { model: Model { dir: "m".into(), entry: "e".into() }, ask: Prompt::default(), at: Revision::of("a"), output: Location { name: "o".into() } },
        Failure::ModelRefused,
        &Log::of("no"),
    ));
    let j = report_json(&r);
    assert_eq!(j["branch"], serde_json::Value::Null);
    assert_eq!(j["stop"], "Failed(ModelRefused)");
    for k in ["cycles", "spent", "tests", "tally", "lost", "change", "log"] {
        assert!(!j[k].is_null(), "{k}");
    }
}

#[test]
fn the_program_runs_a_request_end_to_end() {
    let root = scratch("t-program");
    let (bare, at) = repository(&root);
    let m = model(&root, MODEL);
    let s = settings(&root, &bare, &fake_mitra(&root), &harness(&root));
    let report = root.join("report.json");
    let args: Vec<String> = [
        "--settings", s.to_str().unwrap(), "--model", m.dir.to_str().unwrap(), "--entry", "src/a.mitra",
        "--at", &at, "--output", "built", "--ask", "Build it, please.", "--report", report.to_str().unwrap(),
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(main_with(&args), 0, "a branch");
    let j: serde_json::Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    println!("mitra: saw the report {j:#}");
    assert_eq!(j["stop"], "Done");
    assert_eq!(j["cycles"], 2);
    assert_eq!(j["tests"]["run"], 1);
    assert_eq!(j["tally"]["unsupported"], 0);
    assert_eq!(j["lost"], serde_json::json!([]));
    assert_eq!(j["branch"]["from"], at.as_str());
    assert_eq!(j["branch"]["tip"].as_str().unwrap(), sh(&bare, "git rev-parse built"));
    let log: Vec<&str> = j["log"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(log.len(), 4);
    assert!(log[0].starts_with("cycle 1 Intuition: 0 tokens, ") && log[1].contains("; wrote the crate"), "{log:?}");
    assert_eq!(sh(&bare, "git log --format=%s built").lines().collect::<Vec<_>>(), ["factory: Search: wrote the crate", "factory: the request", "seed"]);
    // Each session was told its role, the ask and its state.
    let briefs = fs::read_to_string(root.join("briefs.txt")).unwrap();
    let told: Vec<&str> = briefs.split("=====\n").filter(|b| b.contains("# Your role")).collect();
    assert_eq!(told.len(), 4);
    assert!(told.iter().all(|b| b.contains("## The ask\nBuild it, please.") && b.contains("`src/a.mitra`")));
    assert!(told[0].contains("Tests: 0 run, 1 failed") && told[0].contains("unsupported  A::kept"), "Intuition sees the whole state");
    assert!(told[1].contains("## Your focus\nwrite the crate"), "Search its focus");
    assert!(told[2].contains("+++ b/Cargo.toml"), "Compress what the search changed");
    assert!(told[3].contains("cycle 1 Search:"), "Intuition sees the last cycle");
    let _ = fs::remove_dir_all(&root);
}
