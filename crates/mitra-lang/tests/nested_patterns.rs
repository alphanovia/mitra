//! Patterns in patterns, as Rust (the user's yes on finding 39 X,
//! 2026-12-23): `Err(Failure::Refused(code)) => …`, at any depth, through
//! variants, tuples and records, in a `match` and in a route.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;
use mitra_lang::search::{self, Verdict};

const ASKED: &str = "subject enum Failure { Unreachable, Refused(integer), Late { after: integer, by: Who } }
subject enum Who { Us, Them }
subject record Reply { text: integer, from: Who }
subject record Id(integer)
subject Asked {
    use Failure;
    use Who;
    use Reply;
    use Id;
    fn code(r: Result<Option<integer>, Failure>) -> n: integer {
        match r {
            Ok(Some(n)) => n,
            Err(Failure::Refused(code)) => code,
            Err(Failure::Late { by: Who::Us, after }) => 0 - after,
            Err(Failure::Late { .. }) => 1,
            other => if other == Ok(None) { 2 } else { 3 },
        }
    } where {
        fact (Ok(Some(7))) -> 7;
        fact (Ok(None)) -> 2;
        fact (Err(Failure::Refused(9))) -> 9;
        fact (Err(Failure::Late { after: 4, by: Who::Us })) -> -4;
        fact (Err(Failure::Late { after: 4, by: Who::Them })) -> 1;
        fact (Err(Failure::Unreachable)) -> 3;
    }
    fn apart(p: (Option<Reply>, (Id, Who)), n: integer) -> m: integer {
        match p {
            (Some(Reply { text, from: Who::Us }), (Id(i), _)) => text + i,
            (Some(Reply { text: t, .. }), (_, w)) => match w { Who::Us => t + n, Who::Them => t },
            (None, (Id(n), Who::Us)) => n,
            (None, (whole, Who::Them)) => whole.0 + n,
        }
    } where {
        fact ((Some(Reply { text: 1, from: Who::Us }), (Id(10), Who::Them)), 100) -> 11;
        fact ((Some(Reply { text: 1, from: Who::Them }), (Id(10), Who::Us)), 100) -> 101;
        fact ((Some(Reply { text: 1, from: Who::Them }), (Id(10), Who::Them)), 100) -> 1;
        fact ((None, (Id(10), Who::Us)), 100) -> 10;
        fact ((None, (Id(10), Who::Them)), 100) -> 110;
    }
    // Names that cross: each binds what it reads, not what is named so.
    fn crossed(a: Option<integer>, b: Option<integer>) -> m: integer {
        match (a, b) {
            (Some(b), Some(a)) => b - a,
            (b, None) => match b { Some(x) => x, None => 0 },
            (None, a) => match a { Some(x) => 0 - x, None => 0 },
        }
    } where {
        fact (Some(5), Some(3)) -> 2; fact (Some(5), None) -> 5; fact (None, Some(3)) -> -3;
    }
    fn swapped(a: integer, b: integer) -> m: integer { match (a, b) { (b, a) => a - b } } where { fact (1, 10) -> 9; }
}
";

