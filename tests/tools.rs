//! The real tools, on temporary repositories, crates and scripts.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use mitra_factory::cli;
use mitra_factory::tools::*;
use mitra_factory::*;

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn script(p: &Path, text: &str) -> PathBuf {
    write(p, text);
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    p.to_path_buf()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// A bare repository whose one commit holds an old build and an old
/// model, and a requested model beside it.
struct Seed {
    dir: PathBuf,
    repo: PathBuf,
    at: Revision,
    model: Model,
}

fn seed() -> Seed {
    let dir = scratch("seed");
    let s = dir.join("seed");
    write(&s.join("README.md"), "# seed\n");
    write(&s.join("Cargo.toml"), "[package]\nname = \"old\"\n");
    write(&s.join("src/old.rs"), "fn old() {}\n");
    write(&s.join("src/old.mitra"), "subject Old { ensure e: \"old\"; }\n");
    write(&s.join("evidence.mitra"), "// old store\n");
    git(&s, &["init", "-q"]);
    git(&s, &["add", "-A"]);
    git(&s, &["commit", "-q", "-m", "seed"]);
    let at = Revision(git(&s, &["rev-parse", "HEAD"]));
    let repo = dir.join("repo.git");
    git(&dir, &["clone", "-q", "--bare", "seed", "repo.git"]);
    let m = dir.join("model");
    write(&m.join("mitra.toml"), "");
    write(&m.join("src/m.mitra"), "subject M {\n    ensure works: \"it works\";\n}\n");
    write(&m.join("evidence.mitra"), "// new store\n");
    Seed { at, repo, model: Model { root: m, entry: "src/m.mitra".into() }, dir }
}

fn request(s: &Seed, out: &str) -> Request {
    Request { model: s.model.clone(), ask: Prompt::default(), at: s.at.clone(), output: Location(out.into()) }
}

// mitra: supports Git::writes
#[test]
fn git_starts_commits_and_branches_in_its_folder() {
    let s = seed();
    let g = ProcGit { repository: s.repo.display().to_string() };
    let f = Folder { root: s.dir.join("work"), entry: "src/m.mitra".into() };
    let tip = g.start(&f, &request(&s, "out")).expect("started");
    let has = |p: &str| f.root.join(p).is_file();
    println!(
        "saw: Git::start (seed with an old build and model) -> README {}, old.rs {}, Cargo.toml {}, old.mitra {}, m.mitra {}",
        has("README.md"), has("src/old.rs"), has("Cargo.toml"), has("src/old.mitra"), has("src/m.mitra")
    );
    assert!(has("README.md") && has("src/m.mitra") && has("mitra.toml"));
    assert!(!has("src/old.rs") && !has("Cargo.toml") && !has("src/old.mitra"));
    assert_eq!(fs::read_to_string(f.root.join("evidence.mitra")).unwrap(), "// new store\n");
    assert_eq!(git(&f.root, &["log", "-1", "--format=%s%n%P"]), format!("factory: the request\n{}", s.at.0));
    assert!(g.start(&f, &request(&s, "out")).is_err(), "a folder not empty is refused");

    // The build's output is never committed; an unchanged folder makes no commit.
    write(&f.root.join("target/debug/x"), "built");
    let same = g.commit(&f, &tip, Role::Compress, &Log("nothing".into())).unwrap();
    println!("saw: Git::commit (unchanged) -> same tip {}", same == tip);
    assert_eq!(same, tip);
    write(&f.root.join("src/lib.rs"), "pub fn f() {}\n");
    let next = g.commit(&f, &tip, Role::Search, &Log("a lib".into())).unwrap();
    assert_ne!(next, tip);
    assert_eq!(git(&f.root, &["log", "-1", "--format=%s"]), "factory: Search: a lib");
    assert_eq!(git(&f.root, &["show", "--name-only", "--format=", "HEAD"]), "src/lib.rs");
    assert!(g.change(&f, &tip, &next).0.contains("+pub fn f() {}"));

    let b = g.branch(&f, &s.at, &next, &Location("out".into())).unwrap();
    println!("saw: Git::branch (out) -> {} at {}", b.name, b.tip.0);
    assert_eq!(git(&s.repo, &["rev-parse", "out"]), next.0);
    assert_eq!(git(&s.repo, &["rev-list", "--count", &format!("{}..out", s.at.0)]), "2");
    // Only the output branch is written in the repository.
    assert_eq!(git(&s.repo, &["for-each-ref", "--format=%(refname)"]).lines().count(), 2);
    let _ = fs::remove_dir_all(&s.dir);
}

// mitra: supports Mitra::compares
// mitra: supports Git::diffs
#[test]
fn lost_promises_and_the_models_diff() {
    let d = scratch("lost");
    let old = Model { root: d.join("old"), entry: "m.mitra".into() };
    let new = Model { root: d.join("new"), entry: "m.mitra".into() };
    write(
        &old.root.join("m.mitra"),
        "subject S {\n    // ensure commented: \"no\";\n    ensure gone: \"it goes\";\n    ensure kept: \"it stays\"\n        from (a);\n    fn f(x: integer) -> y: integer { x } where { claim c: y == x; }\n}\n",
    );
    write(&old.root.join("evidence.mitra"), "review S::kept holds by \"human:x\";\n");
    write(&new.root.join("m.mitra"), "subject S {\n    ensure kept:   \"it stays\" from (a);\n    fn f(x: integer) -> y: integer { x } where {\n        claim c: y == x;\n    }\n    require r: T::t;\n}\n");
    write(&new.root.join("other.mitra"), "subject T { ensure t: \"t\"; }\n");
    let ps: Vec<String> = promises(&old).into_iter().map(|p| p.0).collect();
    println!("saw: promises (old) -> {ps:?}");
    assert_eq!(ps, ["ensure gone: \"it goes\";", "ensure kept: \"it stays\" from (a);", "claim c: y == x;"]);
    let m = ProcMitra { program: "mitra".into() };
    let lost = m.lost(&old, &new);
    println!("saw: Mitra::lost (gone dropped, kept respaced) -> {lost:?}");
    assert_eq!(lost, [Promise("ensure gone: \"it goes\";".into())]);
    assert!(m.lost(&new, &new).is_empty());

    let diff = ProcGit { repository: String::new() }.diff(&old, &new).0;
    println!("saw: Git::diff (old, new) -> {} lines", diff.lines().count());
    for l in ["-    ensure gone: \"it goes\";", "+    require r: T::t;", "+subject T { ensure t: \"t\"; }", "-review S::kept holds by \"human:x\";", "old/m.mitra", "new/other.mitra"] {
        assert!(diff.contains(l), "{l} in\n{diff}");
    }
    let _ = fs::remove_dir_all(&d);
}

/// A fake `mitra`: it writes its arguments beside itself; `check` refuses
/// a model that says BAD; `explain` gives counts.
fn fake_mitra(d: &Path) -> PathBuf {
    fake_mitra_saying(d, "explain: 10 propositions, 7 explained, 1 assumed (1 waiting on a review), 0 contradicted, 2 unsupported; 0 findings")
}

fn fake_mitra_saying(d: &Path, counts: &str) -> PathBuf {
    script(
        &d.join("bin/mitra"),
        &format!("#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/args\"\ncase \"$1\" in\n  check) if grep -q BAD \"$2\"; then echo 'BAD is no word' >&2; exit 1; fi;;\n  explain) echo 'unsupported  S::x 0.50'; echo '{counts}';;\nesac\n"),
    )
}

// mitra: supports Mitra::judges
#[test]
fn mitra_checks_and_explains_through_its_program() {
    let d = scratch("mitra");
    let program = fake_mitra(&d);
    let m = ProcMitra { program: program.clone() };
    let model = Model { root: d.join("model"), entry: "src/m.mitra".into() };
    write(&model.root.join("src/m.mitra"), "subject S { ensure e: \"e\"; }\n");
    write(&model.root.join("evidence.mitra"), "");
    assert_eq!(m.check(&model), Ok(model.clone()));
    write(&model.root.join("src/m.mitra"), "subject S { ensure e: \"BAD\"; }\n");
    let refused = m.check(&model);
    println!("saw: Mitra::check (BAD) -> {refused:?}");
    assert!(refused.unwrap_err().0.contains("BAD is no word"));
    write(&model.root.join("src/m.mitra"), "// only words\nsubject S { }\n");
    let refused = m.check(&model);
    println!("saw: Mitra::check (a model that promises nothing) -> {refused:?}");
    assert!(refused.is_err());

    write(&model.root.join("src/lib.rs"), "");
    let y = m.explain(&model, &Tree(model.root.clone()), &Tests { run: 1, failed: 0, said: Log("test a ... ok".into()) });
    println!(
        "mitra: row Mitra::explain (..) -> Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, said: Log {{ .. }} }}",
        y.explained, y.assumed, y.contradicted, y.unsupported
    );
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (7, 1, 0, 2), "{}", y.said.0);
    assert!(y.said.0.contains("unsupported  S::x"));
    let args = fs::read_to_string(d.join("bin/args")).unwrap();
    let last = args.lines().last().unwrap();
    println!("saw: mitra called with {last}");
    assert!(last.starts_with("explain src/m.mitra --report "));
    assert!(last.contains(&format!("--code {}", fs::canonicalize(model.root.join("src")).unwrap().display())));
    assert!(last.ends_with("--store evidence.mitra"));

    let none = ProcMitra { program: d.join("no-mitra") }.explain(&model, &Tree::default(), &Tests::default());
    println!("saw: Mitra::explain (no program) -> {} unsupported", none.unsupported);
    assert_eq!((none.explained, none.unsupported), (0, 1));
    let _ = fs::remove_dir_all(&d);
}

