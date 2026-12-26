//! Code Mitra compiled from a body, as evidence of its tie (the user's
//! choice, 2026-12-25): its compiler says that the code does what the
//! body does, so what the model proves of the body holds of the code,
//! with no test. Code anyone else wrote has no such word.

use mitra_lang::catalogue::V009;
use mitra_lang::evidence::{self, Ledger, Measurement, Review};
use mitra_lang::explain::{explain, Explanation, Settings, Verdict, COMPILER};
use mitra_lang::judgement::Prop;
use mitra_lang::model::{Model, Path, Tie};
use mitra_lang::numbers::Numbers;

const DOOR: &str = "subject enum Who { Owner, Guest, Stranger }
subject Door {
    // Someone writes it.
    fn known(w: Who) -> k: bool where {
        claim owner: w != Who::Owner || k;
    }
    fn opens(w: Who) -> o: bool { w == Who::Owner || w == Who::Guest } where {
        claim stranger: w != Who::Stranger || !o;
    }
    fn stays(w: Who) -> s: bool { opens(w) && w != Who::Guest } where {
        claim guest: w != Who::Guest || !s;
    }
    fn greets(w: Who) -> g: bool { known(w) } where {
        claim owner: w != Who::Owner || g;
    }
}
";

const TIES: &str = "tie Door::known at \"src/lib.rs/known\";
tie Door::opens at \"src/lib.rs/opens\";
tie Door::stays at \"src/lib.rs/stays\";
tie Door::greets at \"src/lib.rs/greets\";";

fn model() -> Model {
    mitra_lang::store::tied(&mitra_lang::parse::parse(DOOR).unwrap(), TIES).unwrap().0
}

fn ties(m: &Model, of: &[&str]) -> Vec<Tie> {
    m.ties.iter().filter(|t| of.iter().any(|f| t.item.to_string() == format!("Door::{f}"))).cloned().collect()
}

fn told(m: &Model, compiled: &[&str], more: Ledger) -> Explanation {
    let ledger = Ledger { compiled: ties(m, compiled), ..more };
    assert!(evidence::check(m, &ledger).is_empty(), "{:?}", evidence::check(m, &ledger));
    explain(m, &ledger, &Settings::default())
}

/// The verdict of a claim, and its number.
fn of(e: &Explanation, claim: &str) -> (Verdict, f64) {
    let p = Prop::Named(format!("Door::{claim}"));
    let verdict = e.verdicts.iter().find(|v| v.prop == p).unwrap().verdict.clone();
    let number = Numbers::of(e, &Settings::default().numbers).prop(&p).expected();
    (verdict, (number * 100.0).round() / 100.0)
}

fn measured(m: &Model, text: &str) -> Vec<Measurement> {
    let (ledger, found) = mitra_lang::store::read_store("s", text, m, &m.ties).unwrap();
    assert!(found.is_empty(), "{found:?}");
    ledger.measurements
}

/// A proof of the model, on code compiled from the body: explained, with
/// no test. On code someone wrote, it says nothing yet.
#[test]
fn a_proof_holds_of_the_code_compiled() {
    let m = model();
    let e = told(&m, &[], Ledger::default());
    assert_eq!(of(&e, "opens::stranger"), (Verdict::Unsupported, 0.5));
    let e = told(&m, &["opens"], Ledger::default());
    // The proof and the compiler, each 10 / 12: 0.69 believed.
    assert_eq!(of(&e, "opens::stranger"), (Verdict::Explained, 0.85));
    // No case of it is left to measure, those of the others are.
    let asked = |f: &str| e.model.asks.iter().any(|a| a.code.to_string() == "X017" && a.at.to_string() == format!("Door::{f}"));
    assert!(!asked("opens") && asked("stays"), "{:?}", e.model.asks);
}

/// All a claim's function reaches counts: a function with a body that
/// Mitra did not compile keeps the proof from the code; one the model
/// gives no body holds it by its claims, and so by what tests them.
#[test]
fn what_it_calls_is_held_too() {
    let m = model();
    let e = told(&m, &["stays"], Ledger::default());
    assert_eq!(of(&e, "stays::guest").0, Verdict::Unsupported);
    // Two functions compiled are one word of the compiler.
    let e = told(&m, &["stays", "opens"], Ledger::default());
    assert_eq!(of(&e, "stays::guest"), (Verdict::Explained, 0.85));
    let e = told(&m, &["greets"], Ledger::default());
    assert_eq!(of(&e, "greets::owner").0, Verdict::Unsupported);
    let seen = measured(&m, "measure when Door::known(Who::Owner) then true by \"test:known\";");
    let e = told(&m, &["greets"], Ledger { measurements: seen, ..Ledger::default() });
    assert_eq!(of(&e, "known::owner"), (Verdict::Explained, 0.67));
    // As weak as the one test of what someone wrote.
    let (verdict, number) = of(&e, "greets::owner");
    assert_eq!(verdict, Verdict::Explained);
    assert!(number < 0.67, "{number}");
}

/// The compiler can be wrong: a run that disagrees contradicts its tie,
/// and a review that says the code is not the function leaves the proof
/// of the model alone.
#[test]
fn it_can_be_wrong() {
    let m = model();
    let seen = measured(&m, "measure when Door::opens(Who::Stranger) then true by \"test:opens\";");
    let e = told(&m, &["opens"], Ledger { measurements: seen, ..Ledger::default() });
    assert!(matches!(of(&e, "opens::stranger").0, Verdict::Contradicted { .. }), "{:?}", of(&e, "opens::stranger"));
    let blamed = mitra_lang::blame::blame(&m, &e, &Default::default());
    let drops_the_tie = |d: &mitra_lang::blame::Diagnosis| format!("{d:?}").contains(COMPILER);
    assert!(blamed.diagnoses.iter().any(drops_the_tie), "{:?}", blamed.diagnoses);

    let not_it = Review { prop: Path::to(&["Door", "opens"]), from: None, holds: false, by: "human:ann".to_string(), seeing: vec![], pin: None };
    let e = told(&m, &["opens"], Ledger { reviews: vec![not_it], ..Ledger::default() });
    assert!(!matches!(of(&e, "opens::stranger").0, Verdict::Explained));
}

/// Only a function with a body is compiled, and no store may say it.
#[test]
fn only_a_body_is_compiled() {
    let m = model();
    let ledger = Ledger { compiled: ties(&m, &["known"]), ..Ledger::default() };
    assert!(evidence::check(&m, &ledger).iter().any(|e| e.code == V009));
    let line = format!("review Door::opens holds by \"{COMPILER}\";");
    let read = mitra_lang::store::read_store("s", &line, &m, &m.ties);
    let refused = match read {
        Ok((ledger, _)) => !evidence::check(&m, &ledger).is_empty(),
        Err(_) => true,
    };
    assert!(refused);
}
