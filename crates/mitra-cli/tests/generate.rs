//! `mitra generate --plan` on Mitra's own model and on the examples that
//! are programs: each names its entries, `main`, and nothing is refused
//! (no function to compile holds a form that only judges, none to
//! generate is left with nothing saying what it gives); and `--out`,
//! the crate written: a library, and a program for each `main`.

use std::process::Command;

fn plan(args: &[&str]) -> (i32, String) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(root).arg("generate").args(args).arg("--plan").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
    (out.status.code().unwrap_or(-1), text)
}

fn planned(args: &[&str], entry: &str) {
    let (code, text) = plan(args);
    assert_eq!(code, 0, "{text}");
    let last = text.lines().last().unwrap_or("");
    assert!(last.starts_with(&format!("plan: entry `{entry}`;")), "{last}");
    assert!(last.ends_with("; 0 refused, 0 blocked"), "{last}");
}

/// Planned whole, and refused only for the promises known to rest on
/// nothing (M043) and the functions known to have nothing said of them
/// (M044), whose numbers may only go down.
fn planned_but_for_promises(args: &[&str], entries: &str, nothing: usize, unsaid: usize) {
    let (code, text) = plan(args);
    assert_eq!(code, 1, "{text}");
    assert_eq!(text.matches("error[M043]").count(), nothing, "{text}");
    assert_eq!(text.matches("error[M044]").count(), unsaid, "{text}");
    let last = text.lines().last().unwrap_or("");
    assert!(last.starts_with(&format!("plan: {entries};")), "{last}");
    assert!(last.ends_with(&format!("; {} refused, 0 blocked", nothing + unsaid)), "{last}");
}

/// wc with `lines` opaque, as it was before it had a body in Mitra: two
/// functions to generate, for the tests of the loop an agent drives.
fn opaque_lines(root: &std::path::Path, project: &std::path::Path) {
    let wc = std::fs::read_to_string(root.join("examples/wc/wc.mitra")).unwrap();
    let start = wc.find("    fn lines(t: [~char]) -> n: integer {").unwrap();
    let end = wc[start..].find("    } where {").unwrap() + start;
    let opaque = format!("{}    fn lines(t: [~char]) -> n: integer where {{{}", &wc[..start], &wc[end + "    } where {".len()..]);
    // Its facts on Windows line ends stay: the agent's code must keep them.
    std::fs::write(project.join("wc.mitra"), opaque).unwrap();
}

#[test]
fn mitra_itself() {
    planned_but_for_promises(&["crates/mitra-cli/src/main.mitra", "--code", "crates/mitra-lang", "--code", "crates/mitra-store", "--code", "crates/mitra-cli", "--code", "rust", "--store", "evidence.mitra"], "entry `cli::main`", 6, 5);
}

/// The factory's harnesses are values of a trait (`Rc<dyn Coder>`),
/// which Mitra has no form for yet: G010, before anything is planned.
#[test]
fn the_factory() {
    let (code, text) = plan(&["crates/mitra-factory/src/factory.mitra", "--code", "crates/mitra-factory"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("error[G010]: `Coder` is a record of the model, and your code's `src/world.rs/Coder` is a trait"), "{text}");
}

#[test]
fn wc() {
    planned(&["examples/wc/wc.mitra"], "Wc::main");
}

/// semver keeps `Version`'s fields private, so that every version renders
/// to a text parse reads back: the crate could neither make nor read one
/// (G011), before anything is planned.
#[test]
fn semver() {
    let (code, text) = plan(&["examples/semver/semver.mitra", "--code", "examples/semver/src"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("error[G011]: `Semver::Version` is tied to `src/lib.rs/Version`, whose fields `major`, `minor`, `patch`, `pre` your code keeps private"), "{text}");
}

#[test]
fn the_assistant_is_planned_with_no_function_refused() {
    // Two programs, the server and its command line, on one library.
    planned_but_for_promises(&["examples/assistant/src/system.mitra", "--code", "examples/assistant/src", "--store", "examples/assistant/evidence.mitra"], "entries `Server::main`, `Cli::main`", 23, 23);
}

/// The assistant's two programs run code of its own crate's programs
/// (`src/bin/`), which no other program can call: generate writes them
/// (the user's target, 2026-12-19), said in a note. A body tied there is
/// compiled, said of no one.
#[test]
fn code_tied_in_a_program_is_written_by_generate() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("assistant-generated");
    let _ = std::fs::remove_dir_all(&dir);
    let work = std::path::PathBuf::from(root).join("examples/assistant/.mitra");
    let _ = std::fs::remove_dir_all(&work);
    let out = Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(root)
        .args(["generate", "examples/assistant/src/system.mitra", "--code", "examples/assistant/src", "--store", "examples/assistant/evidence.mitra", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let _ = std::fs::remove_dir_all(&work);
    // The assistant's code sends to an address its model leaves to the
    // network (`Cli::send`): a disagreement of the assistant's, said
    // before anything is written (G009), after the program ties.
    assert_eq!(out.status.code(), Some(1), "{text}");
    for f in ["Server::serve", "Cli::chat"] {
        assert!(text.contains(&format!("note: `{f}` is tied to `src/bin/")), "{f}: {text}");
    }
    assert!(text.contains("error[G009]: your code for `Cli::send` at `src/cli.rs/Cli/send` takes 3 inputs, and the model's function 2"), "{text}");
    assert!(!text.contains("`Server::admits` is tied"), "{text}");
}

/// A model of two programs on one library, as Cargo builds them: every
/// program unless `--bin` names one, none with `--lib`.
#[test]
fn each_main_is_a_program_on_one_library() {
    let project = std::env::temp_dir().join(format!("mitra-programs-{}", std::process::id()));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "[generate]\nname = \"tools\"\nlibrary = \"cdylib\"\n").unwrap();
    std::fs::write(
        project.join("m.mitra"),
        "subject Shared {\n    fn code(n: integer) -> c: u8 { if n == 0 { 0 } else { 4 } }\n}\n\
         subject Yes {\n    fn main(args: [[~char]]) -> exit: Exit { Exit::Success }\n}\n\
         subject CountArgs {\n    fn main(args: [[~char]]) -> exit: Exit { if args.len() == 0 { Exit::Success } else { Exit::Failure(Shared::code(args.len())) } }\n}\n",
    )
    .unwrap();
    let generate = |extra: &[&str], out: &str| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--out", out]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = generate(&[], "all");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("the cdylib library `tools` and the programs `yes`, `count-args`"), "{text}");
    let cargo = std::fs::read_to_string(project.join("all/Cargo.toml")).unwrap();
    assert!(cargo.contains("crate-type = [\"rlib\", \"cdylib\"]"), "{cargo}");
    assert!(cargo.contains("[[bin]]\nname = \"count-args\"\npath = \"src/bin/count-args.rs\""), "{cargo}");
    let bin = std::fs::read_to_string(project.join("all/src/bin/count-args.rs")).unwrap();
    assert!(bin.contains("mitra_std::exit_code(tools::CountArgs::main(&args))"), "{bin}");
    // Built, and run.
    let target = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs-target");
    let built = Command::new("cargo").current_dir(project.join("all")).env("CARGO_TARGET_DIR", &target).args(["build", "--quiet"]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let run = |p: &str, args: &[&str]| Command::new(target.join("debug").join(p)).args(args).status().unwrap().code();
    assert_eq!(run("yes", &["a"]), Some(0));
    assert_eq!(run("count-args", &[]), Some(0));
    assert_eq!(run("count-args", &["a", "b"]), Some(4));
    // One program, or none.
    let (code, text) = generate(&["--bin", "yes"], "one");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("and the program `yes`"), "{text}");
    let cargo = std::fs::read_to_string(project.join("one/Cargo.toml")).unwrap();
    assert!(!cargo.contains("count-args"), "{cargo}");
    let (code, text) = generate(&["--lib"], "none");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("library `tools` and no program"), "{text}");
    assert!(!project.join("none/src/bin").exists());
    let (code, text) = generate(&["--bin", "no"], "bad");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("no program `no`; the model's programs are `yes` (`Yes::main`), `count-args` (`CountArgs::main`)"), "{text}");
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--plan", "--lib"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    std::fs::remove_dir_all(&project).ok();
}