/// The real `mitra`: where `MITRA` names it (the factory's build sets
/// it), else on the PATH, else beside a `mitra-factory` this test runs
/// under.
fn real_mitra() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MITRA") {
        return Some(p.into());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Some(m) = std::env::split_paths(&path).map(|d| d.join("mitra")).find(|m| m.is_file()) {
        return Some(m);
    }
    let mut pid = std::process::id().to_string();
    while pid != "0" {
        if let Ok(exe) = fs::read_link(format!("/proc/{pid}/exe")) {
            let beside = exe.with_file_name("mitra");
            if exe.file_name().is_some_and(|n| n == "mitra-factory") && beside.is_file() {
                return Some(beside);
            }
        }
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        pid = stat.rsplit(')').next()?.split_whitespace().nth(1)?.to_string();
    }
    None
}

// mitra: supports Mitra::judges
#[test]
fn real_mitra_where_there_is_one() {
    let program = real_mitra().expect("a real mitra: set MITRA, put it on the PATH, or run under mitra-factory");
    println!("saw: real mitra at {}", program.display());
    let s = seed();
    let m = ProcMitra { program };
    assert_eq!(m.check(&s.model), Ok(s.model.clone()));
    let y = m.explain(&s.model, &Tree::default(), &Tests::default());
    println!("saw: Mitra::explain (real, no code) -> {} {} {} {}", y.explained, y.assumed, y.contradicted, y.unsupported);
    // The counts are read from what it said, not made up for a model it cannot read.
    assert_eq!(tally_of(&y.said.0), Some(y.clone()), "{}", y.said.0);
    assert!(y.explained + y.assumed + y.contradicted + y.unsupported > 0);
    assert!(y.said.0.contains("works"));
    let _ = fs::remove_dir_all(&s.dir);
}

