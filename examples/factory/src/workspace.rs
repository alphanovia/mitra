//! What a turn may change, and whether it changed anything (see
//! workspace.mitra).

use crate::registry::Freedom;
use crate::vocabulary::{Files, Model, Tree};

pub struct Workspace;

/// Which files are tests, for Rust: those in a `tests` folder, and those
/// named `tests.rs` or `*_tests.rs`. Unit tests written inside a source
/// file are that file's: code.
pub fn is_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    path.split('/').any(|s| s == "tests") || name == "tests.rs" || name.ends_with("_tests.rs")
}

fn part(files: &Files, tests: bool) -> Vec<(&String, &Vec<u8>)> {
    files.iter().filter(|(p, _)| is_test(p) == tests).collect()
}

impl Workspace {
    // mitra: implements Workspace::takes_code
    pub fn takes_code(may: Freedom, t: &Tree, t2: &Tree) -> bool {
        (may.code || Workspace::same_code(t, t2)) && (may.tests || Workspace::same_tests(t, t2))
    }

    // mitra: implements Workspace::takes_model
    /// `reads`: Mitra reads the new model (`mitra check` passes).
    pub fn takes_model(may: Freedom, reads: bool, m: &Model, m2: &Model) -> bool {
        Workspace::same_model(m, m2) || (may.model && reads)
    }

    // mitra: implements Workspace::changed
    pub fn changed(m: &Model, t: &Tree, m2: &Model, t2: &Tree) -> bool {
        !Workspace::same_model(m, m2) || !Workspace::same_code(t, t2) || !Workspace::same_tests(t, t2)
    }

    // mitra: implements Workspace::same_model
    pub fn same_model(a: &Model, b: &Model) -> bool {
        a.files == b.files
    }
    // mitra: implements Workspace::same_code
    pub fn same_code(a: &Tree, b: &Tree) -> bool {
        part(&a.files, false) == part(&b.files, false)
    }
    // mitra: implements Workspace::same_tests
    pub fn same_tests(a: &Tree, b: &Tree) -> bool {
        part(&a.files, true) == part(&b.files, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        Model { files: [("m.mitra".to_string(), text.as_bytes().to_vec())].into(), entry: "m.mitra".into() }
    }
    fn tree(code: &str, test: &str) -> Tree {
        Tree {
            files: [("src/lib.rs".to_string(), code.as_bytes().to_vec()), ("tests/t.rs".to_string(), test.as_bytes().to_vec())].into(),
        }
    }
    const NONE: Freedom = Freedom { model: false, code: false, tests: false, git: false };

    #[test]
    fn tests_are_told_apart() {
        assert!(is_test("tests/scenarios.rs"));
        assert!(is_test("src/judge_tests.rs"));
        assert!(!is_test("src/lib.rs"));
    }

    // Plain asserts, no rows: the model's `same_*` are opaque, and a row
    // would show `Tree { .. }` for every tree, so two rows of different
    // trees would read as one input giving two answers.
    // mitra: supports Workspace::as_set
    #[test]
    fn a_turn_is_taken_only_within_its_freedom() {
        let (m, t) = (model("a"), tree("x", "y"));
        assert!(Workspace::takes_code(NONE, &t, &t));
        assert!(Workspace::takes_code(Freedom { code: true, ..NONE }, &t, &tree("z", "y")));
        assert!(!Workspace::takes_code(Freedom { code: true, ..NONE }, &t, &tree("x", "w")));
        assert!(Workspace::takes_code(Freedom { tests: true, ..NONE }, &t, &tree("x", "w")));
        assert!(Workspace::takes_model(NONE, false, &m, &m));
        assert!(!Workspace::takes_model(NONE, true, &m, &model("b")), "the settings say no");
        assert!(!Workspace::takes_model(Freedom { model: true, ..NONE }, false, &m, &model("b")), "a model Mitra cannot read");
        assert!(Workspace::takes_model(Freedom { model: true, ..NONE }, true, &m, &model("b")));
    }

    // mitra: supports Workspace::sees_change
    #[test]
    fn any_change_is_seen() {
        let (m, t) = (model("a"), tree("x", "y"));
        assert!(!Workspace::changed(&m, &t, &m, &t));
        assert!(Workspace::changed(&m, &t, &model("b"), &t));
        assert!(Workspace::changed(&m, &t, &m, &tree("", "y")));
        assert!(Workspace::changed(&m, &t, &m, &tree("x", "")));
    }
}