#[test]
fn a_refusal_ends_with_1() {
    let dir = std::env::temp_dir().join(format!("mitra-plan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(dir.join("m.mitra"), "subject P {\n    fn f(x: integer) -> y: integer;\n}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&dir).args(["generate", "m.mitra", "--plan"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("error[M044]"), "{text}");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&dir).args(["generate", "m.mitra"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    std::fs::remove_dir_all(&dir).ok();
}

/// `mitra generate --out`: wc's bodies compiled, its two opaque functions
/// linked to the code tied in examples/wc/hand, built with cargo and run.
#[test]
fn wc_is_written_built_and_runs() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-generated");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(root)
        .args(["generate", "examples/wc/wc.mitra", "--code", "examples/wc/hand", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{text}");
    // `lines` has a body in Mitra: compiled, the code tied to it unused.
    assert!(text.contains("(3 compiled, 1 linked, 0 generated: 0 locked, 0 to write, 0 failed their check)"), "{text}");
    let built = Command::new("cargo").current_dir(&dir).args(["build", "--release", "--quiet"]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let run = |input: &str| {
        use std::io::Write;
        let mut child = Command::new(dir.join("target/release/wc"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    // The evals of the model, now on the system.
    assert_eq!(run("a\nb\n"), (Some(0), "2\n".to_string()));
    assert_eq!(run(""), (Some(0), "0\n".to_string()));
    assert_eq!(run("a\n\nb\n"), (Some(0), "3\n".to_string()));
    // Windows line ends: `'\r\n'` is one letter, a line end, no panic.
    assert_eq!(run("a\r\nb\r\n"), (Some(0), "2\n".to_string()));
    assert_eq!(run("e\u{301}\r\nb"), (Some(0), "2\n".to_string()));
}

/// Without the hand code, wc's opaque functions are to generate: a task
/// each for an agent (`tasks/ID.md`), the file it writes
/// (`src/generated/ID.rs`, its signature written), and exit 3, work
/// pending.
#[test]
fn what_is_left_to_generate_is_a_task() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-todo");
    // From an empty folder: nothing an earlier run wrote is read.
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "[generate]\nname = \"wc\"\n").unwrap();
    opaque_lines(&root, &project);
    let dir = project.join("gen");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "wc.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert!(text.contains("task    Wc::lines: to write, "), "{text}");
    assert!(text.contains("(2 compiled, 0 linked, 2 generated: 0 locked, 2 to write, 0 failed their check)"), "{text}");
    assert!(text.contains("--continue`"), "{text}");
    let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert!(lib.contains("generated::wc__lines::lines(t)"), "{lib}");
    assert!(lib.contains("fn wc__lines__1() {\n        let got = Wc::lines(\"a\");\n        println!(\"mitra: row Wc::lines (\\\"a\\\") -> {}\", got);\n        assert_eq!(got, BigInt::from(1i64), \"{}\", \"fact (\\\"a\\\") -> 1\");"), "{lib}");
    // A list or a text lent as a slice (clippy's `ptr_arg`).
    assert!(lib.contains("pub fn run<S: Clone + PartialEq + std::fmt::Debug + Stdio>(io: &S, _args: &[String]) -> Exit"), "{lib}");
    // Its claim, a test at points of what it takes.
    assert!(lib.contains("fn wc__lines__claim_counted() {\n        for (t,) in [\n            (String::from(\"\"),),"), "{lib}");
    // The work: the agent's file, its task, the status, the model as read.
    let work = project.join(".mitra/generate");
    let code = std::fs::read_to_string(work.join("crate/src/generated/wc__lines.rs")).unwrap();
    assert!(code.contains("pub fn lines(t: &str) -> BigInt {\n    let _ = &t;\n    todo!(\"mitra generate:"), "{code}");
    let task = std::fs::read_to_string(work.join("tasks/wc__lines.md")).unwrap();
    assert!(task.contains("fn lines(t: [~char]) -> n: integer where {"), "{task}");
    assert!(task.contains("- `(\"a\\nb\") -> 2` (`mitra_facts::wc__lines__3`)"), "{task}");
    let status = std::fs::read_to_string(work.join("tasks/status.json")).unwrap();
    assert!(status.contains("\"state\": \"pending\""), "{status}");
    assert!(work.join("model/wc.mitra").exists());
    assert_eq!(std::fs::read_to_string(project.join(".mitra/.gitignore")).unwrap().lines().last(), Some("*"));
    // The crate written builds, a `todo!` in each file not accepted.
    assert!(std::fs::read_to_string(dir.join("src/generated/wc__lines.rs")).unwrap().contains("todo!(\"mitra generate:"));
    assert!(!std::fs::read_to_string(dir.join("generate.lock")).unwrap().contains("wc__lines"));
    assert!(dir.join("src/bin/wc.rs").exists());
}

/// The loop an agent drives: it writes the code, `--continue` builds the
/// crate and runs each function's facts on it. What passes is locked;
/// what fails is a task again, with what failed. When every function is
/// locked, exit 0 and the program runs. When the model of a function
/// changes, its code is to write again, the old code kept in its task.
#[test]
fn an_agent_writes_the_tasks_and_continue_checks_them() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-loop");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    opaque_lines(&root, &project);
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "wc.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    // Nothing to continue yet.
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("nothing to continue in gen"), "{text}");
    let (code, _) = generate(&[]);
    assert_eq!(code, Some(3));
    let body = |id: &str, code: &str| {
        let file = project.join(format!(".mitra/generate/crate/src/generated/{id}.rs"));
        let text = std::fs::read_to_string(&file).unwrap();
        let text = match text.lines().any(|l| l.starts_with("// why:")) {
            true => text,
            false => text.replacen("pub fn ", "// why: the test answers in Rust\npub fn ", 1),
        };
        let start = text.find("    todo!(").or_else(|| text.find("    // body")).unwrap();
        let end = text.rfind('}').unwrap();
        std::fs::write(&file, format!("{}    // body\n{code}\n{}", &text[..start], &text[end..])).unwrap();
    };
    // `lines` right; `shown` misses its newline, and is said so.
    body("wc__lines", "    BigInt::from(t.matches('\\n').count() + usize::from(!t.is_empty() && !t.ends_with('\\n')))");
    body("wc__shown", "    format!(\"{n}\")");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("locked  Wc::lines: its code builds and keeps its 8 facts and 1 claims"), "{text}");
    assert!(text.contains("task    Wc::shown: failed its check (4 errors, attempt 1)"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/wc__shown.md")).unwrap();
    assert!(task.contains("fact (42) -> \"42\\n\" does not hold"), "{task}");
    assert!(task.contains("right: \"42\\n\""), "{task}");
    // Code that does not build: its errors, in its task.
    body("wc__shown", "    format!(\"{n}\\n\") +");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Wc::shown: failed its check (1 errors, attempt 2)"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/wc__shown.md")).unwrap();
    assert!(task.contains("--> src/generated/wc__shown.rs:"), "{task}");
    // Right: every function locked, done.
    body("wc__shown", "    format!(\"{n}\\n\")");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("2 generated: 2 locked, 0 to write, 0 failed their check)"), "{text}");
    assert!(!project.join(".mitra/generate/tasks/wc__shown.md").exists());
    let status = std::fs::read_to_string(project.join(".mitra/generate/tasks/status.json")).unwrap();
    assert!(status.contains("\"state\": \"done\""), "{status}");
    let run = Command::new("cargo").current_dir(project.join("gen")).args(["run", "--quiet", "--bin", "wc-loop"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    use std::io::Write;
    run.stdin.as_ref().unwrap().write_all(b"a\nb\n").unwrap();
    let ran = run.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n");
    // Accepted: in the crate written, and its lock.
    let accepted = std::fs::read_to_string(project.join("gen/src/generated/wc__shown.rs")).unwrap();
    assert!(accepted.contains("format!(\"{n}\\n\")"), "{accepted}");
    let lock = std::fs::read_to_string(project.join("gen/generate.lock")).unwrap();
    assert!(lock.contains("wc__lines Wc::lines ") && lock.contains("wc__shown Wc::shown "), "{lock}");
    // The work folder is deleted: nothing accepted is lost.
    std::fs::remove_dir_all(project.join(".mitra")).unwrap();
    let (code, text) = generate(&[]);
    assert_eq!(code, Some(0), "{text}");
    // The model of `lines` changes, and its code still keeps it: a task
    // again all the same, its code kept, until it is read against the new
    // model (ouivibe's 50: a tighter comment asks it too).
    let reopened = "// mitra generate: the model of this function changed: read its task again, then take this line out\n";
    let take_out = || {
        let file = project.join(".mitra/generate/crate/src/generated/wc__lines.rs");
        let code = std::fs::read_to_string(&file).unwrap();
        assert!(code.starts_with(reopened), "{code}");
        std::fs::write(&file, code.replacen(reopened, "", 1)).unwrap();
    };
    let model = std::fs::read_to_string(project.join("wc.mitra")).unwrap();
    std::fs::write(project.join("wc.mitra"), model.replace("fact (\"a\\n\\nb\\n\") -> 3;", "fact (\"a\\n\\nb\\n\") -> 3;\n        fact (\"\\n\") -> 1;")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Wc::lines: its model changed, its code kept: read it against the task"), "{text}");
    assert!(text.contains("locked  Wc::shown"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/wc__lines.md")).unwrap();
    assert!(task.contains("The model of this function changed since its code was accepted"), "{task}");
    take_out();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Wc::lines: its code builds and keeps its 9 facts and 1 claims"), "{text}");
    // It changes so that the code breaks it: a task, the code in place.
    let model = std::fs::read_to_string(project.join("wc.mitra")).unwrap();
    std::fs::write(project.join("wc.mitra"), model.replace("fact (\"\\n\") -> 1;", "fact (\"\\n\") -> 2;")).unwrap();
    assert_eq!(generate(&["--continue"]).0, Some(3));
    take_out();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Wc::lines: failed its check (1 errors, attempt 1)"), "{text}");
    assert!(text.contains("locked  Wc::shown"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/wc__lines.md")).unwrap();
    assert!(task.contains("fact (\"\\n\") -> 2 does not hold"), "{task}");
}

/// One function's fault holds back that function only (ouivibe's
/// report, 2026-12-19): code that does not build is a task again, and
/// the other function, right, is locked in the same run.
#[test]
fn a_fault_holds_back_only_its_function() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-apart");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    opaque_lines(&root, &project);
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "wc.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    assert_eq!(generate(&[]).0, Some(3));
    let body = |id: &str, code: &str| {
        let file = project.join(format!(".mitra/generate/crate/src/generated/{id}.rs"));
        let text = std::fs::read_to_string(&file).unwrap().replacen("pub fn ", "// why: the test answers in Rust\npub fn ", 1);
        let start = text.find("    todo!(").unwrap();
        let end = text.rfind('}').unwrap();
        std::fs::write(&file, format!("{}{code}\n{}", &text[..start], &text[end..])).unwrap();
    };
    // `shown` borrows what it does not own: a borrow error, its own.
    body("wc__lines", "    BigInt::from(t.matches('\\n').count() + usize::from(!t.is_empty() && !t.ends_with('\\n')))");
    body("wc__shown", "    let s = format!(\"{n}\\n\"); let r: &String = &s; drop(s); r.clone()");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("locked  Wc::lines: its code builds and keeps its 8 facts and 1 claims"), "{text}");
    assert!(text.contains("task    Wc::shown: failed its check (1 errors, attempt 1)"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/wc__shown.md")).unwrap();
    assert!(task.contains("error[E0505]"), "{task}");
    // The agent's file is left as it was written.
    let kept = std::fs::read_to_string(project.join(".mitra/generate/crate/src/generated/wc__shown.rs")).unwrap();
    assert!(kept.contains("drop(s)"), "{kept}");
    assert!(std::fs::read_to_string(project.join("gen/generate.lock")).unwrap().contains("wc__lines Wc::lines "));
}

/// mitra.toml's `[dependencies]` (the user's, 2026-12-19): a crate not
/// listed is refused, a refused one is refused at any depth, a mandatory
/// one must be used. `Cargo.toml` is the agent's to adapt, a task held
/// to them; while it breaks them, the code is built on Mitra's own.
#[test]
fn the_crates_mitra_toml_lists_hold_the_code_written() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-crates");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("mitra.toml"),
        "[dependencies]\nnum = \"0.4\"\nnum-traits = { version = \"0.2\", use = \"mandatory\" }\nnum-complex = { use = \"refused\" }\n",
    )
    .unwrap();
    opaque_lines(&root, &project);
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "wc.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    assert_eq!(generate(&[]).0, Some(3));
    let work = project.join(".mitra/generate");
    let task = std::fs::read_to_string(work.join("tasks/wc__lines.md")).unwrap();
    assert!(task.contains("allowed: `num` 0.4"), "{task}");
    assert!(task.contains("mandatory, already in `Cargo.toml`, to use where they fit in place of another way: `num-traits` 0.2"), "{task}");
    assert!(task.contains("refused, at any depth: `num-complex`"), "{task}");
    let cargo = work.join("crate/Cargo.toml");
    assert!(std::fs::read_to_string(&cargo).unwrap().contains("num-traits = \"0.2\""));
    let body = |id: &str, code: &str| {
        let file = work.join(format!("crate/src/generated/{id}.rs"));
        let text = std::fs::read_to_string(&file).unwrap();
        let text = match text.lines().any(|l| l.starts_with("// why:")) {
            true => text,
            false => text.replacen("pub fn ", "// why: the test answers in Rust\npub fn ", 1),
        };
        let start = text.find("    todo!(").or_else(|| text.find("    // body")).unwrap();
        let end = text.rfind('}').unwrap();
        std::fs::write(&file, format!("{}    // body\n{code}\n{}", &text[..start], &text[end..])).unwrap();
    };
    body("wc__lines", "    BigInt::from(t.matches('\\n').count() + usize::from(!t.is_empty() && !t.ends_with('\\n')))");
    body("wc__shown", "    format!(\"{n}\\n\")");
    // A crate not listed: refused, the code built and locked without it.
    let base = std::fs::read_to_string(&cargo).unwrap();
    std::fs::write(&cargo, base.replace("[dependencies]\n", "[dependencies]\nitoa = \"1\"\n")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("locked  Wc::lines") && text.contains("locked  Wc::shown"), "{text}");
    assert!(text.contains("task    Cargo.toml: `itoa` (in `[dependencies]`) is not in mitra.toml's `[dependencies]`"), "{text}");
    // An allowed crate that brings a refused one.
    std::fs::write(&cargo, base.replace("[dependencies]\n", "[dependencies]\nnum = \"0.4\"\n")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Cargo.toml: `num-complex` is refused by mitra.toml, and the build has it through another crate"), "{text}");
    // Nothing refused, but the mandatory crate used nowhere.
    std::fs::write(&cargo, &base).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Cargo.toml: `num-traits` is mandatory in mitra.toml, and no function's code uses it yet"), "{text}");
    // Used: done, `Cargo.toml` accepted into the crate written and locked.
    body("wc__shown", "    let _zero: BigInt = num_traits::Zero::zero();\n    format!(\"{n}\\n\")");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(std::fs::read_to_string(project.join("gen/Cargo.toml")).unwrap().contains("num-traits = \"0.2\""));
    assert!(std::fs::read_to_string(project.join("gen/generate.lock")).unwrap().contains("Cargo.toml Cargo.toml "));
}

/// What the library writes reads values where they are (ouivibe's 31):
/// a field without copying its record, a list walked without copying
/// it, a method's receiver lent, and `any`, `all` and a first match stop
/// at the answer. It builds, and its facts hold.
#[test]
fn the_code_written_reads_in_place_and_stops_early() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("backlog");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("backlog.mitra"),
        "subject Backlog {
    record { items: [Intent] }

    subject Intent {
        record { id: i64, effort: i64 }
    }

    // Whether an intent of this id is in the backlog.
    fn has(self, id: i64) -> h: bool { self.items.any { x -> x.id == id } }

    // Whether every intent takes some effort.
    fn costed(self) -> c: bool { self.items.all { x -> x.effort > 0 } }

    // The first intent of this id.
    fn find(self, id: i64) -> f: Option<Intent> {
        self.items.fold(found: None) { x ->
            match found {
                Some(_f) => found,
                None => if x.id == id { Some(x) } else { None },
            }
        }
    }

    // The effort of the first intent of this id, 0 when none.
    fn effort_of(self, id: i64) -> e: i64 {
        match self.find(id) { Some(x) => x.effort, None => 0 }
    } where {
        fact (Backlog { items: [Intent { id: 1, effort: 3 }, Intent { id: 1, effort: 5 }] }, 1) -> 3;
        fact (Backlog { items: [] }, 1) -> 0;
    }

    fn main(args: [[~char]]) -> exit: Exit {
        let b = Backlog { items: [Intent { id: 1, effort: 3 }] };
        if has(b, 1) && costed(b) { Exit::Success } else { Exit::Failure(1) }
    }
}
",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "backlog.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    // Read in place: no copy of the list, nor of a number (clippy's
    // `clone_on_copy`); a literal start (`false ||`) left out.
    assert!(lib.contains("walk(&self.items).any(|x| x.id == id)"), "{lib}");
    assert!(lib.contains("walk(&self.items).all(|x| 0i64 < x.effort)"), "{lib}");
    assert!(lib.contains("for x in walk(&self.items) {\n            if carried.is_some() {\n                break;\n            }"), "{lib}");
    assert!(lib.contains("match self.find(id)"), "{lib}");
    assert!(!lib.contains("self.clone()"), "{lib}");
    let run = Command::new("cargo").current_dir(project.join("gen")).args(["test", "--quiet"]).output().unwrap();
    assert!(run.status.success(), "{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    let run = Command::new("cargo").current_dir(project.join("gen")).args(["run", "--quiet"]).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
}

/// Code tied to a function the model gives a body must give what the
/// body gives (ouivibe's 32): a tie-break the body decides, and no claim
/// states, is tested on the code, at lists of two records alike but for
/// their last field.
#[test]
fn tied_code_gives_what_the_body_gives() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tie-break");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("hand")).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("backlog.mitra"),
        "subject Backlog {
    subject Intent {
        record { id: i64, effort: i64 }
    }

    // The effort of the last intent of this id, 0 when none.
    fn effort(items: [Intent], id: i64) -> e: i64 {
        items.fold(e: 0) { x -> if x.id == id { x.effort } else { e } }
    } where {
        fact ([Intent { id: 1, effort: 3 }], 1) -> 3;
    }

    fn main(args: [[~char]]) -> exit: Exit {
        if effort([Intent { id: 1, effort: 3 }], 1) == 3 { Exit::Success } else { Exit::Failure(1) }
    }
}
",
    )
    .unwrap();
    let hand = |keeps: &str| {
        format!(
            "// mitra: implements Backlog::Intent\n#[derive(Clone, Debug, PartialEq)]\npub struct Intent {{\n    pub id: i64,\n    pub effort: i64,\n}}\n\n// mitra: implements Backlog::effort\npub fn effort(items: &[Intent], id: i64) -> i64 {{\n    items.iter(){keeps}.find(|x| x.id == id).map_or(0, |x| x.effort)\n}}\n"
        )
    };
    let generate = || {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "backlog.mitra", "--code", "hand", "--out", "gen"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    // The last match, as the body: it agrees.
    std::fs::write(project.join("hand/backlog.rs"), hand(".rev()")).unwrap();
    let (code, text) = generate();
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("linked  Backlog::effort: your code keeps its 1 facts and 0 claims, and gives what the model's body gives"), "{text}");
    // The first match: the facts hold, the body does not.
    std::fs::write(project.join("hand/backlog.rs"), hand("")).unwrap();
    let (code, text) = generate();
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G007]: your code for `Backlog::effort` breaks the body of the model"), "{text}");
    assert!(text.contains("left: your code; right: the model's body"), "{text}");
}

#[test]
fn a_form_the_emitter_does_not_write_is_refused_and_nothing_is_written() {
    let dir = std::env::temp_dir().join(format!("mitra-emit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(dir.join("m.mitra"), "subject P {\n    fn f(x: integer) -> y: bool { within(x, 1, 2) }\n}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&dir).args(["generate", "m.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("error[G004]: `P::f` holds `within`"), "{text}");
    assert!(!dir.join("gen").exists());
    std::fs::remove_dir_all(&dir).ok();
}

/// Code of the user's own library crate, as it is written: an enum and a
/// record of its own (taken, not written again), a method on `&self` and
/// functions taking `&str` and `&[T]` (lent), and the model's own
/// functions on its type (a trait, `LightModel`, since a type of
/// another crate takes no new methods).
#[test]
fn the_users_crate_is_called_as_it_is_written() {
    let project = std::env::temp_dir().join(format!("mitra-shop-{}", std::process::id()));
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("mitra.toml"), "[generate]\nname = \"shop-app\"\n").unwrap();
    std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"shop\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").unwrap();
    std::fs::write(
        project.join("src/lib.rs"),
        "// mitra: implements Color\n#[derive(Clone, Debug, PartialEq)]\npub enum Color { Red, Green }\n\n\
         // mitra: implements Light\n#[derive(Clone, Debug, PartialEq)]\npub struct Light { pub color: Color, pub label: String }\n\n\
         impl Light {\n    // mitra: implements Light::named\n    pub fn named(&self, prefix: &str) -> bool { self.label.starts_with(prefix) }\n}\n\n\
         // mitra: implements Light::shout\npub fn shout(words: &[String]) -> String { words.join(\" \").to_uppercase() }\n",
    )
    .unwrap();
    std::fs::write(
        project.join("src/shop.mitra"),
        "subject enum Color { Red, Green }\n\n\
         subject Light {\n    record { color: Color, label: [~char] }\n\
         \x20   fn named(self, prefix: [~char]) -> ok: bool where { claim holds: prefix != \"\" || ok; }\n\
         \x20   fn shout(words: [[~char]]) -> s: [~char] where { fact ([\"a\"]) -> \"A\"; }\n\
         \x20   fn green(self) -> g: Light { Light { color: Color::Green, label: self.label } }\n\
         \x20   fn main(args: [[~char]]) -> exit: Exit {\n\
         \x20       let l = Light { color: Color::Red, label: \"lamp\" }.green();\n\
         \x20       if l.named(\"la\") && l.color == Color::Green && shout(args) == \"A B\" { Exit::Success } else { Exit::Failure(1) }\n\
         \x20   }\n}\n",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "src/shop.mitra", "--code", "src", "--out", "app"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("app/src/lib.rs")).unwrap();
    assert!(lib.contains("pub use shop::Color;"), "{lib}");
    assert!(lib.contains("pub use shop::Light;"), "{lib}");
    assert!(lib.contains("pub trait LightModel {"), "{lib}");
    assert!(lib.contains("shop::shout(words)"), "{lib}");
    let target = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs-target");
    let built = Command::new("cargo").current_dir(project.join("app")).env("CARGO_TARGET_DIR", &target).args(["build", "--quiet"]).output().unwrap();
    assert!(built.status.success(), "{}\n{lib}", String::from_utf8_lossy(&built.stderr));
    let run = |args: &[&str]| Command::new(target.join("debug/shop-app")).args(args).status().unwrap().code();
    assert_eq!(run(&["a", "b"]), Some(0));
    assert_eq!(run(&["c"]), Some(1));
    std::fs::remove_dir_all(&project).ok();
}

/// Two tasks answered by bodies in Mitra of several lines each: each is
/// written into its own function (ouivibe's 57: the second landed on
/// another, by the line it had before the first moved it).
#[test]
fn bodies_of_several_lines_each_go_to_their_function() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("two-bodies");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("m.mitra"),
        "subject Twice {\n    // Twice what it is given.\n    fn double(x: integer) -> y: integer where {\n        fact (2) -> 4;\n    }\n\n    // Thrice what it is given: as the fn above does, once more.\n    fn triple(x: integer) -> y: integer where {\n        fact (2) -> 6;\n    }\n\n    // Four times.\n    fn quad(x: integer) -> y: integer where {\n        fact (2) -> 8;\n    }\n}\n",
    )
    .unwrap();
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    assert_eq!(generate(&[]).0, Some(3));
    for (id, body) in [("twice__double", "let a = x;\n    let b = x;\n    a + b"), ("twice__triple", "let a = x;\n    let b = x + x;\n    a + b"), ("twice__quad", "let a = x + x;\n    let b = a;\n    a + b")] {
        let file = project.join(format!(".mitra/generate/bodies/{id}.mitra"));
        let stub = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, stub.replace("    _\n", &format!("    {body}\n"))).unwrap();
    }
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("3 locked, 0 to write"), "{text}");
}

