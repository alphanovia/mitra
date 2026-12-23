//! `mitra git REV MODEL`, end to end on a repository made here: what the
//! model says at REV and now, told apart, and nothing left behind.

use std::path::{Path, PathBuf};
use std::process::Command;

fn sh(folder: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program).current_dir(folder).args(args).output().unwrap();
    assert!(out.status.success(), "{program} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The `mitra` built beside this plugin, when the workspace is built.
fn mitra() -> Option<PathBuf> {
    let beside = Path::new(env!("CARGO_BIN_EXE_mitra-git")).with_file_name(format!("mitra{}", std::env::consts::EXE_SUFFIX));
    beside.is_file().then_some(beside)
}

#[test]
fn the_model_at_a_revision_and_now() {
    let mitra = mitra().expect("`mitra` is not built: `cargo test --workspace` builds it");
    let dir = std::env::temp_dir().join(format!("mitra-git-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let model = |text: &str| std::fs::write(dir.join("app/m.mitra"), text).unwrap();
    std::fs::write(dir.join("app/mitra.toml"), "").unwrap();
    model("subject A {\n    fn f(n: integer) -> r: integer { n + 1 } where {\n        claim up: r > n;\n        claim old: r != n;\n    }\n}\n");
    sh(&dir, "git", &["init", "--quiet"]);
    sh(&dir, "git", &["add", "."]);
    sh(&dir, "git", &["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "one"]);
    model("subject A {\n    fn f(n: integer) -> r: integer { n + 1 } where {\n        claim up: r == n + 1;\n        claim new: r >= n;\n    }\n}\n");
    // Through `mitra git`, as a user calls it, from the project's folder.
    let run = |args: &[&str]| Command::new(&mitra).current_dir(dir.join("app")).arg("git").args(args).output().unwrap();
    let out = run(&["HEAD", "m.mitra", "--no-test"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    for said in [
        "altered  A::f::up\n    was: claim up: n < r;\n    now: claim up: r == n + 1;\n",
        "added    A::f::new\n    now: claim new: n <= r;\n",
        "removed  A::f::old\n    was: claim old: r != n;\n",
        "; 0 verdicts moved\n",
    ] {
        assert!(text.contains(said), "no `{said}` in:\n{text}");
    }
    // The checkout is gone, and the working folder as it was.
    assert_eq!(sh(&dir, "git", &["worktree", "list"]).lines().count(), 1);
    assert_eq!(sh(&dir, "git", &["status", "--porcelain"]), " M app/m.mitra\n");
    // The same model twice: nothing differs.
    sh(&dir, "git", &["checkout", "--quiet", "--", "app/m.mitra"]);
    let out = run(&["HEAD", "m.mitra", "--no-test"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "diff: 0 added, 0 altered, 0 removed; 0 verdicts moved\n");
    // A plugin is found by its name alone; one that is not there, not.
    let out = Command::new(&mitra).arg("nowhere").output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    // `diff` reads what `explain --json` wrote, and nothing else.
    let out = Command::new(&mitra).current_dir(dir.join("app")).args(["diff", "m.mitra", "m.mitra"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    // What cannot be done is said, and leaves nothing.
    let out = run(&["nowhere", "m.mitra"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("nowhere"), "{out:?}");
    assert_eq!(run(&["HEAD", "m.mitra", "--json", "x"]).status.code(), Some(2));
    std::fs::remove_dir_all(&dir).unwrap();
}