fn krate(dir: &Path, tests: &str) {
    write(&dir.join("Cargo.toml"), "[package]\nname = \"k\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    write(&dir.join("src/lib.rs"), "// a lib\n\npub fn one() -> u8 {\n    1\n}\n");
    write(&dir.join("tests/t.rs"), tests);
}

// mitra: supports Build::tested
#[test]
fn the_build_runs_cargo_test_itself() {
    let d = scratch("build");
    let b = Cargo { mitra: Some("/the/mitra".into()) };
    krate(&d, "#[test]\nfn passes() { assert_eq!(std::env::var(\"MITRA\").unwrap(), \"/the/mitra\"); }\n#[test]\nfn fails() { assert_eq!(k::one(), 2); }\n");
    let t = b.run(&Tree(d.clone()));
    println!("mitra: row Build::run (one passes, one fails) -> Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}", t.run, t.failed);
    assert_eq!((t.run, t.failed), (2, 1), "{}", t.said.0);
    assert!(t.said.0.contains("test passes ... ok"));
    let n = b.size(&Model { root: d.clone(), entry: "m.mitra".into() }, &Tree(d.clone()));
    write(&d.join("m.mitra"), "// a comment\nsubject M {\n\n}\n");
    let with_model = b.size(&Model { root: d.clone(), entry: "m.mitra".into() }, &Tree(d.clone()));
    println!("saw: Build::size (code, then 2 model lines more) -> {n}, {with_model}");
    assert_eq!(with_model, n + 2);

    write(&d.join("src/lib.rs"), "pub fn one() -> u8 { not rust }\n");
    let t = b.run(&Tree(d.clone()));
    println!("mitra: row Build::run (does not build) -> Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}", t.run, t.failed);
    assert_eq!((t.run, t.failed), (0, 1));
    let t = b.run(&Tree::default());
    println!("mitra: row Build::run (no code) -> Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}", t.run, t.failed);
    assert_eq!((t.run, t.failed), (0, 1));
    let _ = fs::remove_dir_all(&d);
}

/// A command harness: it keeps its brief, plays the probe, writes a file,
/// and answers.
const HARNESS: &str = r#"#!/bin/sh
brief=$(cat)
printf '%s' "$brief" > brief.txt
echo "$PATH" > path.txt
case "$brief" in
  *"echo probed > probe.txt"*) echo probed > probe.txt; echo "SUMMARY: probed"; exit 0;;
