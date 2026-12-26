//! A check does not outweigh the test it came from (finding 18): the
//! rules explain writes from a measurement have what the run gave as a
//! premise, taken by the test, so what they give weighs what the test
//! weighs, and the test is on the line.

use mitra_lang::check::check;
use mitra_lang::evidence::{Ledger, Measurement, Review};
use mitra_lang::explain::{explain, Explanation, Settings, Source, CHECK};
use mitra_lang::judgement::{Prop, Term};
use mitra_lang::model::{Model, Path};
use mitra_lang::numbers::{self, Numbers};
use mitra_lang::parse::parse;
use mitra_lang::simulation::Value;

const TIE: &str = "calc::div at src/lib.rs/div";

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
fn path(p: &str) -> Path {
    Path::to(&p.split("::").collect::<Vec<_>>())
}
fn int(n: i64) -> Value {
    Value::Int(n.into())
}
fn divided(a: i64, b: i64, q: i64, count: u64) -> Measurement {
    Measurement {
        inputs: vec![
            (path("calc::div::a"), int(a)),
            (path("calc::div::b"), int(b)),
        ],
        outputs: vec![(path("calc::div::q"), int(q))],
        seen: true,
        count,
        by: format!("test:div_{a}_{b}"),
        effects: Default::default(),
        world: Default::default(),
    }
}
fn tie_reviewed() -> Review {
    Review {
        from: None,
        seeing: vec![],
        pin: None,
        prop: path("calc::div"),
        holds: true,
        by: "agent:a".to_string(),
    }
}
fn correct(a: i64, b: i64) -> Prop {
    Prop::Correct {
        function: "calc::div".to_string(),
        at: Term::Point(vec![int(a), int(b)]),
    }
}
fn voices(e: &Explanation, p: &Prop) -> Vec<String> {
    let n = Numbers::of(e, &numbers::Settings::default());
    let (r_for, _) = n.strongest_rests(p);
    let mut by: Vec<String> = r_for.unwrap().iter().map(|t| t.by.clone()).collect();
    by.sort();
    by.dedup();
    by
}

/// With the tie reviewed, the point the test measured rests on the test:
/// no stronger than the test with the review alone.
#[test]
fn the_test_is_in_what_the_check_gives() {
    let m = div();
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(6, 2, 3, 1)],
        reviews: vec![tie_reviewed()],
        rulings: vec![],
    };
    let e = explain(&m, &ledger, &Settings::default());
    let p = correct(6, 2);
    assert!(
        voices(&e, &p).contains(&"test:div_6_2".to_string()),
        "{:?}",
        voices(&e, &p)
    );
    let n = Numbers::of(&e, &numbers::Settings::default());
    // One run of a test, alone: 0.83. The rule does not lift it.
    let b = n.prop(&p);
    assert!(b.expected() < 0.84, "{b:?}");
    // The claim's instance too: what the run gave is one of its premises.
    let spec = Prop::Named("calc::div::spec at (6, 2)".to_string());
    let rules = &e.opinions[&spec];
    assert!(rules
        .rests_for()
        .iter()
        .any(|r| r.iter().any(|t| t.by == CHECK)));
    assert!(rules
        .rests_for()
        .iter()
        .filter(|r| r.iter().any(|t| t.by == CHECK))
        .all(|r| r.iter().any(|t| t.by == "test:div_6_2")));
}

/// What the run gave is taken by the test, with its count, as part of
/// the measurement: one suspect with what it saw.
#[test]
fn what_the_run_gave_is_the_tests() {
    let m = div();
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(6, 2, 3, 3)],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&m, &ledger, &Settings::default());
    let gave = Prop::Named("a run gave calc::div at (6, 2)".to_string());
    let taken: Vec<(&str, u64, Source)> = e
        .sources
        .iter()
        .filter(|(t, _)| t.prop == gave)
        .map(|(t, s)| (t.by.as_str(), t.count, *s))
        .collect();
    assert_eq!(taken, vec![("test:div_6_2", 3, Source::Measurement(0))]);
    // It gives no verdict line of its own.
    assert!(!e.verdicts.iter().any(|v| v.prop == gave));
    // The written rule has it as a premise, with the tie.
    let rule = e
        .verdicts
        .iter()
        .find(|v| matches!(&v.prop, Prop::Correct { .. }))
        .unwrap();
    assert_eq!(rule.prop, correct(6, 2));
    let tie = Prop::Named(TIE.to_string());
    let o = &e.opinions[&correct(6, 2)];
    assert!(o
        .rests_for()
        .iter()
        .any(|r| r.iter().any(|t| t.prop == gave) && r.iter().any(|t| t.prop == tie)));
}