/// A task answered by a body in Mitra (the user's shape, 2026-12-19):
/// checked in the work model with every check of the model, compiled
/// when it holds, kept in the crate written (`DIR/model/ID.mitra`,
/// `generate.lock`). Rust instead of the form asked first says why.
/// `--clean` starts again from nothing.
#[test]
fn a_task_answered_in_mitra_is_checked_in_the_model() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("twice");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("m.mitra"),
        "subject Twice {\n    // Twice what it is given.\n    fn double(x: integer) -> y: integer where {\n        claim even: y % 2 == 0;\n        fact (2) -> 4;\n    }\n}\n",
    )
    .unwrap();
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = generate(&[]);
    assert_eq!(code, Some(3), "{text}");
    let body = project.join(".mitra/generate/bodies/twice__double.mitra");
    let stub = std::fs::read_to_string(&body).unwrap();
    assert!(stub.contains("fn double(x: integer) -> y: integer {\n    _\n}"), "{stub}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/twice__double.md")).unwrap();
    assert!(task.contains("as a body in Mitra, in "), "{task}");
    // Rust with no why: refused, said.
    let rust = project.join(".mitra/generate/crate/src/generated/twice__double.rs");
    let r = std::fs::read_to_string(&rust).unwrap();
    std::fs::write(&rust, r.replacen("    todo!(\"mitra generate: `Twice::double` is to be generated\")", "    x.clone() + x", 1)).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/twice__double.md")).unwrap();
    assert!(task.contains("say why it is in Rust on a line `// why: …`"), "{task}");
    // Rust, said why, that breaks the claim at a point: the claim's test.
    std::fs::write(&rust, r.replacen("pub fn ", "// why: the test answers in Rust\npub fn ", 1).replacen("    todo!(\"mitra generate: `Twice::double` is to be generated\")", "    if x == BigInt::from(3i64) {\n        BigInt::from(7i64)\n    } else {\n        x.clone() + x\n    }", 1)).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/twice__double.md")).unwrap();
    assert!(task.contains("claim `even` does not hold:") && task.contains("claim `even` at x = 3"), "{task}");
    std::fs::write(&rust, r).unwrap();
    // A wrong body: what the model's checks say of it.
    std::fs::write(&body, stub.replace("    _\n", "    x + 1\n")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Twice::double: failed its check"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/twice__double.md")).unwrap();
    assert!(task.contains("finding[A002]: fact 0: the body gives 3 at x = 2"), "{task}");
    assert!(task.contains("error[G003]"), "{task}");
    // Right: accepted, compiled, kept.
    std::fs::write(&body, stub.replace("    _\n", "    x + x\n")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Twice::double: its body in Mitra holds every check of the model, compiled"), "{text}");
    assert!(text.contains("(0 compiled, 0 linked, 1 generated: 1 locked, 0 to write, 0 failed their check)"), "{text}");
    let kept = std::fs::read_to_string(project.join("gen/model/twice__double.mitra")).unwrap();
    assert!(kept.contains("fn double(x: integer) -> y: integer {\n    x + x\n}"), "{kept}");
    assert!(std::fs::read_to_string(project.join("gen/generate.lock")).unwrap().contains("twice__double Twice::double "), "kept");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("x.clone() + x.clone()"), "{lib}");
    let work = std::fs::read_to_string(project.join(".mitra/generate/model/m.mitra")).unwrap();
    assert!(work.contains("fn double(x: integer) -> y: integer {\n    x + x\n} where {"), "{work}");
    assert!(!std::fs::read_to_string(project.join("m.mitra")).unwrap().contains("x + x"));
    // The accepted body overridden (as when a check refuses its Rust):
    // the Rust written is read, the body its oracle (ouivibe's 58: it was
    // "to write" for ever).
    let (code, text) = generate(&["--override", "Twice::double"]);
    assert_eq!(code, Some(3), "{text}");
    let written = std::fs::read_to_string(&rust).unwrap();
    let sig = written.lines().find(|l| l.starts_with("pub fn double")).unwrap().to_string();
    std::fs::write(&rust, format!("use crate::*;\n\n// why: the test overrides the body\n{sig}\n    x.clone() + x\n}}\n")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Twice::double: its code builds"), "{text}");
    assert!(text.contains("(0 compiled, 0 linked, 1 generated, 1 of them overridden: 1 locked"), "{text}");
    let (code, text) = generate(&["--compile", "Twice::double"]);
    assert_eq!(code, Some(0), "{text}");
    // The work folder deleted: the body is kept.
    std::fs::remove_dir_all(project.join(".mitra")).unwrap();
    let (code, text) = generate(&[]);
    assert_eq!(code, Some(0), "{text}");
    // `--clean`: from nothing.
    let (code, text) = generate(&["--clean"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(!project.join("gen/model").exists());
    assert!(text.contains("run `mitra generate m.mitra --out gen --continue`"), "{text}");
}

/// Once every function is written, the facts and claims of the functions
/// linked to the user's code run on it: kept, said; broken, refused
/// (G007), the code and the model disagree.
#[test]
fn linked_code_that_breaks_a_fact_is_refused() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-linked");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("hand")).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    opaque_lines(&root, &project);
    let hand = std::fs::read_to_string(root.join("examples/wc/hand/count.rs")).unwrap();
    std::fs::write(project.join("hand/count.rs"), &hand).unwrap();
    let generate = || {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "wc.mitra", "--code", "hand", "--out", "gen"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = generate();
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("linked  Wc::lines: your code keeps its 8 facts and 1 claims"), "{text}");
    // A last line without a newline is not counted: wrong.
    std::fs::write(project.join("hand/count.rs"), hand.replace("BigInt::from(newlines + usize::from(last))", "BigInt::from(newlines + 0 * usize::from(last))")).unwrap();
    let (code, text) = generate();
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G007]: your code for `Wc::lines` breaks its fact (\"a\") -> 1: fix the code, or the model"), "{text}");
    assert!(text.contains("tests of your linked code failed: the code disagrees with the model"), "{text}");
}