esac
echo "a line" >> work.txt
printf 'I worked.\nVERDICT: done\nFOCUS: the parser\nSUMMARY: wrote work.txt\n'
"#;

// mitra: supports Coder::works
#[test]
fn a_command_harness_works_from_its_brief() {
    let d = scratch("coder");
    let c = ProcCoder { harness: Harness::Command(script(&d.join("harness"), HARNESS)), model: None, mitra: Some("/opt/m/bin/mitra".into()) };
    let f = Folder { root: d.join("work"), entry: "src/m.mitra".into() };
    fs::create_dir_all(&f.root).unwrap();
    let x = c.work(&Brief("Do the work.".into()), &f).expect("a session");
    println!("saw: Coder::work (command) -> done {}, focus {:?}, summary {:?}, {:?}", x.done, x.focus.0, x.summary.0, x.spent);
    assert!(x.done);
    assert_eq!(x.focus, Focus("the parser".into()));
    assert_eq!(x.summary, Log("wrote work.txt".into()));
    assert_eq!(x.spent.tokens, 0);
    assert_eq!((x.model, x.tree), (f.model(), f.tree()));
    assert_eq!(fs::read_to_string(f.root.join("brief.txt")).unwrap(), "Do the work.");
    assert!(fs::read_to_string(f.root.join("path.txt")).unwrap().starts_with("/opt/m/bin:"), "mitra on the PATH");

    let bad = ProcCoder { harness: Harness::Command(script(&d.join("bad"), "#!/bin/sh\necho broken >&2\nexit 3\n")), model: None, mitra: None };
    let e = bad.work(&Brief("Do the work.".into()), &f).expect_err("a fault");
    println!("saw: Coder::work (exits 3) -> fault {:?}", e.said.0);
    assert!(e.said.0.contains("broken"));
    let (done, focus, summary) = answer("**VERDICT: go on**\nFOCUS: `x`\nSUMMARY: more");
    assert_eq!((done, focus.0.as_str(), summary.0.as_str()), (false, "x", "more"));
    let _ = fs::remove_dir_all(&d);
}

