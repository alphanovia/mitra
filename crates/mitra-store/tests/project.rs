//! The project's root (`project::root`): the nearest folder up from the
//! model holding `mitra.toml`, else the root of its git work tree, else
//! the model's own folder.

use mitra_store::project::root;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mitra-root-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("a/b")).unwrap();
    std::fs::write(dir.join("a/b/m.mitra"), "subject s {}\n").unwrap();
    std::fs::canonicalize(dir).unwrap()
}

// mitra: supports cli::root
#[test]
fn the_nearest_mitra_toml_then_git_then_the_models_folder() {
    let dir = scratch("order");
    let model = dir.join("a/b/m.mitra");
    // Nothing above: the model's folder.
    let none = root(&model);
    assert!(none == dir.join("a/b") || !none.starts_with(&dir), "{none:?}");
    // A git work tree above: its root.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    assert_eq!(root(&model), dir);
    // A mitra.toml nearer than the git root wins.
    std::fs::write(dir.join("a/mitra.toml"), "").unwrap();
    assert_eq!(root(&model), dir.join("a"));
    std::fs::remove_dir_all(&dir).unwrap();
}
