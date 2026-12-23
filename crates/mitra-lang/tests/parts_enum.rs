//! A part's inner parts as an enum, `Containers::Parts` (the user's A
//! on gap 34, 2026-12-19): one variant per inner part, kept in step by
//! Mitra, usable in `match`, `all`, claims and rows. Not written back.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

const DEPLOY: &str = "subject enum Container { Webapp, Worker }
subject Containers {
    subject Edge { fn up() -> b: bool { true } }
    subject Gate { fn up() -> b: bool { true } }
    subject Backlog { fn up() -> b: bool { true } }
}
subject Deploy {
    use Container;
    fn runs_in(p: Containers::Parts) -> c: Container {
        match p { Containers::Parts::Edge => Container::Webapp, Containers::Parts::Gate => Container::Webapp, Containers::Parts::Backlog => Container::Worker }
    } where {
        fact (Containers::Parts::Edge) -> Container::Webapp; fact (Containers::Parts::Backlog) -> Container::Worker;
    }
    claim web_first: all p: Containers::Parts { runs_in(p) == Container::Webapp || p == Containers::Parts::Backlog };
}
";

#[test]
fn each_inner_part_is_a_variant() {
    let model = parse(DEPLOY).unwrap();
    assert_eq!(check(&model), vec![]);
    let parts = model.parts.iter().find(|p| p.name == "Containers::Parts").expect("the Parts enum");
    let variants: Vec<&str> = parts.enums[0].variants.iter().map(|(v, _)| v.as_str()).collect();
    assert_eq!(variants, ["Edge", "Gate", "Backlog"]);
    let (agreed, found) = agree(&model, &Settings::default());
    for a in &agreed {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
    assert!(found.is_empty(), "{found:?}");
    // A claim that names a wrong placement fails.
    let wrong = DEPLOY.replace("|| p == Containers::Parts::Backlog", "|| p == Containers::Parts::Gate");
    let (_, found) = agree(&parse(&wrong).unwrap(), &Settings::default());
    assert!(found.iter().any(|f| f.to_string().contains("Backlog")), "{found:?}");
}

#[test]
fn it_follows_the_parts_and_is_not_written_back() {
    let printed = print(&parse(DEPLOY).unwrap());
    assert!(!printed.contains("enum Parts") && !printed.contains("subject Parts"), "{printed}");
    assert_eq!(print(&parse(&printed).unwrap()), printed);
    // A part added is a variant more: a match that misses it is refused.
    let more = DEPLOY.replace("    subject Backlog", "    subject Ledger { fn up() -> b: bool { true } }\n    subject Backlog");
    let said = parse(&more).unwrap_err().to_string();
    assert!(said.contains("P006") && said.contains("`Containers::Parts::Ledger`"), "{said}");
}
