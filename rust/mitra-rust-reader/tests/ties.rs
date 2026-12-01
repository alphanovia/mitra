//! `mitra ties`: the ties of a project both ways, and what they miss.

use mitra_lang::parse::parse;
use mitra_rust_reader::ties::{print, ties};

const MODEL: &str = "subject calc {
    fn div(a: integer, b: integer) -> q: integer;
    fn half(a: integer) -> h: integer;
}
subject record Point { x: integer }
environment lab {
    fn clock() -> t: integer;
}";

const CODE: &str = "// mitra: implements calc::div
pub fn div(a: u32, b: u32) -> u32 { a / b }

pub fn mul(a: u32, b: u32) -> u32 { a * b }
fn helper() {}

pub struct Point { pub x: i64 }

pub const LIMIT: u32 = 9;

#[cfg(test)]
mod tests {
    pub fn fixture() {}
    #[test]
    fn divides() {}
}
";

/// Each item of the model, and each public item of the code, is tied or
/// listed; a test, a `const` and what is under `#[cfg(test)]` are not
/// counted; a store's tie of nothing is said, and counts nothing.
// mitra: supports reader::ties_view
#[test]
fn the_ties_both_ways() {
    let model = parse(MODEL).unwrap();
    let files = vec![("src/lib.rs".to_string(), CODE.to_string())];
    let store = "tie Point::Point at \"src/lib.rs/Point\";
tie lab::clock at \"lab/clock\";
tie calc::half at \"src/lib.rs/halve\";
";
    let view = ties(&model, &files, Some(("evidence.mitra", store)), false).unwrap();
    assert_eq!((view.from_code, view.from_store), (1, 2));
    let untied: Vec<String> = view
        .model
        .iter()
        .filter(|i| !i.tied)
        .map(|i| i.path.to_string())
        .collect();
    assert_eq!(untied, ["calc::half"]);
    let code: Vec<(String, bool)> = view
        .code
        .iter()
        .map(|(i, t)| (i.at.path.join("/"), *t))
        .collect();
    assert_eq!(
        code,
        [
            ("src/lib.rs/div".to_string(), true),
            ("src/lib.rs/mul".to_string(), false),
            ("src/lib.rs/Point".to_string(), true),
        ]
    );
    let shown = print(&view, false);
    assert!(shown.starts_with("ties: 3 (1 from code comments, 2 from the store)\nmodel to code: 3 of 4 items tied (75%)\ncode to model: 2 of 3 items tied (67%) (public items; --all for every item)\n"), "{shown}");
    assert!(shown.contains("untied in the model (1), by part:\n  calc: function half\n"), "{shown}");
    assert!(shown.contains("untied in the code (1), by file:\n  src/lib.rs: 1 of 3 untied\n    fn mul\n"), "{shown}");
    assert!(shown.contains("ties to nothing (1):\nfinding[R015]: `calc::half` is tied to `src/lib.rs/halve`"), "{shown}");
    // `--all`: the private helper too, never the test module's.
    let all = ties(&model, &files, Some(("evidence.mitra", store)), true).unwrap();
    let names: Vec<String> = all.code.iter().map(|(i, _)| i.at.path.join("/")).collect();
    assert_eq!(names, ["src/lib.rs/div", "src/lib.rs/mul", "src/lib.rs/helper", "src/lib.rs/Point"]);
}

/// A part tied whole ties what it holds, in the model and in the code.
#[test]
fn a_part_tied_whole_ties_what_it_holds() {
    let model = parse(MODEL).unwrap();
    let code = "pub mod calc {\n    pub fn div() {}\n    pub fn half() {}\n}\n";
    let files = vec![("src/lib.rs".to_string(), code.to_string())];
    let view = ties(&model, &files, Some(("s", "tie calc at \"src/lib.rs/calc\";")), false).unwrap();
    let tied: Vec<String> = view.model.iter().filter(|i| i.tied).map(|i| i.path.to_string()).collect();
    assert_eq!(tied, ["calc::div", "calc::half"]);
    assert!(view.code.iter().all(|(_, t)| *t), "{:?}", view.code);
}