/// The user's code as it is often written (ouivibe's gaps 22 and 24): an
/// environment whose functions are in an impl of the user's trait
/// (`impl Network for Internet`), the contract tied to that trait, and an
/// enum a macro declares, tied by the comment above the macro's call.
/// Generate calls that code; nothing is left to generate.
#[test]
fn a_trait_impl_and_a_macro_enum_of_the_users_code_are_called() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("net");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("mitra.toml"), "[generate]\nname = \"net-app\"\n").unwrap();
    std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"net\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n").unwrap();
    std::fs::write(
        project.join("src/lib.rs"),
        "macro_rules! enumeration {\n    ($name:ident { $($v:ident),* }) => {\n        #[derive(Clone, Copy, Debug, PartialEq)]\n        pub enum $name { $($v),* }\n    };\n}\n\n\
         // mitra: implements Level\nenumeration! { Level { Low, High } }\n\n\
         // mitra: implements Network\npub trait Network {\n    fn post(&self, body: &str) -> bool;\n}\n\n\
         // mitra: implements Internet\n#[derive(Clone, Debug, Default, PartialEq)]\npub struct Internet {}\n\n\
         impl Network for Internet {\n    fn post(&self, body: &str) -> bool { !body.is_empty() }\n}\n\n\
         // mitra: implements Exit\n#[derive(Clone, Debug, PartialEq)]\npub enum Exit { Success, Failure(u8) }\n\n\
         // mitra: implements App::named\npub fn named(s: &str) -> bool { !s.is_empty() }\n\n\
         // mitra: implements App::highest\npub fn highest(levels: &[Level]) -> Level {\n    if levels.contains(&Level::High) { Level::High } else { Level::Low }\n}\n",
    )
    .unwrap();
    std::fs::write(
        project.join("src/net.mitra"),
        "contract Network {\n    fn post(self, body: [~char]) -> ok: bool;\n}\n\n\
         environment Internet {\n    record { }\n    impl Network {\n        fn post(self, body: [~char]) -> ok: bool;\n    }\n}\n\n\
         subject enum Level { Low, High }\n\n\
         subject App {\n    fn highest(levels: [Level]) -> l: Level where {\n        fact ([Level::Low, Level::High]) -> Level::High;\n    }\n\
         \x20   fn named(s: [~char]) -> ok: bool where {\n        fact (\"a\") -> true;\n        claim kept: ok == (s.len() > 0);\n    }\n\
         \x20   fn ping<N: Network>(net: N) -> ok: bool { net.post(\"ping\") }\n\
         \x20   fn main(args: [[~char]]) -> exit: Exit {\n        let net = Internet {};\n\
         \x20       if net.post(\"hi\") && ping(net) && highest([Level::Low, Level::High]) == Level::High { Exit::Success } else { Exit::Failure(1) }\n    }\n}\n",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "src/net.mitra", "--code", "src", "--out", "app"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    assert!(text.contains("0 generated"), "{text}");
    // Its facts and claims, tests of the user's code, lent as it takes.
    assert!(text.contains("linked  App::named: your code keeps its 1 facts and 1 claims"), "{text}");
    assert!(text.contains("linked  App::highest: your code keeps its 1 facts and 0 claims"), "{text}");
    let lib = std::fs::read_to_string(project.join("app/src/lib.rs")).unwrap();
    assert!(lib.contains("pub use net::Network;"), "{lib}");
    assert!(lib.contains("pub use net::Level;"), "{lib}");
    // std's `Exit` tied to the user's own: the user's, and `main` reads it.
    assert!(lib.contains("pub use net::Exit;"), "{lib}");
    let bin = std::fs::read_to_string(project.join("app/src/bin/net-app.rs")).unwrap();
    assert!(bin.contains("net_app::Exit::Failure(code) => std::process::ExitCode::from(code)"), "{bin}");
    // A name lent where it is, not copied to be lent.
    assert!(lib.contains("net::Internet::post(&net, \"hi\")"), "{lib}");
    assert!(lib.contains("let got = net::named(\"a\");"), "{lib}");
    // A method of the user's trait on a value bound by it: lent too.
    assert!(lib.contains("net.post(\"ping\")"), "{lib}");
    let target = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs-target");
    let built = Command::new("cargo").current_dir(project.join("app")).env("CARGO_TARGET_DIR", &target).args(["build", "--quiet"]).output().unwrap();
    assert!(built.status.success(), "{}\n{lib}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(Command::new(target.join("debug/net-app")).status().unwrap().code(), Some(0));
}

/// A record whose fields the model leaves open (`record;`) is a task
/// for its type (the user's target, 2026-12-19: generate writes all the
/// program uses, environments too): the agent writes the struct, the
/// functions of the environment beside it, and the program runs.
#[test]
fn an_open_record_is_a_type_to_write() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("open-record");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("app.mitra"),
        "// A greeter that asks the world the hour.\n\
         environment Hours {\n    record;\n    fn open() -> c: Hours;\n    // The hour now, 0 to 23.\n    fn hour(self) -> h: i64;\n}\n\n\
         subject Greet {\n    fn word(h: i64) -> w: [~char] { if h < 12 { \"morning\\n\" } else { \"evening\\n\" } }\n    \
         fn main(args: [[~char]]) -> e: Exit {\n        let c = Hours::open();\n        let io = Terminal {};\n        \
         match io.write(word(c.hour())) { Ok(_u) => Exit::Success, Err(_x) => Exit::Failure(1) }\n    }\n}\n",
    )
    .unwrap();
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "app.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    let (code, text) = generate(&[]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Hours: to write"), "{text}");
    let work = project.join(".mitra/generate");
    let task = std::fs::read_to_string(work.join("tasks/hours.md")).unwrap();
    assert!(task.contains("# Write the type `Hours`"), "{task}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("pub use generated::hours::Hours;"), "{lib}");
    let put = |id: &str, code: &str| std::fs::write(work.join(format!("crate/src/generated/{id}.rs")), format!("#[allow(unused_imports)]\nuse crate::*;\n\n{code}\n")).unwrap();
    put("hours", "#[derive(Clone, Debug, PartialEq)]\npub struct Hours {\n    pub hour: i64,\n}");
    put("hours__open", "pub fn open() -> Hours {\n    Hours { hour: 9 }\n}");
    put("hours__hour", "pub fn hour(this: &Hours) -> i64 {\n    this.hour\n}");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Hours: its type builds with the library"), "{text}");
    let target = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs-target");
    let run = Command::new("cargo").current_dir(project.join("gen")).env("CARGO_TARGET_DIR", &target).args(["run", "--quiet"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&run.stdout), "morning\n", "{}", String::from_utf8_lossy(&run.stderr));
}

/// A claim of a function taking `self` is a test of the code written,
/// at points of the part's record (`this` in the test): code that keeps
/// it is locked, code that breaks it fails its check.
#[test]
fn a_claim_of_a_method_is_a_test() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("method-claim");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("app.mitra"),
        "// A counter whose claim reads its own value.\nsubject Tally {\n    record { n: i64, cap: i64 }\n    // One more, never past the cap.\n    \
         fn bumped(self) -> m: i64 where {\n        claim kept: m <= self.cap || self.n > self.cap;\n    }\n    \
         fn main(args: [[~char]]) -> e: Exit {\n        let t = Tally { n: 1, cap: 3 };\n        if t.bumped() == 2 { Exit::Success } else { Exit::Failure(1) }\n    }\n}\n",
    )
    .unwrap();
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "app.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    assert_eq!(generate(&[]).0, Some(3));
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("let m = Tally::bumped(&this);"), "{lib}");
    assert!(lib.contains("m <= this.cap || this.cap < this.n"), "{lib}");
    let file = project.join(".mitra/generate/crate/src/generated/tally__bumped.rs");
    let put = |body: &str| std::fs::write(&file, format!("// why: the test answers in Rust\n#[allow(unused_imports)]\nuse crate::*;\n\npub fn bumped(this: &Tally) -> i64 {{\n    {body}\n}}\n")).unwrap();
    put("this.n.saturating_add(5)");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Tally::bumped: failed its check"), "{text}");
    put("if this.n < this.cap {\n        this.n + 1\n    } else {\n        this.n\n    }");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Tally::bumped: its code builds and keeps its 0 facts and 1 claims"), "{text}");
}

/// The tests of wc's evals block run on the crate written, each on the
/// world its block plays (`stub Terminal;`): the stub answers as the
/// givens say, the program's own `main` makes its `Terminal` and is
/// answered all the same (the user's choice, 2026-12-19: environments
/// swapped in tests, no signature changed). Code that writes the count
/// without its newline meets a call no given answers: G008.
#[test]
fn evals_run_on_the_code_written_with_their_world_stubbed() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-evals");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::copy(root.join("examples/wc/wc.mitra"), project.join("wc.mitra")).unwrap();
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "wc.mitra", "--out", "gen"]).args(extra).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    assert_eq!(generate(&[]).0, Some(3));
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("let _world = mitra_std::world::play(&[\"Terminal\"]);"), "{lib}");
    let file = project.join(".mitra/generate/crate/src/generated/wc__shown.rs");
    let put = |body: &str| std::fs::write(&file, format!("// why: the test answers in Rust\n#[allow(unused_imports)]\nuse crate::*;\n\npub fn shown(n: BigInt) -> String {{\n    {body}\n}}\n")).unwrap();
    put("format!(\"{n}\\n\")");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("evals   Wc::two_lines: its 1 rows hold on the code written, on the world its block plays"), "{text}");
    assert!(text.contains("evals   Wc::cannot_print: its 1 rows hold"), "{text}");
    // A scenario the code disagrees with: the stub answers no call that
    // writes "2\n" (the model's given says "2 lines\n").
    let model = std::fs::read_to_string(project.join("wc.mitra")).unwrap();
    std::fs::write(project.join("wc.mitra"), model.replacen("given Terminal::write(_, \"2\\n\")", "given Terminal::write(_, \"2 lines\\n\")", 1)).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G008]: the code written fails the evals test `Wc::two_lines` (two_lines row 1)"), "{text}");
    assert!(text.contains("no given answers the call Terminal::write"), "{text}");
}

