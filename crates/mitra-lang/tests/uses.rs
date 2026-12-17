//! `use` in fewer lines (the user's go, A to D, 2026-12-01): every part,
//! record, enum and contract of the project is known by its name with no
//! `use` (C); `Option` and `Result` too (B); a function of another part
//! written whole needs none, M018 retired (D); a `use` that changes
//! nothing is A028 (A).

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::model::Model;
use mitra_lang::parse::{load, Loaded, Project};

const VOCABULARY: &str = "subject record Message { text: [~char] }
subject enum Role { Owner, Guest }
subject Reporter {
    fn report(m: Message) -> n: integer { m.text.len() }
    fn decline(m: Message) -> n: integer { 0 }
}";

/// `load` over a project of these files, by their paths from its root.
fn project(model: &str, files: &[(&str, &str)]) -> Result<Model, Loaded> {
    let files = files
        .iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect();
    load(model, &Project { files, data: vec![], model: None }, &Default::default())
}

/// Its errors, then its A028 findings.
fn said(model: &str, files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let m = project(model, files).unwrap_or_else(|e| panic!("{}", e.error));
    let errors = check(&m).iter().map(|e| e.to_string()).collect();
    let idle = agree(&m, &Settings::default())
        .1
        .iter()
        .map(|f| f.to_string())
        .filter(|f| f.starts_with("finding[A028]"))
        .collect();
    (errors, idle)
}

#[test]
fn a_part_of_the_project_is_known_with_no_use() {
    let shop = "subject Shop {
    fn size(m: Message, r: Role) -> n: integer {
        match r { Role::Owner => Reporter::report(m), Role::Guest => 0 }
    }
    fn first(xs: [integer]) -> o: Option<integer> { if xs.len() == 0 { None } else { Some(xs[0]) } }
}";
    let (errors, idle) = said(shop, &[("voc/vocabulary.mitra", VOCABULARY)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(idle, Vec::<String>::new());
}

#[test]
fn a_use_that_changes_nothing_is_said() {
    let shop = "subject Shop {
    use Message from \"voc\";
    use Option from \"std\";
    use Reporter::{report, decline};
    fn size(m: Message) -> n: integer { report(m) }
    fn first(xs: [integer]) -> o: Option<integer> { None }
}";
    let (errors, idle) = said(shop, &[("voc/vocabulary.mitra", VOCABULARY)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(
        idle,
        [
            "finding[A028]: `Reporter::decline` in a `use` changes nothing: `decline` is never written alone here\n --> Shop",
            "finding[A028]: `use Message from \"voc\";` changes nothing: `Message` is found without it, and nothing of it is written alone\n --> Shop",
            "finding[A028]: `use Option from \"std\";` changes nothing: `Option` is found without it, and nothing of it is written alone\n --> Shop",
        ]
    );
}

#[test]
fn a_use_that_names_a_function_written_alone_is_kept() {
    let shop = "subject Shop {
    use Reporter::report;
    fn size(m: Message) -> n: integer { report(m) }
}";
    let (errors, idle) = said(shop, &[("voc/vocabulary.mitra", VOCABULARY)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(idle, Vec::<String>::new());
}

/// A part no file names is read only for its `use`: the use brings it
/// into the model, and changes that.
#[test]
fn a_use_that_brings_a_part_in_is_kept() {
    let main = "subject System {
    use Loop from \"window\";
}";
    let window = "subject Loop {
    fn twice(n: integer) -> m: integer { n + n } where { examples { (2) -> 4 } }
}";
    let (errors, idle) = said(main, &[("window.mitra", window)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(idle, Vec::<String>::new());
}

/// Two folders declare `Store`: `from` chooses, and is not idle. Named
/// with no `use`, it is P014, as with one.
#[test]
fn a_from_that_chooses_between_two_folders_is_kept() {
    let memory = "subject Store { fn get(k: integer) -> v: integer { k } }";
    let cache = "subject Store { fn get(k: integer) -> v: integer { 0 } }";
    let files = [("memory/store.mitra", memory), ("cache/store.mitra", cache)];
    let chosen = "subject Agent {
    use Store from \"memory\";
    fn read(k: integer) -> v: integer { Store::get(k) }
}";
    let (errors, idle) = said(chosen, &files);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(idle, Vec::<String>::new());
    let bare = "subject Agent {
    fn read(k: integer) -> v: integer { Store::get(k) }
}";
    let e = project(bare, &files).unwrap_err();
    assert_eq!(e.error.code.to_string(), "P014");
}