fn holds(text: &str) {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let (agreed, _) = agree(&model, &Settings::default());
    assert!(!agreed.is_empty());
    for a in &agreed {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
    // Printed, it reads back the same.
    let printed = print(&model);
    let again = parse(&printed).unwrap_or_else(|e| panic!("{e}\n{printed}"));
    assert_eq!(print(&again), printed);
}

fn refused(from: &str, to: &str) -> String {
    let text = ASKED.replacen(from, to, 1);
    assert_ne!(text, ASKED, "{from}");
    parse(&text).map(|_| String::new()).unwrap_or_else(|e| e.to_string())
}

#[test]
fn a_pattern_holds_patterns_at_any_depth() {
    holds(ASKED);
}

#[test]
fn a_case_no_arm_matches_is_shown_as_a_pattern() {
    let said = refused("            Err(Failure::Refused(code)) => code,\n", "            Err(Failure::Refused(code)) => code,\n            Ok(None) => 5,\n");
    assert_eq!(said, "", "one more arm: {said}");
    let said = refused("            other => if other == Ok(None) { 2 } else { 3 },\n", "");
    assert!(said.contains("P006") && said.contains("`match` misses `Ok(None)`, `Err(Failure::Unreachable)`:"), "{said}");
}

#[test]
fn an_arm_the_ones_above_cover_is_refused() {
    let said = refused("            other =>", "            Err(Failure::Late { by: Who::Them, .. }) => 8,\n            other =>");
    assert!(said.contains("P006") && said.contains("never taken"), "{said}");
}

#[test]
fn an_inner_variant_is_written_with_its_enum() {
    let said = refused("Err(Failure::Refused(code))", "Err(Refused(code))");
    assert!(said.contains("P007") && said.contains("`Refused` is a variant of `Failure`: write `Failure::Refused`"), "{said}");
    let said = refused("by: Who::Us, after }", "by: Us, after }");
    assert!(said.contains("P007") && said.contains("write `Who::Us`"), "{said}");
    let said = refused("Err(Failure::Refused(code))", "Err(Who::Us)");
    assert!(said.contains("P007") && said.contains("`Who::Us` is no variant of `Failure`"), "{said}");
}

#[test]
fn a_pattern_that_does_not_fit_is_refused_where_it_is() {
    for (from, to, code, says) in [
        ("Ok(Some(n)) => n", "Ok(Some(Some(n))) => n", "P003", "what is read here is `integer`"),
        ("Ok(Some(n)) => n", "Ok(Some(7)) => 7", "P003", "a pattern is `_`, a name"),
        ("Ok(Some(n)) => n", "Ok(Some(n, m)) => n", "P007", "`Some` holds 1 value"),
        ("Ok(Some(n)) => n", "Ok((a, b)) => a", "P003", "this pattern is a tuple"),
        ("(Id(i), _)", "(Id(text), _)", "P007", "`text` is bound twice"),
        ("(Id(i), _)", "(Id(i), _, _)", "P007", "this pattern has 3 places"),
        ("Reply { text: t, .. }", "Reply { text: t }", "P007", "does not bind `from`"),
        ("Reply { text: t, .. }", "Reply { words: t, .. }", "P007", "has no field `words`"),
        ("(None, (whole,", "(None, (Whole,", "P007", "begins with a lowercase letter"),
    ] {
        let said = refused(from, to);
        assert!(said.contains(code) && said.contains(says), "{to}: {said}");
    }
}

const GATED: &str = "subject enum Why { Stranger, Late(integer) }
environment Gate { use Why; fn screen(m: integer) -> r: Result<integer, Why>; }
environment Tool { fn call(t: integer) -> b: bool; }
subject Loop {
    use Gate;
    use Tool;
    use Why;
    fn run(m: integer) -> n: integer {
        match Gate::screen(m) {
            Ok(t) => if Tool::call(t) { 1 } else { 0 },
            Err(Why::Late(by)) => if Tool::call(by) { 2 } else { 0 },
            Err(Why::Stranger) => 0,
        }
    } where {
        claim screened: Tool::call(_) only after Gate::screen(_);
        claim same: Tool::call(t) only after Gate::screen(_) -> Ok(t);
        claim late: never Gate::screen(_) -> Err(Why::Late(_)) || n != 1;
        claim told: always Gate::screen(_) -> Err(Why::Late(by)): by == by && n != 1;
    }
}
";

/// A route's pattern holds patterns too, and `mc` splits the cases.
#[test]
fn a_route_binds_inside_a_variant() {
    let model = parse(GATED).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let printed = print(&model);
    assert!(printed.contains("Gate::screen(_) -> Ok(t)"), "{printed}");
    assert_eq!(print(&parse(&printed).unwrap()), printed);
    let report = search::mc(&model, &search::Settings::default(), None);
    let verdict = |claim: &str| &report.outcomes.iter().find(|o| o.at.to_string().ends_with(claim) || o.claim == claim).unwrap_or_else(|| panic!("{claim}: {report:?}")).verdict;
    // Numbers are read by samples: held on every path read.
    for held in ["screened", "late", "told"] {
        assert!(matches!(verdict(held), Verdict::HoldsOnRead { .. }), "{held}: {:?}", verdict(held));
    }
    // The tool is called with what a late sender is told, too.
    assert_eq!(verdict("same"), &Verdict::Fails);
    // One case for each way through the patterns: both answers of the tool
    // under `Ok` and `Late`, and `Stranger`.
    assert_eq!(report.cases.len(), 5, "{:?}", report.cases);
}