/// examples/product: the shapes a real product holds together (a macro's
/// enum tied, tied records with linked methods and a body tested against
/// them, a Copy enum passed by value, records with `..`, the world as a
/// trait, a function a checker judges in a compose file), run through
/// the whole loop: generate, answer the tasks, `--continue`, the program
/// built and run.
#[test]
fn the_product_goes_through_the_whole_loop() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("product");
    let _ = std::fs::remove_dir_all(&project);
    copy_dir(&root.join("examples/product"), &project);
    let generate = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra"))
            .current_dir(&project)
            .args(["generate", "model/product.mitra", "--code", "src", "--store", "evidence/deploy.store", "--out", "gen"])
            .args(extra)
            .output()
            .unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    let (code, text) = generate(&[]);
    assert_eq!(code, Some(3), "{text}");
    // The port is the compose file's: no task, no note of code not found.
    assert!(!text.contains("Deploy::Webapp::port"), "{text}");
    for t in ["Product::banner", "Text", "Model"] {
        assert!(text.contains(&format!("task    {t}: to write")), "{t}: {text}");
    }
    let work = project.join(".mitra/generate/crate/src/generated");
    let put = |id: &str, code: &str| std::fs::write(work.join(format!("{id}.rs")), format!("#[allow(unused_imports)]\nuse crate::*;\n\n{code}\n")).unwrap();
    // Code the toolchain's checks refuse (mitra.toml's defaults: clippy
    // and fmt, the user's 2026-12-22): its task fails, with what the check
    // said; the rest is checked.
    put("product__banner", "// why: formatting is Rust's\npub fn banner(n: i64) -> String {\n    if n == 0 { String::from(\"nothing asked\\n\") } else { format!(\"{n} asked\\n\") }\n}");
    put("text", "#[derive(Clone, Debug, PartialEq)]\npub struct Text {\n    pub size: i64,\n    pub body: String,\n}");
    put("model", "#[derive(Clone, Debug, PartialEq)]\npub struct Model {\n    pub path: String,\n}");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("task    Product::banner: failed its check"), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/product__banner.md")).unwrap();
    assert!(task.contains("`cargo fmt --check` fails on it:"), "{task}");
    assert!(task.contains("Rust is held to the checks of `[toolchain.rust]`"), "{task}");
    put("product__banner", "// why: formatting is Rust's\npub fn banner(n: i64) -> String {\n    if n == 0 {\n        String::from(\"nothing asked\\n\")\n    } else {\n        format!(\"{n} asked\\n\")\n    }\n}");
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Product::banner: its code builds and keeps its 3 facts"), "{text}");
    assert!(text.contains("linked  Hooks::fresh: your code keeps its 2 facts and 0 claims, and gives what the model's body gives"), "{text}");
    assert!(text.contains("linked  Backlog::find: your code keeps its 2 facts"), "{text}");
    // The world tied to your code is not stood in for yet: said.
    assert!(text.contains("note: the evals test `Product::tells` is not run on the code: tells row 1: it stubs `Internet`, tied to your code"), "{text}");
    let target = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs-target");
    let built = Command::new("cargo").current_dir(project.join("gen")).env("CARGO_TARGET_DIR", &target).args(["build", "--quiet"]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(Command::new(target.join("debug/product")).status().unwrap().code(), Some(0));
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if name == ".mitra" || name == "target" || name == "gen" {
            continue;
        }
        match e.file_type().unwrap().is_dir() {
            true => copy_dir(&e.path(), &to.join(&name)),
            false => _ = std::fs::copy(e.path(), to.join(&name)).unwrap(),
        }
    }
}

/// Your code that disagrees with the model is yours to settle, said
/// before anything is written: a function tied with another number of
/// inputs or a number of another kind (G009), a record tied to a trait
/// (G010).
#[test]
fn code_that_disagrees_with_the_model_refuses_as_yours() {
    let project = std::env::temp_dir().join(format!("mitra-disagree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"tied\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    let generate = |model: &str, code: &str| {
        std::fs::write(project.join("m.mitra"), model).unwrap();
        std::fs::write(project.join("src/lib.rs"), code).unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--code", ".", "--out", "out"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let model = "subject Count {\n    fn more(n: i64) -> m: i64;\n}\n";
    let (code, text) = generate(model, "// mitra: implements Count::more\npub fn more(n: i64, by: i64) -> i64 { n + by }\n");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G009]: your code for `Count::more` at `src/lib.rs/more` takes 2 inputs, and the model's function 1"), "{text}");
    let model = "subject Count {\n    fn more(n: integer) -> m: integer;\n}\n";
    let (code, text) = generate(model, "// mitra: implements Count::more\npub fn more(n: i64) -> i64 { n + 1 }\n");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("takes `n` as `i64`, and the model's `integer` is any whole number"), "{text}");
    let model = "environment Coder {\n    record { .. }\n    fn work(self) -> n: i64;\n}\n";
    let (code, text) = generate(model, "// mitra: implements Coder\npub trait Coder {\n    // mitra: implements Coder::work\n    fn work(&self) -> i64;\n}\n");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G010]: `Coder` is a record of the model, and your code's `src/lib.rs/Coder` is a trait"), "{text}");
    assert!(!project.join("out").exists(), "nothing written");
    let _ = std::fs::remove_dir_all(&project);
}

/// An evals test tied to a test of your code (in its `#[cfg(test)]`
/// module) is that block's system side: your `cargo test` runs it, and
/// the crate written never calls it, which it could not see (ouivibe's
/// 43). The crate runs the block's test from the model instead.
#[test]
fn an_evals_test_tied_to_a_test_of_yours_is_not_called() {
    let project = std::env::temp_dir().join(format!("mitra-evals-tied-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"twice\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(
        project.join("m.mitra"),
        "subject Twice {\n    fn double(x: integer) -> y: integer { x + x }\n    evals doubled {\n        test four {\n            when let y = Twice::double(2);\n            then y == 4;\n        }\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        project.join("src/lib.rs"),
        "pub fn double(x: i64) -> i64 {\n    x + x\n}\n\n#[cfg(test)]\nmod tests {\n    // mitra: implements Twice::four\n    #[test]\n    fn four() {\n        assert_eq!(super::double(2), 4);\n    }\n}\n",
    )
    .unwrap();
    let out = project.join("out");
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--code", ".", "--out"]).arg(&out).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    let lib = std::fs::read_to_string(out.join("src/lib.rs")).unwrap();
    assert!(!lib.contains("tests::four"), "{lib}");
    let _ = std::fs::remove_dir_all(&project);
}

/// A function with a body overridden (`--override`): a task, its body the
/// oracle its code must agree with, the choice kept in `generate.lock`;
/// `--compile` gives it back (the user's, 2026-12-22).
#[test]
fn an_override_is_a_task_held_to_its_body() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("override");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("store.mitra"),
        "subject record Item { id: i64, text: [~char] }

subject Store {
    record { items: [Item] }

    // The latest item with this id.
    fn find(self, id: i64) -> v: Option<Item> {
        self.items.fold(f: None) { x -> if x.id == id { Some(x) } else { f } }
    }
}
",
    )
    .unwrap();
    let generate = |more: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "store.mitra", "--out", "gen"]).args(more).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    let (code, text) = generate(&[]);
    assert_eq!(code, Some(0), "{text}");
    let offered = std::fs::read_to_string(project.join(".mitra/generate/compiled.md")).unwrap();
    assert!(offered.contains("- `Store::find`: compiled (`--override Store::find`)"), "{offered}");
    let (code, text) = generate(&["--override", "Store::nothing"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("`--override Store::nothing` names no function compiled from its body"), "{text}");
    let (code, text) = generate(&["--override", "Store::*"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("1 generated, 1 of them overridden"), "{text}");
    assert!(text.contains("run `mitra generate store.mitra --out gen --continue`"), "{text}");
    assert!(std::fs::read_to_string(project.join("gen/generate.lock")).unwrap().contains("override Store::find\n"));
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/store__find.md")).unwrap();
    assert!(task.contains("# Override `Store::find`"), "{task}");
    assert!(task.contains("## The Rust Mitra compiles from it"), "{task}");
    assert!(task.contains("(`mitra_facts::store__find__body`)"), "{task}");
    let (_, plan) = {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "store.mitra", "--plan", "--out", "gen"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    assert!(plan.contains("Store::find  overridden: its code not written yet"), "{plan}");
    let file = project.join(".mitra/generate/crate/src/generated/store__find.rs");
    let answer = |keeps: &str, why: &str| {
        format!("{why}use crate::*;\n\npub fn find(this: &Store, id: i64) -> Option<Item> {{\n    this.items.iter(){keeps}.find(|x| x.id == id).cloned()\n}}\n")
    };
    // No `// why:`: refused.
    std::fs::write(&file, answer(".rev()", "")).unwrap();
    let (code, _) = generate(&["--continue"]);
    assert_eq!(code, Some(3));
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/store__find.md")).unwrap();
    assert!(task.contains("an override says why it is written instead of compiled"), "{task}");
    // The first match: the body keeps the last, at two items of one id.
    std::fs::write(&file, answer("", "// why: found from the end, cloned once\n")).unwrap();
    let (code, _) = generate(&["--continue"]);
    assert_eq!(code, Some(3));
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/store__find.md")).unwrap();
    assert!(task.contains("left: the code written; right: the model's body"), "{task}");
    // The last match: it agrees, and is locked.
    std::fs::write(&file, answer(".rev()", "// why: found from the end, cloned once\n")).unwrap();
    let (code, text) = generate(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("locked  Store::find"), "{text}");
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "store.mitra", "--plan", "--out", "gen"]).output().unwrap();
    assert!(String::from_utf8(o.stdout).unwrap().contains("Store::find  overridden: found from the end, cloned once"));
    // Given back: compiled again.
    let (code, text) = generate(&["--compile", "Store::find"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("(1 compiled, 0 linked, 0 generated"), "{text}");
    assert!(!std::fs::read_to_string(project.join("gen/generate.lock")).unwrap().contains("override"));
}

/// The Rust compiled from bodies reads as a person writes it (ouivibe's
/// compile report, 2026-12-22): the last match found from the end, a
/// carried value moved, `Copy` and `Eq` derived where they can be and
/// nothing `Copy` cloned, mitra-std's items imported by name, no
/// crate-level allow.
#[test]
fn compiled_bodies_read_as_written_by_hand() {
    let root = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rules");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::copy(root.join("examples/rules/rules.mitra"), project.join("rules.mitra")).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "rules.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("self.items.iter().rev().find(|x| x.id == id).cloned()"), "{lib}");
    assert!(lib.contains("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Level"), "{lib}");
    assert!(lib.contains("#[derive(Clone, Debug, PartialEq, Eq)]\npub struct Item"), "{lib}");
    assert!(lib.contains("Store::rank(*l)"), "{lib}");
    assert!(lib.contains("use mitra_std::walk;"), "{lib}");
    assert!(!lib.contains("#!["), "{lib}");
    assert!(!lib.contains(".clone()"), "{lib}");
    assert!(lib.contains("g.path == f.path"), "{lib}");
    assert!(lib.contains("pub fn highest(ls: &[Level]) -> i64"), "{lib}");
    // Patterns in patterns stay so.
    assert!(lib.contains("Err(Refusal::Right(l)) => Some(*l)"), "{lib}");
    assert!(lib.contains("Err(Refusal::Right(Level::ReadOnly)) => 60"), "{lib}");
    assert!(lib.contains("Err(Refusal::Held(File { path })) => match &last"), "{lib}");
    // A `match` that is `Option::map` (clippy's `manual_map`), and the
    // model's eight inputs allowed as they are (`too_many_arguments`).
    assert!(lib.contains("self.find(id).map(|x| x.version)"), "{lib}");
    assert!(lib.contains("#[allow(clippy::too_many_arguments)] // the model's signature\n    fn pair("), "{lib}");
    // What Mitra wrote is tied to the model, as code by hand is: every
    // item both ways (gap 48). Generate again, reading the folder it
    // wrote in: its own ties are not code of yours to link.
    assert!(lib.contains("// mitra: implements Store::version\n    pub fn version("), "{lib}");
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["ties", "rules.mitra", "--code", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.contains("model to code: 16 of 16 items tied (100%)\ncode to model: 16 of 16 items tied (100%)"), "{text}");
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "rules.mitra", "--code", ".", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    assert!(text.contains("9 compiled, 0 linked"), "{text}");
}

