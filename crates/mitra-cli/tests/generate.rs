//! `mitra generate --plan` on Mitra's own model and on the examples that
//! are programs: each names its entry, `main`, and nothing is refused
//! (no function to compile holds a form that only judges, none to
//! generate is left with nothing saying what it gives).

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
    // Two programs (the server and its command line): no one entry yet.
    let (code, text) = plan(&["examples/assistant/src/system.mitra", "--code", "examples/assistant/src", "--store", "examples/assistant/evidence.mitra"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.trim_end().ends_with("; 0 refused"), "{text}");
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
        let mut child = Command::new(dir.join("target/release/wc-generated"))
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