// mitra: supports Machine::ready
#[test]
fn the_machine_is_probed_before_any_session() {
    let d = scratch("machine");
    let f = Folder { root: d.join("work"), entry: "src/m.mitra".into() };
    let good = ProcCoder { harness: Harness::Command(script(&d.join("harness"), HARNESS)), model: None, mitra: None };
    let idle = ProcCoder { harness: Harness::Command(script(&d.join("idle"), "#!/bin/sh\ncat > /dev/null\necho 'SUMMARY: did nothing'\n")), model: None, mitra: None };
    let mut m = ProcMachine::new(fake_mitra(&d));
    m.keep = vec![];
    let r = m.probe(&f, &[&good, &good]);
    println!("saw: Machine::probe (all there) -> {r:?}");
    assert_eq!(r, Ok(f.clone()));
    let r = m.probe(&f, &[&good, &idle]);
    println!("saw: Machine::probe (a harness runs no shell) -> {r:?}");
    assert!(r.unwrap_err().0.contains("harness 1 runs no shell command"));
    let r = ProcMachine::new(d.join("no-mitra")).probe(&f, &[&good]);
    println!("saw: Machine::probe (no mitra) -> {r:?}");
    assert!(r.unwrap_err().0.contains("no mitra"));
    let _ = fs::remove_dir_all(&d);
}

// mitra: supports Machine::ready
#[test]
fn the_harnesses_run_bare() {
    let b = Brief("the brief".into());
    let bare = Path::new("/tmp/bare");
    let claude = ProcCoder { harness: Harness::Claude, model: Some("m1".into()), mitra: Some("/opt/m/mitra".into()) }.call(&b, bare);
    println!("saw: the claude call -> {claude:?}");
    assert_eq!(claude.program, "claude");
    for a in ["-p", "--setting-sources project", "--strict-mcp-config", "--no-session-persistence", "--model m1", "--output-format json"] {
        assert!(claude.args.join(" ").contains(a), "{a}");
    }
    assert_eq!(claude.input.as_deref(), Some("the brief"));
    let path = claude.env.iter().find(|e| e.0 == "PATH").and_then(|e| e.1.clone()).unwrap();
    assert!(path.starts_with("/opt/m:"));

    let open = ProcCoder { harness: Harness::Opencode, model: None, mitra: None }.call(&b, bare);
    println!("saw: the opencode call -> {open:?}");
    assert_eq!((open.program.as_str(), open.args.as_slice()), ("opencode", &["run".to_string(), "the brief".to_string()][..]));
    assert!(open.env.contains(&("XDG_CONFIG_HOME".into(), Some("/tmp/bare".into()))));
    for k in OPENCODE_OWN {
        assert!(open.env.contains(&(k.to_string(), None)), "{k}");
    }
}

