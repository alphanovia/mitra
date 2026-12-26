//! Numbers (`src/numbers.rs`): Subjective Logic on counts, read after
//! judging. One taking, fused takings, a proposition from its rests,
//! and blame ranked by doubt.

use mitra_lang::blame::{blame, Suspect};
use mitra_lang::check::check;
use mitra_lang::evidence::{Ledger, Measurement};
use mitra_lang::explain::{self, explain, CHECK, LINK, MODEL, PATH, SHOWS};
use mitra_lang::judgement::{Prop, Taking, Term};
use mitra_lang::model::{Model, Path};
use mitra_lang::numbers::{fused, Numbers, Settings};
use mitra_lang::parse::parse;
use mitra_lang::simulation::Value;
use std::collections::BTreeSet;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}
fn taking(value: bool, count: u64, by: &str) -> Taking {
    Taking {
        prop: Prop::Named("p".to_string()),
        value,
        count,
        by: by.to_string(),
    }
}
fn div() -> Model {
    let path = format!(
        "{}/examples/div/tied.mitra",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../..")
    );
    let model = parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    // Its ties are in its store: the model writes none.
    let store = path.replace("div/tied.mitra", "div/tied.store.mitra").replace("fall/fall.mitra", "fall/evidence.mitra");
    let model = mitra_lang::store::tied(&model, &std::fs::read_to_string(store).unwrap()).unwrap().0;
    assert_eq!(check(&model), vec![]);
    model
}
fn divided(a: i64, b: i64, q: i64, count: u64) -> Measurement {
    let path = |p: &str| Path::to(&p.split("::").collect::<Vec<_>>());
    Measurement {
        inputs: vec![
            (path("calc::div::a"), Value::Int(a.into())),
            (path("calc::div::b"), Value::Int(b.into())),
        ],
        outputs: vec![(path("calc::div::q"), Value::Int(q.into()))],
        seen: true,
        count,
        by: format!("test:div_{a}_{b}"),
        effects: Default::default(),
        world: Default::default(),
    }
}

/// 97 runs for, 3 against, a prior weight of 2.
#[test]
fn takings_fused() {
    let s = Settings::default();
    let b = fused(
        &[taking(true, 97, "test:a"), taking(false, 3, "test:a")],
        &s,
    );
    assert!(near(b.b, 97.0 / 102.0));
    assert!(near(b.d, 3.0 / 102.0));
    assert!(near(b.u, 2.0 / 102.0));
    assert!(near(b.expected(), 97.0 / 102.0 + 0.5 * 2.0 / 102.0));
    // What the model alone says weighs nothing: the base rate.
    let m = fused(&[taking(true, 0, MODEL)], &s);
    assert_eq!((m.b, m.u, m.expected()), (0.0, 1.0, 0.5));
    // A voice weighed twice: one count is two runs.
    let heavy = Settings {
        voices: [("human:ana".to_string(), 2.0)].into(),
        ..Settings::default()
    };
    let h = fused(&[taking(true, 1, "human:ana")], &heavy);
    assert!(near(h.b, 2.0 / 4.0));
}

/// Each kind of evidence weighs what the settings say: a checker's proof
/// 10, a review or a run 1; a link or a checker's verdict no one reviewed,
/// nothing. The settings weigh a kind, and a voice, otherwise.
#[test]
fn a_piece_of_evidence_weighs_by_its_kind() {
    let s = Settings::default();
    for (by, weighs) in [(CHECK, 10.0), (PATH, 1.0), ("test:a", 1.0), ("human:ana", 1.0)] {
        let b = fused(&[taking(true, 1, by)], &s);
        assert!(near(b.b, weighs / (weighs + 2.0)), "{by}: {b:?}");
    }
    let mut proofs = Settings::default();
    proofs.weights.proof = 4.0;
    assert!(near(fused(&[taking(true, 1, CHECK)], &proofs).b, 4.0 / 6.0));
    for by in [LINK, SHOWS] {
        let b = fused(&[taking(true, 1, by)], &s);
        assert_eq!(b.b, 0.0, "{by}: {b:?}");
    }
    let told = Settings {
        voices: [(CHECK.to_string(), 3.0)].into(),
        ..Settings::default()
    };
    assert!(near(fused(&[taking(true, 1, CHECK)], &told).b, 3.0 / 5.0));
}