/// `[generate.attributes]`: Rust attributes on one type or field written
/// (ouivibe's 63); one naming nothing written refuses (G014).
#[test]
fn attributes_go_on_the_type_or_field_named() {
    let root = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("view");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::copy(root.join("examples/view/view.mitra"), project.join("view.mitra")).unwrap();
    let toml = std::fs::read_to_string(root.join("examples/view/mitra.toml")).unwrap();
    std::fs::write(project.join("mitra.toml"), &toml).unwrap();
    let run = || {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "view.mitra", "--out", "gen"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = run();
    assert_eq!(code, Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("    #[serde(skip_serializing, default)]\n    pub token_hash: String,"), "{lib}");
    assert!(lib.contains("    #[serde(flatten)]\n    pub intent: Intent,"), "{lib}");
    assert!(lib.contains("serde::Deserialize, Default)]\npub struct Intent"), "{lib}");
    std::fs::write(project.join("mitra.toml"), toml + "\"Pairing::secret\" = [\"serde(skip)\"]\n").unwrap();
    let (code, text) = run();
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G014]: `[generate.attributes]` gives `Pairing::secret` attributes, and the crate writes no type or field `Pairing::secret`"), "{text}");
}

/// Your crate built on the one written (examples/built-on): the evals
/// its tests play live make the crate written depend on nothing of yours
/// (ouivibe's 65), your tests see its types (`observe`), and its own
/// tests print what they measure, so that explain has the cases of each
/// claim measured on the system (66).
#[test]
fn your_crate_is_built_on_the_one_written() {
    let root = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("built-on");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("src")).unwrap();
    for file in ["model.mitra", "mitra.toml", "src/lib.rs"] {
        std::fs::copy(root.join("examples/built-on").join(file), project.join(file)).unwrap();
    }
    let toml = std::fs::read_to_string(root.join("examples/built-on/Cargo.toml")).unwrap();
    std::fs::write(project.join("Cargo.toml"), toml.replace("../../rust", &root.join("rust").display().to_string())).unwrap();
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(args).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = run(&["generate", "model.mitra", "--code", ".", "--out", "generated"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("compiled 4 functions: the Rust written keeps their 1 facts and 5 claims\n"), "{text}");
    assert!(text.contains("note: the evals test `Access::let_in` is not run on the code: it plays `House` live: the tests of your code run it"), "{text}");
    let manifest = std::fs::read_to_string(project.join("generated/Cargo.toml")).unwrap();
    assert!(!manifest.contains("built-on"), "{manifest}");
    assert!(manifest.contains("observe = [\"dep:mitra\", \"mitra-std/observe\"]"), "{manifest}");
    // Both crates' tests run, each value read at its type: enums with
    // named fields, lists of records, a rational and a char.
    let (_, text) = run(&["explain", "model.mitra", "--code", "."]);
    assert!(text.contains(", generated: 7 tests, 7 passed, 0 failed"), "{text}");
    assert!(text.contains("0 contradicted"), "{text}");
    assert!(text.contains("; 0 findings"), "{text}");
    assert!(text.contains("Access::opens::owner (system: explained; check, mc; 3 of 3 cases measured on the system)"), "{text}");
    assert!(text.contains("Access::share::shown (system: explained; check, mc; 2 of 2 cases measured on the system)"), "{text}");
}

/// `[generate.crates.KEY]`: one command writes the default crate and
/// each listed one, each with its own name, folder and work folder
/// (ouivibe's 46).
#[test]
fn mitra_toml_lists_more_crates() {
    let root = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("two-crates");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("core")).unwrap();
    std::fs::copy(root.join("examples/rules/rules.mitra"), project.join("core/rules.mitra")).unwrap();
    std::fs::write(project.join("app.mitra"), "subject App {\n    fn main(args: [[~char]]) -> e: Exit { Exit::Success }\n}\n").unwrap();
    std::fs::write(project.join("mitra.toml"), "[generate.crates.rules]\nmodel = \"core/rules.mitra\"\nout = \"gen/rules\"\nname = \"app-rules\"\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "app.mitra", "--out", "gen/app"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    assert!(text.contains("generate: the crate `rules` of mitra.toml (core/rules.mitra into gen/rules)"), "{text}");
    assert!(text.contains("the rlib library `app_rules` and no program (9 compiled"), "{text}");
    assert!(project.join("gen/app/src/bin").exists() && project.join("gen/rules/generate.lock").exists());
    assert!(project.join(".mitra/generate-rules").exists());
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "core/rules.mitra", "--crate", "other"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(1), "{text}");
    assert!(text.contains("`--crate other` names no crate of mitra.toml's `[generate.crates]`; it has `rules`"), "{text}");
}

/// A program built on a crate of `[generate.crates]` uses its types and
/// its functions, and so does the code of yours it runs: no type is
/// written twice, and the two build together (ouivibe's 68).
#[test]
fn a_program_uses_the_crate_already_written() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shared");
    let _ = std::fs::remove_dir_all(&project);
    copy_dir(&std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/shared")), &project);
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "model/app.mitra", "--code", "web", "--out", "gen/app"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    assert!(text.contains("the rlib library `app_rules` and no program (4 compiled"), "{text}");
    assert!(text.contains("the program `app` (3 compiled, 0 linked, 4 of the crates it is built on, 0 generated"), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/app/src/lib.rs")).unwrap();
    for theirs in ["Level", "Plan", "Judged", "Plans", "Counter"] {
        assert!(lib.contains(&format!("pub use app_rules::{theirs};")), "{theirs}: {lib}");
        assert!(!lib.contains(&format!("struct {theirs} ")) && !lib.contains(&format!("enum {theirs} ")), "{theirs}: {lib}");
    }
    // Your `web`, on the rules' types, and the program's are one.
    let run = Command::new("cargo").current_dir(project.join("gen/app")).args(["run", "-q"]).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8(run.stdout).unwrap(), "accepted: true\n");
}

/// A crate the program is built on comes first: the program waits while a
/// function of it is to write, `--continue` goes through both, and what
/// was accepted there is no task here: an opaque type, a contract's
/// method, a labelled result, and a part the program adds a function to.
/// An evals test is lent the texts and lists it takes, and two nested
/// parts of one name are written with their whole path.
#[test]
fn a_program_waits_for_the_crate_it_is_built_on() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shared-tasks");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("model")).unwrap();
    std::fs::write(project.join("mitra.toml"), r#"[generate]
name = "app"
observe = true
[generate.attributes]
"Plan::target" = ["allow(dead_code)"]
[generate.crates.rules]
model = "model/core.mitra"
out = "gen/rules"
name = "app-rules"
"#).unwrap();
    std::fs::write(project.join("model/core.mitra"), r#"subject enum Level { Low, High(i64) }
subject record Plan { target: i64, steps: [i64], level: Level }
subject record Verdict { ok: bool, why: [~char] }
environment Disk {
    record { .. }
    fn read(self, n: i64) -> r: i64;
}
contract Judge { fn weigh(self, n: i64) -> w: i64; }
subject Rules {
    fn small(n: i64) -> b: bool { n < 10 }
    fn judge(p: Plan) -> v: Verdict where {
        claim small_ok: !small(p.target) || v.ok;
    }
    fn both(a: i64, b: i64) -> r: (low: i64, count: i64) { (low: if a < b { a } else { b }, count: a) }
}
subject Counter {
    record { n: i64 }
    impl Judge { fn weigh(self, n: i64) -> w: i64 { if self.n < n { self.n } else { n } } }
    fn next(self) -> c: Counter where { claim up: c.n > self.n || self.n > 100; }
    fn zero(self) -> z: bool { self.n == 0 }
    evals counts {
        test zeros for (n: i64, want: bool) in [(0, true), (3, false)] {
            when let r = Counter { n: n }.zero();
            then r == want;
        }
    }
}
"#).unwrap();
    std::fs::write(project.join("model/app.mitra"), r#"subject North { subject Door { fn open(n: i64) -> b: bool { n > 0 } } }
subject South { subject Door { fn open(n: i64) -> b: bool { n < 0 } } }
subject record Shown { a: i64, plan: Plan }
subject Rules {
    fn extra(n: i64) -> b: bool { small(n) && n > 2 }
}
subject App {
    use Plan from "core.mitra";
    use Verdict from "core.mitra";
    use Level from "core.mitra";
    use Rules;
    use Counter from "core.mitra";
    use Disk from "core.mitra";
    fn plan(n: i64) -> p: Plan { Plan { target: n, steps: [n], level: Level::High(n) } }
    fn low(a: i64) -> r: (low: i64, count: i64) { Rules::both(a, 3) }
    fn shown(p: Plan) -> s: Shown { Shown { a: low(p.target).low, plan: p } }
    fn run(n: i64) -> v: Verdict { if later(Counter { n: n }) || Rules::extra(n) { Verdict { ok: false, why: "zero" } } else { Rules::judge(plan(n)) } }
    fn later(c: Counter) -> z: bool { c.next().zero() || c.weigh(3) == 7 }
    fn load(d: Disk) -> n: i64 { d.read(4) }
    fn main(args: [[~char]]) -> e: Exit { if run(1).ok { Exit::Success } else { Exit::Failure(1) } }
    evals runs {
        test ran for (n: i64, want: bool) in [(5, false)] {
            when let r = App::run(n);
            then r.ok == want;
        }
        test why for (n: i64, want: [~char], steps: [i64]) in [(5, "zero", [5])] {
            when let r = App::run(n);
            then r.why == want && plan(n).steps == steps;
        }
    }
}
"#).unwrap();
    let run = |more: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "model/app.mitra", "--out", "gen/app"]).args(more).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = run(&[]);
    assert_eq!(code, Some(3), "{text}");
    assert!(text.contains("generate: `model/app.mitra` is not written yet: it is built on the crate `rules` (gen/rules), which comes first"), "{text}");
    assert!(!project.join("gen/app").exists(), "{text}");
    let written = project.join(".mitra/generate-rules/crate/src/generated");
    std::fs::write(written.join("counter__next.rs"), "// why: a test of Rust answers.\nuse crate::*;\n\npub fn next(this: &Counter) -> Counter {\n    Counter { n: this.n.saturating_add(1) }\n}\n").unwrap();
    std::fs::write(written.join("disk.rs"), "#[derive(Clone, Debug, PartialEq)]\npub struct Disk {\n    pub path: String,\n}\n").unwrap();
    std::fs::write(written.join("disk__read.rs"), "use crate::*;\n\npub fn read(this: &Disk, n: i64) -> i64 {\n    n + i64::try_from(this.path.len()).unwrap_or(0)\n}\n").unwrap();
    let judge = project.join(".mitra/generate-rules/bodies/rules__judge.mitra");
    let asked = std::fs::read_to_string(&judge).unwrap();
    std::fs::write(&judge, asked.replace("\n    _\n", "\n    Verdict { ok: true, why: \"fine\" }\n")).unwrap();
    let (code, text) = run(&["--continue"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("task "), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/app/src/lib.rs")).unwrap();
    for theirs in ["Level", "Plan", "Verdict", "Rules", "Counter", "Disk"] {
        assert!(lib.contains(&format!("pub use app_rules::{theirs};")), "{theirs}: {lib}");
    }
    let test = Command::new("cargo").current_dir(project.join("gen/app")).args(["test", "-q", "--features", "observe"]).output().unwrap();
    assert!(test.status.success(), "{}{}", String::from_utf8_lossy(&test.stdout), String::from_utf8_lossy(&test.stderr));
}

/// Of the crates listed, one built on another comes after it whatever
/// mitra.toml's order, and takes the part they share from it.
#[test]
fn crates_of_one_part_are_written_in_their_order() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shared-order");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    let write = |name: &str, text: &str| std::fs::write(project.join(name), text).unwrap();
    write("base.mitra", "subject record Id(i64)\n");
    write("one.mitra", "subject One {\n    use Id from \"base.mitra\";\n    fn first() -> i: Id { Id(1) }\n}\n");
    write("two.mitra", "subject Two {\n    use Id from \"base.mitra\";\n    use One from \"one.mitra\";\n    fn pick(b: bool) -> i: Id { if b { One::first() } else { Id(2) } }\n}\n");
    write("app.mitra", "subject App {\n    use Two from \"two.mitra\";\n    use Id from \"base.mitra\";\n    fn main(args: [[~char]]) -> e: Exit { if Two::pick(true) == Id(1) { Exit::Success } else { Exit::Failure(1) } }\n}\n");
    let listed = |key: &str| format!("[generate.crates.{key}]\nmodel = \"{key}.mitra\"\nout = \"gen/{key}\"\n");
    write("mitra.toml", &format!("[generate]\nname = \"app\"\n{}{}", listed("two"), listed("one")));
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(args).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = run(&["generate", "app.mitra", "--out", "gen/app"]);
    assert_eq!(code, Some(0), "{text}");
    let at = |what: &str| text.find(what).unwrap_or_else(|| panic!("no `{what}`: {text}"));
    assert!(at("the crate `one` of mitra.toml") < at("the crate `two` of mitra.toml"), "{text}");
    let two = std::fs::read_to_string(project.join("gen/two/src/lib.rs")).unwrap();
    assert!(two.contains("pub use one::Id;") && two.contains("pub use one::One;"), "{two}");
}

/// A record holding records, lists of them and enums deeper than the
/// points go still has points: its least values there. A claim on a
/// function taking it is a test, not "not run yet" (ouivibe's 49).
#[test]
fn a_record_of_records_has_points() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("deep-points");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("b.mitra"),
        "subject enum Holder { Nobody, Agent(i64) }\nsubject record Lease { holder: Holder, until: i64 }\nsubject record Item { id: i64, lease: Lease }\n\nsubject Backlog {\n    record { items: [Item], lease: Lease, next: i64 }\n\n    // How many items the backlog holds.\n    fn count(self) -> n: i64 where {\n        claim never_negative: n >= 0;\n    }\n}\n",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "b.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(3), "{text}");
    let task = std::fs::read_to_string(project.join(".mitra/generate/tasks/backlog__count.md")).unwrap();
    assert!(task.contains("`mitra_facts::backlog__count__claim_never_negative`"), "{task}");
    assert!(!task.contains("not run yet"), "{task}");
    // What binds is said; comments are guidance, never parsed (ouivibe's 52).
    assert!(task.contains("What binds the code is the model's facts, claims and evals, each checked; its comments guide you and are checked by nothing."), "{task}");
}