// mitra: supports Machine::ready
#[test]
fn the_machine_is_kept_awake_until_the_run_ends() {
    let d = scratch("awake");
    let f = Folder { root: d.join("work"), entry: "src/m.mitra".into() };
    let mut m = ProcMachine::new(fake_mitra(&d));
    assert!(m.keep[0].starts_with(&["systemd-inhibit".to_string()]));
    m.keep = vec![vec!["no-such-program".into()], vec!["sleep".into(), "1000".into()]];
    assert_eq!(m.awake(), None);
    m.probe(&f, &[]).unwrap();
    let pid = m.awake().expect("kept awake");
    let comm = || fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    for _ in 0..100 {
        if comm().trim() == "sleep" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let comm = comm();
    println!("saw: Machine::probe (keep: sleep) -> {} running", comm.trim());
    assert_eq!(comm.trim(), "sleep");
    drop(m);
    println!("saw: the machine dropped -> {} gone", pid);
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
    let _ = fs::remove_dir_all(&d);
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

// mitra: supports Factory::usage
#[test]
fn the_program_reads_its_command_line_and_settings() {
    let all = strings(&["--settings", "s.toml", "--model", "m", "--entry", "src/f.mitra", "--at", "abc", "--output", "out", "--ask", "Rust", "--report", "r.json"]);
    let a = cli::args(&all).unwrap();
    println!("saw: Factory::usage (all options) -> {a:?}");
    assert_eq!(a.entry, PathBuf::from("src/f.mitra"));
    assert_eq!(a.ask, cli::Ask::Text("Rust".into()));
    assert_eq!(a.report, Some(PathBuf::from("r.json")));
    let a = cli::args(&strings(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--ask-file", "ask.md"])).unwrap();
    assert_eq!((a.ask, a.report), (cli::Ask::File("ask.md".into()), None));
    for bad in [
        strings(&["--settings", "s"]),
        strings(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--ask", "x", "--ask-file", "y"]),
        strings(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output", "o", "--colour", "red"]),
        strings(&["--settings", "s", "--model", "m", "--entry", "e", "--at", "a", "--output"]),
    ] {
        let e = cli::args(&bad);
        println!("saw: Factory::usage ({bad:?}) -> refused {}", e.is_err());
        assert!(e.unwrap_err().contains("usage: mitra-factory"));
    }
    let example = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml")).unwrap();
    let s = cli::settings(&example).unwrap();
    println!("saw: Factory::usage (factory.example.toml) -> {:?}, {:?}", s.budget, s.intuition.coder);
    assert_eq!(s.budget, Budget { cycles: 8, tokens: 2_000_000, seconds: 5400, stall: 2 });
    assert_eq!(s.search.coder.harness, Harness::Claude);
    assert!(s.compress.prompt.0.starts_with("You are the Compress"));
    let command = example.replacen("harness = \"claude\"", "harness = \"command\"\nprogram = \"/bin/h\"", 1).replace("harness = \"claude\"", "harness = \"opencode\"");
    let s = cli::settings(&command).unwrap();
    assert_eq!((s.intuition.coder.harness, s.search.coder.harness), (Harness::Command("/bin/h".into()), Harness::Opencode));
    assert!(cli::settings(&example.replace("[budget]", "[budgets]")).is_err());
    assert!(cli::settings(&example.replacen("harness = \"claude\"", "harness = \"vim\"", 1)).is_err());
}

/// The end-to-end harness: Search writes a crate with one passing test;
/// Intuition says done once there is one.
const E2E: &str = r#"#!/bin/sh
brief=$(cat)
n=$(ls "$BRIEFS" | wc -l)
printf '%s' "$brief" > "$BRIEFS/brief-$n.txt"
case "$brief" in
  *"echo probed > probe.txt"*) echo probed > probe.txt; echo "SUMMARY: probed"; exit 0;;
  *"Your role: Intuition"*)
    if [ -f Cargo.toml ]; then echo "VERDICT: done"; else echo "VERDICT: go on"; fi
    echo "FOCUS: write the crate"; echo "SUMMARY: looked";;
  *"Your role: Search"*)
    mkdir -p tests
    printf '[package]\nname = "e2e"\nversion = "0.1.0"\nedition = "2021"\n' > Cargo.toml
    echo 'pub fn f() -> u8 { 1 }' > src/lib.rs
    printf '#[test]\nfn one() { assert_eq!(e2e::f(), 1); }\n' > tests/one.rs
    echo "SUMMARY: wrote the crate";;
  *) echo "SUMMARY: nothing to simplify";;
esac
"#;

// mitra: supports Factory::usage
// mitra: supports Briefing::told
#[test]
fn the_program_runs_a_request_end_to_end() {
    let s = seed();
    let briefs = s.dir.join("briefs");
    fs::create_dir_all(&briefs).unwrap();
    let harness = script(&s.dir.join("harness"), &E2E.replace("$BRIEFS", &briefs.display().to_string()));
    let mitra = fake_mitra_saying(&s.dir, "explain: 7 propositions, 7 explained, 0 assumed, 0 contradicted, 0 unsupported; 0 findings");
    let settings = s.dir.join("settings.toml");
    let role = |k: &str| format!("[{k}]\nharness = \"command\"\nprogram = \"{}\"\nprompt = \"You are the {k}.\"\n", harness.display());
    write(
        &settings,
        &format!(
            "repository = \"{}\"\nfolder = \"{}\"\nmitra = \"{}\"\n[budget]\ncycles = 4\ntokens = 1000\nseconds = 600\nstall = 2\n{}{}{}",
            s.repo.display(), s.dir.join("work").display(), mitra.display(), role("intuition"), role("search"), role("compress")
        ),
    );
    let report = s.dir.join("report.json");
    let run = |out: &str| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra-factory"))
            .args(["--settings", &settings.display().to_string(), "--model", &s.model.root.display().to_string()])
            .args(["--entry", "src/m.mitra", "--at", &s.at.0, "--output", out, "--ask", "Build it in Rust."])
            .args(["--report", &report.display().to_string()])
            .output()
            .unwrap();
        let r: serde_json::Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
        (o.status.code(), r, String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let (code, r, out) = run("out");
    println!("saw: Factory::usage (a request, command harnesses) -> exit {code:?}, {r}");
    assert_eq!(code, Some(0), "{out}");
    assert_eq!(r["stop"], "Done");
    assert_eq!(r["cycles"], 2);
    assert_eq!(r["tests"]["run"], 1);
    assert_eq!(r["tally"]["explained"], 7);
    assert_eq!(r["branch"]["name"], "out");
    assert_eq!(r["branch"]["from"], s.at.0.as_str());
    assert_eq!(r["branch"]["tip"], git(&s.repo, &["rev-parse", "out"]).as_str());
    assert_eq!(r["lost"], serde_json::json!([]));
    assert!(r["change"].as_str().unwrap().is_empty());
    let log: Vec<&str> = r["log"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(log.len(), 4);
    assert!(log[0].starts_with("cycle 1 Intuition: 0 tokens, "));
    assert!(log[1].starts_with("cycle 1 Search: 0 tokens, ") && log[1].ends_with("wrote the crate"));
    assert!(log[3].starts_with("cycle 2 Intuition: ") && log[3].contains("says done"));
    // The request's commit, then the search's: the only one that changed something.
    let subjects = git(&s.repo, &["log", "--format=%s", &format!("{}..out", s.at.0)]);
    assert_eq!(subjects, "factory: Search: wrote the crate\nfactory: the request");

    // Each session is told its role, the ask and its state.
    let brief = |n: usize| fs::read_to_string(briefs.join(format!("brief-{n}.txt"))).unwrap();
    let first = 3; // the probe's three briefs come first
    let (i, sr, c) = (brief(first), brief(first + 1), brief(first + 2));
    println!("saw: Briefing::told (search's brief) -> focus told {}", sr.contains("## Your focus\nwrite the crate"));
    for (b, k) in [(&i, "intuition"), (&sr, "search"), (&c, "compress")] {
        assert!(b.contains(&format!("You are the {k}.")) && b.contains("Build it in Rust.") && b.contains("src/m.mitra"));
    }
    for b in [&i, &sr] {
        assert!(b.contains("Tests: 0 run, 1 failed.") && b.contains("there is no Cargo.toml to build"));
    }
    assert!(c.contains("Tests: 1 run, 0 failed."));
    assert!(i.contains("VERDICT: done") && i.contains("unsupported  S::x"));
    assert!(sr.contains("## Your focus\nwrite the crate"));
    assert!(c.contains("+pub fn f() -> u8 { 1 }"), "compress sees the search's diff");

    // The folder is not empty now: git cannot start, and no branch is made.
    let (code, r, _) = run("again");
    println!("saw: Factory::usage (the folder is not empty) -> exit {code:?}, stop {}, branch {}", r["stop"], r["branch"]);
    assert_eq!(code, Some(1));
    assert_eq!(r["stop"], "Failed(Git)");
    assert!(r["branch"].is_null());
    let _ = fs::remove_dir_all(&s.dir);
}
