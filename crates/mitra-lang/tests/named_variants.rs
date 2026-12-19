//! Variants that name what they hold, Rust's `Move { x: integer, y:
//! integer }` (the user's choice (a), 2026-12-19): declared, made, read
//! by `match`, written back, and each wrong form refused with P007. A run
//! holds the values in order all the same.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

const STEP: &str = "subject enum Step { Move { x: integer, y: integer }, Stop }
subject Walk {
    use Step;
    fn far(s: Step) -> d: integer {
        match s { Move { x, y: b } => x + b, Stop => 0 }
    } where {
        examples { (Move { y: 2, x: 1 }) -> 3, (Stop) -> 0, (Step::Move { x: 4, y: 0 }) -> 4 }
    }
    fn east(n: integer) -> s: Step { Move { x: n, y: 0 } } where {
        examples { (3) -> Move { x: 3, y: 0 } }
    }
    fn only_x(s: Step) -> x: integer {
        match s { Step::Move { x, .. } => x, _ => 0 }
    } where {
        examples { (Move { x: 5, y: 9 }) -> 5 }
    }
}
";

fn refused(text: &str) -> String {
    parse(text).map(|_| "parsed".to_string()).unwrap_or_else(|e| e.to_string())
}

#[test]
fn a_variant_names_what_it_holds_and_runs_as_any() {
    let model = parse(STEP).unwrap();
    assert_eq!(check(&model), vec![]);
    let (agreed, _) = agree(&model, &Settings::default());
    let examples: Vec<_> = agreed.iter().filter(|a| a.against.to_string().contains("example")).collect();
    assert_eq!(examples.len(), 5, "{agreed:?}");
    for a in examples {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
}

#[test]
fn it_is_written_back_as_declared() {
    let model = parse(STEP).unwrap();
    let printed = print(&model);
    assert!(printed.contains("enum Step { Move { x: integer, y: integer }, Stop }"), "{printed}");
    let again = parse(&printed).unwrap();
    assert_eq!(print(&again), printed);
    let v = model.parts[1].functions[1].examples[0].gives.as_ref().unwrap();
    assert_eq!(mitra_lang::print::value(v), "Move { x: 3, y: 0 }");
}

#[test]
fn each_wrong_form_is_p007() {
    let with = |from: &str, to: &str| refused(&STEP.replace(from, to));
    let named = "`Move` of `Step` names what it holds: write `Move { x: integer, y: integer }`";
    assert!(with("(3) -> Move { x: 3, y: 0 }", "(3) -> Move(3, 0)").contains(named));
    assert!(with("Move { x: n, y: 0 }", "Move(n, 0)").contains(named));
    assert!(with("Move { x, y: b } => x + b", "Move(x, b) => x + b").contains(named));
    assert!(with("Move { x: n, y: 0 }", "Move { x: n }").contains("`Move` is not given `y`: a variant is given every field"));
    assert!(with("Move { x: n, y: 0 }", "Move { x: n, z: 0, y: 0 }").contains("`Move` has no field `z`: it names `x`, `y`"));
    assert!(with("Move { x: n, y: 0 }", "Move { x: n, x: 1, y: 0 }").contains("`x` of `Move` is given twice"));
    assert!(with("Move { x, y: b } => x + b", "Move { x } => x").contains("`Move { … }` does not bind `y`: bind it, or write `..` for the fields not read"));
    assert!(with("Move { x: integer, y: integer }", "Move { x: integer, x: integer }").contains("`Move` names `x` twice"));
    assert!(with("Stop => 0", "Stop { a } => 0").contains("`Stop` of `Step` holds nothing: write `Stop`"));
    for wrong in [
        with("Move { x: integer, y: integer }", "Move {}"),
        with("Move { x, y: b } => x + b", "Move { x, z } => x"),
    ] {
        assert!(wrong.contains("P007"), "{wrong}");
    }
}
