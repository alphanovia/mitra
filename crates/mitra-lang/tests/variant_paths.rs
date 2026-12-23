//! A variant named by its enum, `Script::Done`, as the `Observe` derive
//! writes it (gap 19): read by the enum's whole path, or by its own name
//! when one enum alone has it, so a row tells `Script::Done` from
//! `State::Done` where `Done` alone is ambiguous.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

const APP: &str = "subject app {
    subject enum Script { Halted, Done }
    subject enum State { Done, Run }
    fn over(s: Script) -> b: bool { match s { Script::Halted => true, Script::Done => false } } where {
        fact (Script::Halted) -> true; fact (app::Script::Done) -> false;
    }
}
";

#[test]
fn a_variant_is_read_by_its_enums_own_name() {
    let model = parse(APP).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let (agreed, _) = agree(&model, &Settings::default());
    assert_eq!(agreed.len(), 2);
    assert!(agreed.iter().all(|a| matches!(a.agreement, Agreement::Holds)), "{agreed:?}");
}

#[test]
fn done_alone_is_still_ambiguous() {
    let text = APP.replace("(app::Script::Done) -> false", "(Done) -> false");
    let refused = parse(&text).map(|_| String::new()).unwrap_or_else(|e| e.to_string());
    assert!(refused.contains("`Done` is a variant of"), "{refused}");
}