/// `[generate] prove = true`: the claims Verus reads are its `ensures` on
/// the Rust compiled, which builds and passes the checks as ordinary Rust;
/// each claim left out is said with why (the user's go, 2026-12-23). A
/// prover that answers as Verus does stands in for it here: what it proves
/// is said, what it does not is a warning (G016) and takes with it what
/// stands on it; one that does not run refuses (G017).
#[test]
fn verus_is_asked_the_claims_it_reads() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("prove");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("m.mitra"),
        "subject enum State { Unknown, Known }
subject record Bag { items: [i64], state: State }
subject Rule {
    fn sure(s: State) -> b: bool { match s { State::Unknown => false, State::Known => true } }
    fn and(x: State, y: State) -> z: State { if x == State::Known { y } else { x } } where {
        claim both: sure(z) == (sure(x) && sure(y));
    }
    fn full(s: State, b: Bag) -> r: bool { sure(and(s, b.state)) && b.items.len() != 0 } where {
        claim items: !r || 0 < b.items.len();
    }
}
subject Lists {
    fn last(xs: [i64], other: i64) -> n: i64 { if xs.len() == 0 { other } else { xs[xs.len() - 1] } } where {
        claim end: xs.len() == 0 || n == xs[xs.len() - 1];
        claim one: xs.len() == 0 || xs.any { x -> x == n };
    }
    fn size(xs: [i64]) -> n: i64 { i64::narrow(xs.len()) } where {
        claim exact: n as integer == xs.len();
    }
    fn top(xs: [i64]) -> m: i64 { xs.fold(m: 0) { x -> if x > m { x } else { m } } } where {
        claim least: m >= 0;
    }
    fn bare(t: [~char]) -> b: bool { t.len() == 0 } where {
        claim none: b == (t.len() == 0);
    }
    fn up(n: i64) -> m: i64 { if n < 9 { n + 1 } else { n } } where {
        claim more: n >= 9 || m == n + 1;
        claim grows: m as integer >= n as integer;
    }
}
",
    )
    .unwrap();
    let run = || {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--out", "gen"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let toml = |dependencies: &str, prove: &str| std::fs::write(project.join("mitra.toml"), format!("[generate]\nprove = true\n[dependencies]\n{dependencies}\n[toolchain.rust]\nprove = {prove}\n")).unwrap();
    toml("", "[\"sh\", \"../verus.sh\"]");
    let (code, text) = run();
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G017]: `[generate] prove` asks Verus to prove the crate written, and `vstd`, Verus's library, is not in mitra.toml's `[dependencies]`"), "{text}");

    let vstd = "vstd = \"=0.0.0-2026-12-20-0236\"";
    toml(vstd, "[\"no-such-prover\"]");
    let (code, text) = run();
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G017]: cannot run `no-such-prover`"), "{text}");

    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    for said in [
        "use vstd::prelude::*;\n",
        "// mitra: implements State\n#[verus_verify]\n#[derive(Clone, Copy, Debug, PartialEq, Eq, Structural)]\npub enum State",
        "#[verus_verify]\n#[derive(Clone, Debug, PartialEq, Eq)]\npub struct Bag",
        "    #[verus_spec(z => ensures\n        z == rule__and(x, y), // what its body gives\n        rule__sure(z) == (rule__sure(x) && rule__sure(y)), // claim `both`\n    )]\n    pub fn and(",
        "!r || 0 < b.items@.len(), // claim `items`",
        "xs@.len() == 0 || n == xs@[xs@.len() - 1], // claim `end`",
        "== n), // claim `one`",
        "(n as int) == xs@.len(), // claim `exact`",
        "        proof! { length_fits_i64(xs); }\n        i64::try_from(xs.len())",
        "pub axiom fn length_fits_i64(xs: &[i64])\n    ensures xs@.len() * 8 <= isize::MAX;",
        "pub open spec fn rule__sure(s: State) -> bool {\n    match s { State::Unknown => false, State::Known => true }\n}",
        // What Verus is not asked is in an `impl` it does not read.
        "}\n\nimpl Lists {\n    // mitra: implements Lists::top\n    pub fn top(",
    ] {
        assert!(lib.contains(said), "{said}: {lib}");
    }
    let left = std::fs::read_to_string(project.join(".mitra/generate/proofs.md")).unwrap();
    for said in [
        "- `Lists::top`, claim `least`: its body has a loop: Verus asks what each turn keeps\n",
        "- `Lists::bare`, claim `none`: a value of `[~char]`, which Verus cannot compute with as Mitra writes it\n",
        "- `Lists::up`, claim `more`: it computes on machine integers,",
    ] {
        assert!(left.contains(said), "{said}: {left}");
    }
    let cargo = std::fs::read_to_string(project.join("gen/Cargo.toml")).unwrap();
    assert!(cargo.contains("[package.metadata.verus]\nverify = true\n") && cargo.contains(vstd), "{cargo}");

    // As Verus reports: `and` not proved, so neither is `full`, on it.
    let line = 1 + lib.lines().position(|l| l.contains("claim `both`")).unwrap();
    let of = |name: &str, ok: bool| format!("{{\"def-path\": \"{name}\", \"success\": {ok}}}");
    let functions = [of("Rule::sure", true), of("Rule::and", false), of("Rule::full", true), of("Lists::last", true), of("Lists::size", true), of("Lists::up", true)];
    std::fs::write(
        project.join("verus.sh"),
        format!(
            "cat >&2 <<'END'\nerror: postcondition not satisfied\n  --> src/lib.rs:{line}:9\n\nEND\ncat <<'END'\n{{\n  \"func-details\": {{}},\n  \"verification-results\": {{\"encountered-vir-error\": false, \"verified\": 5, \"errors\": 1}},\n  \"times-ms\": {{\"smt\": {{\"smt-run-module-times\": [{{\"function-breakdown\": [{}]}}]}}}}\n}}\nEND\nexit 1\n",
            functions.join(", ")
        ),
    )
    .unwrap();
    toml(vstd, "[\"sh\", \"../verus.sh\"]");
    let (code, text) = run();
    assert_eq!(code, Some(0), "{text}");
    for said in [
        "proved  Lists::last: `end`, `one`, for every input\n",
        "proved  Lists::size: `exact`, for every input\n",
        "warning[G016]: Verus does not prove `Rule::and`: `both`. The code may be wrong, or Verus may lack a hint: still only tested\n\nerror: postcondition not satisfied\n",
        "warning[G016]: `items` of `Rule::full` would be proved if `Rule::and` were, which it calls: still only tested\n",
        "proved  4 claims on the Rust written, 2 not proved; 3 are not asked, each with why: ",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }

    // explain counts what is proved now, of the code and claims as they
    // are; the rest it says, and holds against no claim. (tests/real.rs
    // plays the same on the real Verus.)
    let explain = |more: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["explain", "m.mitra", "--code", "gen"]).args(more).output().unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    let proved = |text: &str| -> Vec<String> { text.lines().filter(|l| l.starts_with("explained ") && l.contains("machine:verus")).map(|l| l.split_whitespace().find(|w| w.contains("::")).unwrap().to_string()).collect() };
    let text = explain(&[]);
    assert_eq!(proved(&text), ["Lists::last::end", "Lists::last::one", "Lists::size::exact", "Lists::up::grows"], "{text}");
    for said in [
        "` in gen: 4 claims proved on the code, 2 not proved\n",
        "finding[G016]: Verus does not prove `Rule::and`: `both`. The code may be wrong, or Verus may lack a hint: it counts neither for nor against\n\nerror: postcondition not satisfied",
        "finding[G016]: `items` of `Rule::full` would be proved if `Rule::and` were, which it calls: not counted\n --> gen/src/lib.rs:",
        "ladder: clean, tested: 1 proof failed, consistent, ",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }
    // No one is asked to review a proof: Mitra wrote what Verus reads.
    assert!(!text.contains("shows `Lists::"), "{text}");
    let text = explain(&["--no-test"]);
    assert!(proved(&text).is_empty() && text.contains("`--no-test`: the proofs of gen are not run, and count for nothing\n"), "{text}");

    // A claim, then a function a claim reads, says something else.
    let model = std::fs::read_to_string(project.join("m.mitra")).unwrap();
    std::fs::write(project.join("m.mitra"), model.replace("claim end: xs.len() == 0 ||", "claim end: xs.len() < 1 ||")).unwrap();
    let text = explain(&[]);
    assert_eq!(proved(&text), ["Lists::last::one", "Lists::size::exact", "Lists::up::grows"], "{text}");
    assert!(text.contains("finding[R021]: Verus proves `Lists::last::end` as it was when the code was written, and the model says something else now"), "{text}");
    std::fs::write(project.join("m.mitra"), &model).unwrap();

    // The code edited by hand: none of its proofs counts.
    std::fs::write(project.join("gen/src/lib.rs"), format!("{lib}\n// mine\n")).unwrap();
    let text = explain(&[]);
    assert!(proved(&text).is_empty() && text.contains("finding[R021]: the code changed since `mitra generate` wrote it for Verus, so none of its proofs counts"), "{text}");
    std::fs::write(project.join("gen/src/lib.rs"), &lib).unwrap();

    // The prover gone: said, and the ladder waits on it.
    toml(vstd, "[\"no-such-prover\"]");
    let text = explain(&[]);
    assert!(proved(&text).is_empty() && text.contains("finding[G017]: no proof counts: cannot run `no-such-prover`") && text.contains("tested: the prover did not run, "), "{text}");
}

