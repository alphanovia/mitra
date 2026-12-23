//! Tuple patterns in `match`, as Rust (the user's yes on gap 33,
//! 2026-12-19): `match (from, to) { (Device, Webapp) => …, _ => … }`.
//! Arms are tried in order; every case needs an arm; an arm no case
//! reaches is refused.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

const ARROWS: &str = "subject enum Box { Device, Webapp, Edge }
subject enum Way { Https, Socket, Nothing }
subject Deploy {
    use Box;
    use Way;
    fn via(from: Box, to: Box) -> w: Way {
        match (from, to) {
            (Box::Device, Box::Webapp) => Way::Https,
            (Box::Device, Box::Edge) => Way::Socket,
            (Box::Edge, _) => Way::Https,
            _ => Way::Nothing,
        }
    } where {
        fact (Box::Device, Box::Webapp) -> Way::Https;
        fact (Box::Device, Box::Edge) -> Way::Socket;
        fact (Box::Device, Box::Device) -> Way::Nothing;
        fact (Box::Edge, Box::Device) -> Way::Https;
        fact (Box::Webapp, Box::Edge) -> Way::Nothing;
        claim edge_speaks: from != Box::Edge || w == Way::Https;
    }
    fn both(a: Option<integer>, b: Option<integer>) -> s: integer {
        match (a, b) {
            (Some(x), Some(y)) => x + y,
            (Some(x), None) => x,
            (None, other) => match other { Some(y) => y, None => 0 },
        }
    } where {
        fact (Some(1), Some(2)) -> 3; fact (Some(4), None) -> 4; fact (None, Some(5)) -> 5; fact (None, None) -> 0;
    }
}
";

#[test]
fn the_first_arm_that_matches_is_taken() {
    let model = parse(ARROWS).unwrap();
    assert_eq!(check(&model), vec![]);
    let (agreed, found) = agree(&model, &Settings::default());
    assert!(agreed.len() >= 9, "{agreed:?}");
    for a in &agreed {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
    assert!(found.is_empty(), "{found:?}");
    // Printed, it reads back the same.
    let printed = print(&model);
    assert_eq!(print(&parse(&printed).unwrap()), printed);
}

#[test]
fn every_case_needs_an_arm() {
    let text = ARROWS.replace("            _ => Way::Nothing,\n", "");
    let said = parse(&text).unwrap_err().to_string();
    assert!(said.contains("P006") && said.contains("`match` misses `(Box::Device, Box::Device)`"), "{said}");
}

#[test]
fn an_arm_no_case_reaches_is_refused() {
    let text = ARROWS.replace("            (Box::Edge, _) => Way::Https,\n", "            (Box::Edge, _) => Way::Https,\n            (Box::Edge, Box::Webapp) => Way::Socket,\n");
    let said = parse(&text).unwrap_err().to_string();
    assert!(said.contains("P006") && said.contains("never taken"), "{said}");
}

#[test]
fn a_pattern_names_the_variants_of_its_place() {
    let text = ARROWS.replace("(Box::Device, Box::Webapp) => Way::Https", "(Box::Device, Way::Https) => Way::Https");
    let said = parse(&text).unwrap_err().to_string();
    assert!(said.contains("P007") && said.contains("`Way::Https` is no variant of `Box`"), "{said}");
}
