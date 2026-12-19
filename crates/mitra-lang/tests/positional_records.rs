//! Records that hold their values in order, Rust's tuple structs,
//! `record Id(integer)` (the user's go, 2026-12-19): the same form as an
//! enum's variant. Made `Id(5)`, read `id.0`, written back as declared.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

const IDS: &str = "subject record Id(integer)
subject Users {
    use Id;
    fn next(i: Id) -> j: Id { Id(i.0 + 1) } where {
        examples { (Id(4)) -> Id(5) }
        claim up: j.0 > i.0;
    }
}
subject Pair {
    record(integer, bool)
    fn first(self) -> n: integer { self.0 } where {
        examples { (Pair(3, true)) -> 3 }
    }
}
";

#[test]
fn a_record_holds_its_values_in_order() {
    let model = parse(IDS).unwrap();
    assert_eq!(check(&model), vec![]);
    let (agreed, _) = agree(&model, &Settings::default());
    assert!(!agreed.is_empty());
    for a in &agreed {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
}

#[test]
fn it_is_written_back_as_declared() {
    let model = parse(IDS).unwrap();
    let printed = print(&model);
    assert!(printed.contains("record Id(integer)"), "{printed}");
    assert!(printed.contains("record(integer, bool)"), "{printed}");
    assert!(printed.contains("Id((i.0 + 1))") || printed.contains("Id(i.0 + 1)"), "{printed}");
    let again = parse(&printed).unwrap();
    assert_eq!(print(&again), printed);
    let v = model.parts[1].functions[0].examples[0].gives.as_ref().unwrap();
    assert_eq!(mitra_lang::print::value(v), "Id(5)");
}

#[test]
fn a_wrong_form_is_refused() {
    let wrong = |from: &str, to: &str| {
        let model = parse(&IDS.replace(from, to)).unwrap();
        check(&model).iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")
    };
    assert!(wrong("Id(i.0 + 1)", "Id(i.0, 1)").contains("M004"));
    let none = parse(&IDS.replace("record Id(integer)", "record Id()")).map(|_| String::new()).unwrap_or_else(|e| e.to_string());
    assert!(none.contains("`record R()` holds nothing: write `record R;`"), "{none}");
}

/// A record written in the other form says which one it takes.
#[test]
fn the_other_form_says_which_to_write() {
    let refused = |text: &str| parse(text).map(|_| "parsed".to_string()).unwrap_or_else(|e| e.to_string());
    let named = "subject record Point { x: integer, y: integer }
subject S {
    use Point;
    fn f(n: integer) -> p: Point { Point(n, n) }
}
";
    assert!(refused(named).contains("`Point` names its fields: write `Point { x: …, y: … }`"), "{}", refused(named));
    let braces = IDS.replace("Id(i.0 + 1)", "Id { v: i.0 }");
    assert!(refused(&braces).contains("`Id` holds its values in order: write `Id(…)`, read `.0`"), "{}", refused(&braces));
    let value = IDS.replace("(Id(4)) -> Id(5)", "(Id(4)) -> Id { v: 5 }");
    assert!(refused(&value).contains("`Id` holds its values in order"), "{}", refused(&value));
}
