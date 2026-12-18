//! `mitra generate --plan` on Mitra's own model and on the examples that
//! are programs: each names its entry, `main`, and nothing is refused
//! (no function to compile holds a form that only judges, none to
//! generate is left with nothing saying what it gives).

use std::process::Command;

fn plan(args: &[&str]) -> (i32, String) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(root)
        .arg("generate")
        .args(args)
        .arg("--plan")
        .output()
        .unwrap();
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
    planned(
        &["crates/mitra-cli/src/main.mitra", "--code", "crates", "--code", "rust", "--store", "evidence.mitra"],
        "cli::main",
    );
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
