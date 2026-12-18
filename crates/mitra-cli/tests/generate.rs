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
    assert!(last.ends_with("; 0 refused"), "{last}");
}

#[test]
fn mitra_itself() {
    planned(&["crates/mitra-cli/src/main.mitra", "--code", "crates", "--code", "rust", "--store", "evidence.mitra"], "cli::main");
}

#[test]
fn the_factory() {
    planned(&["crates/mitra-factory/src/factory.mitra", "--code", "crates/mitra-factory"], "Factory::main");
}

#[test]
fn wc() {
    planned(&["examples/wc/wc.mitra"], "Wc::main");
}

#[test]
fn semver() {
    planned(&["examples/semver/semver.mitra", "--code", "examples/semver/src"], "Semver::main");
}

#[test]
fn the_assistant_is_planned_with_nothing_refused() {
    // Two programs, the server and its command line, on one library.
    let (code, text) = plan(&["examples/assistant/src/system.mitra", "--code", "examples/assistant/src", "--store", "examples/assistant/evidence.mitra"]);
    assert_eq!(code, 0, "{text}");
    let last = text.lines().last().unwrap_or("");
    assert!(last.starts_with("plan: entries `Server::main`, `Cli::main`;"), "{last}");
    assert!(last.ends_with("; 0 refused"), "{last}");
}

/// The assistant's two programs run code of its own crate's programs
/// (`src/bin/`), which a program written cannot call: refused, said.
#[test]
fn code_tied_in_a_program_is_refused() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("assistant-generated");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(root)
        .args(["generate", "examples/assistant/src/system.mitra", "--code", "examples/assistant/src", "--store", "examples/assistant/evidence.mitra", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{text}");
    for f in ["Server::serve", "Cli::chat", "Server::admits"] {
        assert!(text.contains(&format!("error[G005]: `{f}` is tied to `src/bin/")), "{f}: {text}");
    }
    assert!(!dir.exists());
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
    assert!(bin.contains("mitra_std::exit_code(tools::CountArgs::main(args))"), "{bin}");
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
    assert!(text.contains("error[G002]"), "{text}");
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
    assert!(text.contains("(2 compiled, 2 linked, 0 left to generate)"), "{text}");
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
}

/// Without the hand code, wc's opaque functions are left to generate:
/// the program is written, each a `todo!`, and said.
#[test]
fn what_is_left_to_generate_is_said() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wc-todo");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(root).args(["generate", "examples/wc/wc.mitra", "--out"]).arg(&dir).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("todo  Wc::lines: to be generated"), "{text}");
    assert!(text.contains("(2 compiled, 0 linked, 2 left to generate)"), "{text}");
    let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    assert!(main.contains("todo!(\"mitra generate: `Wc::lines` is to be generated"), "{main}");
    assert!(main.contains("pub fn run<S: Clone + PartialEq + std::fmt::Debug + Stdio>(io: S, _args: Vec<String>) -> Exit"), "{main}");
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