/// A function with no value in the model, decided by its claims: what
/// the run gave is taken all the same, a premise of each claim's rule.
#[test]
fn claims_alone_take_what_the_run_gave() {
    let m = parse(
        "subject s {
            fn f(x: integer) -> y: integer where {
                claim up: y > x;
            }
        }",
    )
    .unwrap();
    let m = mitra_lang::store::tied(&m, "tie s::f at \"src/lib.rs/f\";").unwrap().0;
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![Measurement {
            inputs: vec![(path("s::f::x"), int(1))],
            outputs: vec![(path("s::f::y"), int(2))],
            seen: true,
            count: 1,
            by: "test:t".to_string(),
            effects: Default::default(),
            world: Default::default(),
        }],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&m, &ledger, &Settings::default());
    let gave = Prop::Named("a run gave s::f at (1)".to_string());
    assert!(e.sources.keys().any(|t| t.prop == gave && t.by == "test:t"));
    let instance = Prop::Named("s::f::up at (1)".to_string());
    let o = &e.opinions[&instance];
    assert!(o
        .rests_for()
        .iter()
        .any(|r| r.iter().any(|t| t.by == CHECK)));
    assert!(o
        .rests_for()
        .iter()
        .filter(|r| r.iter().any(|t| t.by == CHECK))
        .all(|r| r.iter().any(|t| t.prop == gave)));
}

/// A claim the run could not decide leaves the function's correctness
/// unsaid: what the run gave is taken all the same, for the claims it
/// decided.
#[test]
fn a_claim_undecided_still_takes_what_the_run_gave() {
    let m = parse(
        "subject s {
            fn g(x: integer) -> z: integer;
            fn f(x: integer) -> y: integer where {
                claim up: y > x;
                claim odd: g(x) == y;
            }
        }",
    )
    .unwrap();
    let m = mitra_lang::store::tied(&m, "tie s::f at \"src/lib.rs/f\";").unwrap().0;
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![Measurement {
            inputs: vec![(path("s::f::x"), int(1))],
            outputs: vec![(path("s::f::y"), int(2))],
            seen: true,
            count: 1,
            by: "test:t".to_string(),
            effects: Default::default(),
            world: Default::default(),
        }],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&m, &ledger, &Settings::default());
    assert!(e.hints.iter().any(|h| h.code.to_string() == "X024"));
    assert!(!e
        .verdicts
        .iter()
        .any(|v| matches!(&v.prop, Prop::Correct { .. })));
    let gave = Prop::Named("a run gave s::f at (1)".to_string());
    assert!(e.sources.keys().any(|t| t.prop == gave && t.by == "test:t"));
}

/// The claims of `read_once` in src/explain.mitra, at four runs in a row
/// of two inputs, two results, two voices and two counts: what explain takes
/// of the function at a point is one taking for each voice and result, the
/// counts of its runs added.
#[test]
fn runs_alike_are_read_as_one() {
    use mitra_lang::explain::Source;
    let m = mitra_lang::parse::parse("subject a { fn f(x: integer) -> y: integer { x } }").unwrap();
    let m = mitra_lang::store::tied(&m, "tie a::f at \"src/lib.rs/f\";").unwrap().0;
    type Run = (i64, i64, usize);
    let line = |(says, by, count): &Run| {
        let (x, off) = (says % 2, says / 2);
        format!("measure when a::f({x}) then {} count {count} by \"human:v{by}\";", x + off)
    };
    let of = |k: usize| -> Run { ((k % 4) as i64, (k / 4 % 2) as i64, 1 + 2 * (k / 8 % 2)) };
    for k in 0..16usize.pow(4) {
        // One in 53 of the 65,536, which leaves no kind of run out.
        if k % 53 != 0 {
            continue;
        }
        let runs: Vec<Run> = (0..4).map(|i| of(k / 16usize.pow(i) % 16)).collect();
        let text: Vec<String> = runs.iter().map(line).collect();
        let (ledger, findings) = mitra_lang::store::read_store("s", &text.join("\n"), &m, &m.ties).unwrap();
        assert!(findings.is_empty(), "{findings:?}");
        let e = mitra_lang::explain::explain(&m, &ledger, &Default::default());
        // Each run read: the place of the measurement it was read at.
        let mut read: std::collections::BTreeMap<usize, u64> = Default::default();
        // The function at a point only: a claim, or the tie, counts together
        // all the runs of a voice.
        for (t, s) in e.sources.iter().filter(|(t, _)| matches!(t.prop, Prop::Correct { .. })) {
            if let Source::Measurement(i) = s {
                assert_eq!(read.insert(*i, t.count).unwrap_or(t.count), t.count, "{text:?}");
            }
        }
        let alike = |a: &Run, b: &Run| a.0 == b.0 && a.1 == b.1;
        // read_once::each_read, read_once::apart
        for r in &runs {
            assert_eq!(read.keys().filter(|i| alike(&runs[**i], r)).count(), 1, "{text:?}: {read:?}");
        }
        // read_once::added, of each and so of all
        for (i, count) in &read {
            let sum: usize = runs.iter().filter(|r| alike(r, &runs[*i])).map(|r| r.2).sum();
            assert_eq!(*count, sum as u64, "{text:?}: {read:?}");
        }
        assert_eq!(read.values().sum::<u64>(), runs.iter().map(|r| r.2 as u64).sum::<u64>());
    }
}