/// A proposition from its rests: one test at a point is a third of a
/// belief; the all of a hundred points by its cases, the product.
#[test]
fn propositions_from_their_rests() {
    let model = div();
    let mut ledger = Ledger::default();
    for a in 0..10 {
        for b in 0..10 {
            let q = if b == 0 { 0 } else { a / b };
            ledger.measurements.push(divided(a, b, q, 1));
        }
    }
    let e = explain(&model, &ledger, &explain::Settings::default());
    let n = Numbers::of(&e, &Settings::default());
    let at = Prop::Correct {
        function: "calc::div".to_string(),
        at: Term::Point(vec![Value::Int(6.into()), Value::Int(2.into())]),
    };
    let b = n.prop(&at);
    assert!(near(b.b, 1.0 / 3.0), "{b:?}");
    assert!(near(b.expected(), 2.0 / 3.0));
    // The all: a conjunction of a hundred uncertain points, uncertain.
    let all = e
        .verdicts
        .iter()
        .find(|v| matches!(v.prop, Prop::All { .. }))
        .unwrap();
    let b = n.prop(&all.prop);
    assert!(b.b < 1e-3, "{b:?}");
    assert!(near(b.b + b.d + b.u, 1.0));
}

/// A claim a failed test contradicts through its tie, which only the
/// model says: some disbelief all the same (a plain product of beliefs
/// would give none, the tie's belief being 0).
#[test]
fn a_contradiction_through_what_the_model_alone_says() {
    let model = div();
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(7, 2, 4, 1)],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &explain::Settings::default());
    let n = Numbers::of(&e, &Settings::default());
    let spec = n.prop(&Prop::Named("calc::div::spec".to_string()));
    assert!(spec.d > 0.05, "{spec:?}");
    assert!(near(spec.b + spec.d + spec.u, 1.0));
}

/// Blame by doubt: one failed run is more doubtful than a tie another run
/// agreed with and a rule nothing shows, both wrong; a failed test of one run against 97 that
/// passed at the same point is the first suspect.
#[test]
fn blame_ranked_by_doubt() {
    let model = div();
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(7, 2, 4, 1), divided(6, 2, 3, 1)],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &explain::Settings::default());
    let b = blame(&model, &e, &mitra_lang::blame::Settings::default());
    let n = Numbers::of(&e, &Settings::default());
    let ranked = n.rank(&b);
    assert_eq!(
        ranked[0].0.suspects,
        BTreeSet::from([Suspect::Measurement(0)])
    );
    assert!(near(ranked[0].1, 1.0 / 3.0), "{}", ranked[0].1);
    // The tie another run agreed with, and the rule nothing shows.
    assert!(near(ranked[1].1, 1.0 / 3.0 * 1.0 / 2.0), "{ranked:?}");
    // Now 97 runs at the failed point say div gives 3: the one that saw
    // 4 is the least likely right, and the first suspect.
    let mut many = divided(7, 2, 3, 97);
    many.by = "test:div_7_2_again".to_string();
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(7, 2, 4, 1), many],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &explain::Settings::default());
    let b = blame(&model, &e, &mitra_lang::blame::Settings::default());
    let n = Numbers::of(&e, &Settings::default());
    let ranked = n.rank(&b);
    assert_eq!(
        ranked[0].0.suspects,
        BTreeSet::from([Suspect::Measurement(0)])
    );
    assert!(ranked[0].1 > 0.9, "{}", ranked[0].1);
}