/// What Mitra compiles is evidence of its tie: explain takes the
/// compiler's word, with no test run, until the code or the body changes.
/// A body an agent wrote for an open function is not the model's, and code
/// written instead of compiled has no such word.
#[test]
fn compiled_code_is_evidence_until_it_changes() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compiled-evidence");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    let model = "subject enum Who { Owner, Guest, Stranger }

subject Door {
    fn pick<T>(a: T, b: T, first: bool) -> r: T { if first { a } else { b } } where {
        claim one_of: r == a || r == b;
    }
    fn known(w: Who) -> k: bool where {
        claim owner: w != Who::Owner || k;
    }
    fn opens(w: Who) -> o: bool { pick(true, false, w != Who::Stranger) } where {
        claim stranger: w != Who::Stranger || !o;
    }
}
";
    std::fs::write(project.join("m.mitra"), model).unwrap();
    let mitra = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(args).output().unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    let lock = || std::fs::read_to_string(project.join("gen/generate.lock")).unwrap();
    let compiled = || lock().lines().filter_map(|l| Some(l.strip_prefix("compiled ")?.split(' ').next()?.to_string())).collect::<Vec<_>>();
    let explain = || mitra(&["explain", "m.mitra", "--code", "gen", "--no-test"]);
    let line = |text: &str, at: &str| text.lines().find(|l| l.contains(&format!(" {at} "))).unwrap_or_else(|| panic!("{at}: {text}")).to_string();

    // A function is left to write: nothing is said yet.
    mitra(&["generate", "m.mitra", "--out", "gen"]);
    assert!(compiled().is_empty(), "{}", lock());
    let body = project.join(".mitra/generate/bodies/door__known.mitra");
    let task = std::fs::read_to_string(&body).unwrap();
    std::fs::write(&body, task.replace("\n    _\n", "\n    w == Who::Owner\n")).unwrap();
    let text = mitra(&["generate", "m.mitra", "--out", "gen", "--continue"]);
    assert_eq!(compiled(), ["Door::opens", "Door::pick"], "{text}");

    let text = explain();
    assert!(text.contains("compiled by Mitra 0.0.0 in gen: 2 functions, their code as it wrote it\n"), "{text}");
    for at in ["Door::opens::stranger", "Door::pick::one_of"] {
        assert!(line(&text, at).starts_with("explained firm ") && line(&text, at).contains("machine:mitra-compile"), "{text}");
    }
    assert!(line(&text, "Door::known::owner").starts_with("unsupported "), "{text}");
    assert!(!text.contains("X017") && !text.contains("error["), "{text}");

    // The body changed in the model, then the code by hand.
    std::fs::write(project.join("m.mitra"), model.replace("w != Who::Stranger) }", "w == Who::Owner) }")).unwrap();
    let text = explain();
    assert!(text.contains("finding[R021]: Mitra compiled `Door::opens` as the model was then"), "{text}");
    assert!(line(&text, "Door::opens::stranger").starts_with("unsupported ") && line(&text, "Door::pick::one_of").starts_with("explained "), "{text}");
    std::fs::write(project.join("m.mitra"), model).unwrap();
    let file = project.join("gen/src/lib.rs");
    let lib = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{lib}\n// mine\n")).unwrap();
    let text = explain();
    assert!(text.contains("finding[R021]: the code changed since Mitra compiled it"), "{text}");
    assert!(!text.contains("machine:mitra-compile"), "{text}");
    std::fs::write(&file, &lib).unwrap();

    // Overridden and written by someone: its own evidence only.
    mitra(&["generate", "m.mitra", "--out", "gen", "--override", "Door::opens"]);
    let file = project.join(".mitra/generate/crate/src/generated/door__opens.rs");
    std::fs::write(&file, "// why: a match reads better\nuse crate::*;\n\npub fn opens(w: Who) -> bool {\n    matches!(w, Who::Owner | Who::Guest)\n}\n").unwrap();
    let text = mitra(&["generate", "m.mitra", "--out", "gen", "--continue"]);
    assert_eq!(compiled(), ["Door::pick"], "{text}\n{}", std::fs::read_to_string(&file).unwrap());
    assert!(line(&explain(), "Door::opens::stranger").starts_with("unsupported "));
}

/// `[generate] derives` puts its macros on every type written, the
/// crates they come from allowed by mitra.toml (ouivibe's gap 56).
#[test]
fn every_type_written_takes_the_derives_asked() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("derives");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("tally.mitra"),
        "subject enum Kind { Open, Shut }\n\nsubject Tally {\n    record { count: integer, kind: Kind }\n\n    fn more(self) -> t: Tally {\n        Tally { count: self.count + 1, kind: self.kind }\n    }\n}\n",
    )
    .unwrap();
    let derives = "[generate]\nderives = [\"serde::Serialize\", \"serde::Deserialize\", \"Hash\"]\n";
    std::fs::write(project.join("mitra.toml"), derives).unwrap();
    let run = || {
        let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "tally.mitra", "--out", "gen"]).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap())
    };
    let (code, text) = run();
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("error[G013]: `[generate] derives` asks `serde::Serialize` of every type written, and `serde` is not in mitra.toml's `[dependencies]`"), "{text}");
    std::fs::write(project.join("mitra.toml"), format!("[dependencies]\nserde = \"1\"\n\n{derives}")).unwrap();
    let (code, text) = run();
    assert_eq!(code, Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Hash)]\npub struct Tally"), "{lib}");
    assert!(lib.contains("serde::Deserialize, Hash)]\npub enum Kind"), "{lib}");
    // `integer` is mitra-std's BigInt: serde's feature of it is on.
    let cargo = std::fs::read_to_string(project.join("gen/Cargo.toml")).unwrap();
    assert!(cargo.contains("features = [\"serde\"] }\nserde = { version = \"1\", features = [\"derive\"] }"), "{cargo}");
    // Its crates on a path at their path from the crate (ouivibe's 47):
    // the folder reads the same wherever it is checked out.
    assert!(cargo.contains("mitra-std = { path = \"../"), "{cargo}");
    assert!(!cargo.contains("path = \"/"), "{cargo}");
}

/// A carried value read once is moved into the next step, not cloned.
#[test]
fn a_fold_moves_what_it_carries() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fold-moves");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("names.mitra"),
        "subject Names {
    // The names, each after the one before, longest kept.
    fn longest(ns: [[~char]]) -> l: [~char] {
        ns.fold(l: \"\") { n -> if n.len() > l.len() { n } else { l } }
    }
}
",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "names.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("let l = carried;"), "{lib}");
    assert!(!lib.contains("l.clone()"), "{lib}");
}

/// A length compared, narrowed or read as a place is Rust's own `usize`,
/// never a `BigInt` (the user's, 2026-12-23), and `is_empty()` with
/// nothing, clippy clean; the facts hold what the model gives at the
/// edges. Where a `usize` could wrap or an answer is known beforehand
/// (`xs.len() - 2 < 1`, `0 <= xs.len()`), it stays a `BigInt`.
#[test]
fn a_length_is_a_number_of_rust() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lengths");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(
        project.join("m.mitra"),
        "subject record Bag { items: [i64], name: [~char] }
subject Small {
    record { bags: [Bag] }
    fn bare(self) -> b: bool { self.bags.len() < 1 }
    fn held(self) -> b: bool { 0 < self.bags.len() && self.bags.len() >= 1 }
    fn some(xs: [i64]) -> b: bool { xs.len() > 1 && xs.len() <= 5 && xs.len() != 3 } where {
        fact ([7]) -> false;
        fact ([7, 7]) -> true;
        fact ([7, 7, 7]) -> false;
    }
    fn fits(b: Bag, most: i64) -> f: bool { i64::narrow(b.name.len()) <= most } where {
        fact (Bag { items: [], name: \"abc\" }, 3) -> true;
        fact (Bag { items: [], name: \"abc\" }, 2) -> false;
    }
    fn next(xs: [i64]) -> n: i64 { i64::narrow(xs.len() + 1) } where {
        fact ([]) -> 1;
        fact ([4, 4]) -> 3;
    }
    fn last(xs: [i64]) -> n: i64 { if xs.len() == 0 { 0 } else { xs[xs.len() - 1] } } where {
        fact ([]) -> 0;
        fact ([4, 5]) -> 5;
    }
    fn first(xs: [Bag], none: Bag) -> b: Bag { if xs.len() == 0 { none } else { xs[0] } }
    fn ends(t: [~char], b: byte) -> e: bool { t.len() != 0 && t[t.len() - 1] == b }
    fn less(xs: [i64], ys: [i64]) -> b: bool { xs.len() + 1 <= ys.len() } where {
        fact ([1], [1]) -> false;
        fact ([1], [1, 2]) -> true;
    }
}
subject Large {
    fn two_less(xs: [i64]) -> b: bool { xs.len() - 2 < 1 } where {
        fact ([]) -> true;
        fact ([1, 2, 3]) -> false;
    }
    fn known(xs: [i64]) -> b: bool { 0 <= xs.len() }
    fn thrice(xs: [i64]) -> b: bool { xs.len() + xs.len() + xs.len() < 9 }
    fn past(xs: [i64]) -> b: bool { 4294967296 < xs.len() }
}
",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    let written = |part: &str| {
        let from = lib.find(&format!("impl {part} {{")).unwrap_or_else(|| panic!("{part}: {lib}"));
        lib[from..].split("\n}\n").next().unwrap().to_string()
    };
    let small = written("Small");
    assert!(!small.contains("BigInt"), "{small}");
    for said in [
        "self.bags.is_empty()",
        "!self.bags.is_empty() && !self.bags.is_empty()",
        "1 < xs.len() && xs.len() <= 5 && xs.len() != 3",
        "i64::try_from(b.name.len())",
        "i64::try_from(xs.len() + 1)",
        "xs[xs.len() - 1]\n",
        "xs[0].clone()",
        "t.as_bytes()[t.len() - 1] == b",
        "xs.len() < ys.len()",
    ] {
        assert!(small.contains(said), "{said}: {small}");
    }
    assert_eq!(written("Large").matches("BigInt::from(xs.len())").count(), 6, "{lib}");
}

/// A record made in place and called on is put in brackets (rustfmt
/// refuses it bare in an `if`), `R { a, ..f(x) }` makes `f(x)` once,
/// and a `Copy` part's `self` is copied, not cloned (ouivibe's 59, 61):
/// every body compiles, clippy and rustfmt clean.
#[test]
fn records_made_in_place_pass_the_checks() {
    let project = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("made-in-place");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("mitra.toml"), "").unwrap();
    std::fs::write(project.join("m.mitra"), "subject Lease {\n    record { holder: i64, until: i64, kind: i64 }\n\n    fn free(self, at: i64) -> b: bool { Lease { holder: 0, until: self.until, kind: self.kind }.holds(at) }\n\n    fn holds(self, at: i64) -> b: bool { at < self.until }\n\n    fn same(self) -> l: Lease { self } where {\n        claim kept: l == self;\n    }\n\n    fn take(self, who: i64, at: i64) -> l: Lease {\n        if (Lease { holder: who, until: self.until, kind: self.kind }).holds(at) { Lease { holder: who, until: if at < 1000 { at + 1 } else { at }, kind: self.kind } } else { self }\n    }\n\n    fn renew(self, at: i64) -> l: Lease {\n        Lease { until: at, ..self.moved(1) }\n    }\n\n    fn moved(self, by: i64) -> l: Lease { Lease { holder: self.holder, kind: self.kind, until: if by < 1000 && self.until < 1000 && by > 0 && self.until > 0 { self.until + by } else { self.until } } }\n}\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&project).args(["generate", "m.mitra", "--out", "gen"]).output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(o.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert!(text.contains("0 generated"), "{text}");
    let lib = std::fs::read_to_string(project.join("gen/src/lib.rs")).unwrap();
    assert!(lib.contains("..self.moved(1i64)"), "{lib}");
    assert!(!lib.contains("self.moved(1i64).holder"), "{lib}");
    assert_eq!(lib.replace(['\n', ' '], "").matches("kind:self.kind}).holds(at)").count(), 2, "{lib}");
    assert!(lib.contains("*self\n"), "{lib}");
    assert!(!lib.contains("self.clone()"), "{lib}");
}
