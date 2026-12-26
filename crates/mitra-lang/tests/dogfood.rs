//! The dogfood: tests that measure core2 against its own model,
//! the dogfood model, `src/*.mitra` beside the code (`src/bin/mitra.mitra`
//! the whole). Each `// mitra: measures` comment is a row
//! of the model; the test checks every value of it. Rows are exact, the
//! code's f64 is compared within `NEAR`.

use mitra_lang::judgement::{Prop, State, Taking};
use mitra_lang::numbers::{fused, Belief, Settings};
use mitra_lang::simulation::Rational;

/// How close an f64 must be to the exact value of a row.
const NEAR: f64 = 1e-12;

fn q(n: i64, d: i64) -> Rational {
    Rational::new(n, d).unwrap()
}

fn state(t: bool, f: bool) -> State {
    State::told(t, f)
}

// ------------------------------------------------------------- simulation

// mitra: measures simulation::plus (1/2, 1/3) -> 5/6
#[test]
fn dogfood_plus() {
    assert_eq!(q(1, 2).plus(&q(1, 3)), q(5, 6));
}

// mitra: measures simulation::minus (1/2, 1/3) -> 1/6
#[test]
fn dogfood_minus() {
    assert_eq!(q(1, 2).minus(&q(1, 3)), q(1, 6));
}

// mitra: measures simulation::times (2/3, 3/4) -> 1/2
#[test]
fn dogfood_times() {
    assert_eq!(q(2, 3).times(&q(3, 4)), q(1, 2));
}

// mitra: measures simulation::over (1/2, 1/4) -> Some(2.0)
// mitra: measures simulation::over (1/2, 0.0) -> None
#[test]
fn dogfood_over() {
    assert_eq!(q(1, 2).over(&q(1, 4)), Some(q(2, 1)));
    assert_eq!(q(1, 2).over(&q(0, 1)), None);
}

// mitra: measures simulation::abs (-3/2) -> 3/2
// mitra: measures simulation::abs (3/2) -> 3/2
// mitra: measures simulation::abs (0.0) -> 0.0
#[test]
fn dogfood_abs() {
    assert_eq!(q(-3, 2).abs(), q(3, 2));
    assert_eq!(q(3, 2).abs(), q(3, 2));
    assert_eq!(q(0, 1).abs(), q(0, 1));
}

// --------------------------------------------------------------- location

fn at(names: &[&str]) -> mitra_lang::location::Location {
    mitra_lang::location::Location {
        path: names.iter().map(|n| n.to_string()).collect(),
    }
}

// Text now has a value (finding 3, step 3): `within` is measured.
// mitra: implements model::prefix_runs
// mitra: measures model::within (Location { path: ["lab", "tower"] }, Location { path: ["lab"] }) -> true
// mitra: measures model::within (Location { path: ["lab"] }, Location { path: ["lab", "tower"] }) -> false
// mitra: measures model::within (Location { path: ["été"] }, Location { path: ["ét"] }) -> false
// mitra: measures model::within (Location { path: [] }, Location { path: [] }) -> true
#[test]
fn dogfood_within() {
    use mitra_lang::location::within;
    assert!(within(&at(&["lab", "tower"]), &at(&["lab"])));
    assert!(!within(&at(&["lab"]), &at(&["lab", "tower"])));
    assert!(!within(&at(&["été"]), &at(&["ét"])));
    assert!(within(&at(&[]), &at(&[])));
}

/// The claims of `model::within` in src/model.mitra, at every pair of the
/// 121 locations of up to four names, empty and accented ones among them.
#[test]
fn dogfood_within_claims_everywhere() {
    use mitra_lang::location::within;
    let names = ["", "ét", "été"];
    let mut all = vec![vec![]];
    let mut last = all.clone();
    for _ in 0..4 {
        last = last.iter().flat_map(|l| names.map(|n| [l.as_slice(), &[n]].concat())).collect();
        all.extend(last.clone());
    }
    assert_eq!(all.len(), 121);
    for a in &all {
        // model::itself
        assert!(within(&at(a), &at(a)));
        for b in &all {
            // within::root, and what the body says: `a` goes on from `b`
            assert!(!b.is_empty() || within(&at(a), &at(b)));
            assert_eq!(within(&at(a), &at(b)), a.len() >= b.len() && a[..b.len()] == b[..]);
        }
    }
}

// -------------------------------------------------------------- judgement

// mitra: measures judgement::told (true, false) -> State::True
// mitra: measures judgement::told (true, true) -> State::Conflict
#[test]
fn dogfood_told() {
    assert_eq!(State::told(true, false), State::True);
    assert_eq!(State::told(true, true), State::Conflict);
}

// mitra: measures judgement::sides (State::False) -> (false, true)
#[test]
fn dogfood_sides() {
    assert_eq!(State::False.sides(), (false, true));
}

// mitra: measures judgement::and (State::True, State::Conflict) -> State::Conflict
// mitra: measures judgement::and (State::True, State::Unknown) -> State::Unknown
#[test]
fn dogfood_and() {
    assert_eq!(state(true, false).and(state(true, true)), State::Conflict);
    assert_eq!(state(true, false).and(state(false, false)), State::Unknown);
}

// mitra: measures judgement::join (State::True, State::False) -> State::Conflict
#[test]
fn dogfood_join() {
    assert_eq!(State::True.join(State::False), State::Conflict);
}

// mitra: measures judgement::negate (State::True) -> State::False
#[test]
fn dogfood_negate() {
    assert_eq!(!State::True, State::False);
}

// ---------------------------------------------------------------- numbers

fn taking(value: bool, count: u64) -> Taking {
    Taking {
        prop: Prop::Named("p".to_string()),
        value,
        count,
        by: "test:dogfood".to_string(),
    }
}

fn is(o: Belief, b: f64, d: f64, u: f64, a: f64, expected: f64) {
    for (got, want) in [
        (o.b, b),
        (o.d, d),
        (o.u, u),
        (o.a, a),
        (o.expected(), expected),
    ] {
        assert!((got - want).abs() < NEAR, "{o:?}");
    }
}

// mitra: measures numbers::fused (97.0, 3.0, 2.0, 1/2) -> Belief { b: 97/102, d: 1/34, u: 1/51, a: 1/2 }
#[test]
fn dogfood_fused() {
    let two = Settings { prior_weight: 2.0, ..Settings::default() };
    let b = fused(&[taking(true, 97), taking(false, 3)], &two);
    is(b, 97.0 / 102.0, 1.0 / 34.0, 1.0 / 51.0, 0.5, 49.0 / 51.0);
}

// mitra: measures numbers::fused (0.0, 0.0, 2.0, 1/2) -> Belief { b: 0.0, d: 0.0, u: 1.0, a: 1/2 }
#[test]
fn dogfood_fused_nothing() {
    is(fused(&[], &Settings { prior_weight: 2.0, ..Settings::default() }), 0.0, 0.0, 1.0, 0.5, 0.5);
}

// mitra: measures numbers::fused (1.0, 1.0, 0.0, 1/4) -> Belief { b: 1/2, d: 1/2, u: 0.0, a: 1/4 }
#[test]
fn dogfood_fused_no_prior() {
    let s = Settings {
        prior_weight: 0.0,
        base_rate: 0.25,
        ..Settings::default()
    };
    is(
        fused(&[taking(true, 1), taking(false, 1)], &s),
        0.5,
        0.5,
        0.0,
        0.25,
        0.5,
    );
}

// ------------------------------------------- judgement, every point

/// The claims of `judgement::and`, `join` and `negate` in src/judgement.mitra,
/// at every one of the 16 (or 4) points: the store reviews each claim
/// by this test's voice.
#[test]
fn dogfood_state_claims_everywhere() {
    let all = [State::Unknown, State::True, State::False, State::Conflict];
    for x in all {
        let (xt, xf) = x.sides();
        let (nt, nf) = (!x).sides();
        // negate::swaps
        assert!(nt == xf && nf == xt);
        for y in all {
            let (yt, yf) = y.sides();
            let (zt, zf) = x.and(y).sides();
            // and::false_wins, and::true_needs_both
            assert_eq!(xf || yf, zf);
            assert!(!zt || (xt && yt));
            let (jt, jf) = x.join(y).sides();
            // join::keeps
            assert!((!xt || jt) && (!xf || jf) && (!yt || jt) && (!yf || jf));
        }
    }
}

// ---------------------------------------------- settings, their defaults

// mitra: measures agree::agree_defaults () -> agree::Settings { points: 64, splits: 4, budget: Budget { steps: 100000, depth: 1000 }, length: 3, height: 3, .. }
#[test]
fn dogfood_agree_defaults() {
    let s = mitra_lang::agree::Settings::default();
    assert_eq!((s.points, s.splits, s.length, s.height), (64, 4, 3, 3));
    assert_eq!((s.budget.steps, s.budget.depth), (100_000, 1_000));
}

// mitra: measures parse::parse_defaults () -> parse::Settings { depth: 2000 }
#[test]
fn dogfood_parse_defaults() {
    assert_eq!(mitra_lang::parse::Settings::default().depth, 2000);
}

// mitra: measures explain::explain_defaults () -> explain::Settings { rounds: 64, cases: 1024, rests: 1024, budget: Budget { steps: 100000, depth: 1000 }, points: 64, runs: true, asks: 20, agree: agree::Settings { points: 64, splits: 4, budget: Budget { steps: 100000, depth: 1000 }, length: 3, height: 3, .. }, e2e_blocking: false, strength_blocking: false, .. }
#[test]
fn dogfood_explain_defaults() {
    let s = mitra_lang::explain::Settings::default();
    assert_eq!((s.rounds, s.cases, s.rests, s.points), (64, 1024, 1024, 64));
    assert_eq!((s.runs, s.asks, s.e2e_blocking, s.strength_blocking, s.agree.clone()), (true, 20, false, false, mitra_lang::agree::Settings::default()));
    assert_eq!((s.budget.steps, s.budget.depth), (100_000, 1_000));
}

// mitra: measures simulation::budget_defaults () -> Budget { steps: 100000, depth: 1000 }
#[test]
fn dogfood_budget_defaults() {
    let b = mitra_lang::simulation::Budget::default();
    assert_eq!((b.steps, b.depth), (100_000, 1_000));
}

// mitra: measures blame::blame_defaults () -> blame::Settings { diagnoses: 10, tries: 100000 }
#[test]
fn dogfood_blame_defaults() {
    let s = mitra_lang::blame::Settings::default();
    assert_eq!((s.diagnoses, s.tries), (10, 100_000));
}

// ------------------------------------------- whole numbers, every point

/// The claims of `simulation::divide` and `simulation::kept`, at every
/// whole number around the ends of a byte, in each setting:
/// `experiments/verus/arithmetic.rs` proves the same of a copy of them.
#[test]
fn dogfood_whole_numbers_everywhere() {
    use mitra_lang::simulation::{Arithmetic, Division, Machine, Overflow};
    use num_bigint::BigInt;
    let around = -300i64..=300;
    for division in [Division::TowardZero, Division::Floor] {
        let a = Arithmetic { division, ..Arithmetic::default() };
        for x in around.clone() {
            for y in (-20..=20).filter(|y| *y != 0) {
                let (q, r) = a.divide(&BigInt::from(x), &BigInt::from(y));
                let (q, r) = (i64::try_from(&q).unwrap(), i64::try_from(&r).unwrap());
                // divide::back, divide::smaller, divide::rounded
                assert_eq!(x, y * q + r);
                assert!(r.abs() < y.abs());
                let like = match division {
                    Division::TowardZero => x,
                    Division::Floor => y,
                };
                assert!(r == 0 || (r < 0) == (like < 0));
            }
        }
    }
    for overflow in [Overflow::Fail, Overflow::Wrap, Overflow::Clamp] {
        let a = Arithmetic { overflow, ..Arithmetic::default() };
        for name in ["u8", "i8"] {
            let m = Machine::named(name).unwrap();
            let (low, high) = if name == "u8" { (0, 255) } else { (-128, 127) };
            for n in -1000..=1000i64 {
                let k = a.kept(&m, BigInt::from(n)).map(|k| i64::try_from(&k).unwrap());
                // kept::inside, kept::unchanged, kept::fails_only_when_told
                assert!(k.is_none_or(|k| low <= k && k <= high));
                assert!(!(low <= n && n <= high) || k == Some(n));
                assert!(k.is_some() || overflow == Overflow::Fail);
            }
        }
    }
}

// ------------------------------------------------- explain, every case

/// Each case of `explain::correct`, on a function made to have it: what
/// the measurement takes of the function at its point.
// mitra: implements explain::measured_runs
#[test]
fn measured_runs() {
    use mitra_lang::{check::check, explain, parse::parse, store};
    const SOURCE: &str = "environment D { fn put(n: integer) -> u: integer; }
subject c {
    fn twice(n: integer) -> m: integer { n + n }
    fn never(n: integer) -> m: integer { n / 0 }
    fn asks(n: integer) -> m: integer { D::put(n) }
    fn grows(n: integer) -> m: integer where { claim more: n < m; }
    fn said(n: integer) -> m: integer;
}";
    let mut m = parse(SOURCE).unwrap();
    assert_eq!(check(&m), vec![]);
    let ties: String = ["twice", "never", "asks", "grows", "said"].iter().map(|f| format!("tie c::{f} at \"src/lib.rs/{f}\";\n")).collect();
    m = store::tied(&m, &format!("{ties}tie D::put at \"src/lib.rs/put\";")).unwrap().0;
    let rows = [
        // What the system gave.
        ("twice", 4, "", true, "Same", Some(true)),
        ("twice", 5, "", true, "Other", Some(false)),
        ("never", 5, "", true, "Faulted", Some(false)),
        ("asks", 5, "", true, "Undecided", None),
        ("grows", 1, "", true, "Broken", Some(false)),
        ("grows", 3, "", true, "Kept", Some(true)),
        ("said", 3, "", true, "Unread", None),
        // What a test expected, and the system did not give.
        ("twice", 4, "", false, "Same", Some(false)),
        ("twice", 5, "", false, "Other", None),
        ("never", 5, "", false, "Faulted", None),
        // A call the model's run does not make.
        ("twice", 4, ", D::put(_)", true, "Same", Some(false)),
    ];
    for (f, gave, call, seen, expected, want) in rows {
        let failed = if seen { "" } else { " failed" };
        let line = format!("measure when c::{f}(2) then {gave}{call}{failed} by \"test:a\";");
        let (ledger, refused) = store::read_store("store", &line, &m, &m.ties).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert_eq!(refused, vec![], "{line}");
        let e = explain::explain(&m, &ledger, &explain::Settings::default());
        let at = mitra_lang::parse::parse_prop(&format!("correct(c::{f}, (2))"), &m).unwrap();
        // For or against, whatever the ties it went through add.
        let got = e.opinions.get(&at).and_then(|o| match (o.rests_for().is_empty(), o.rests_against().is_empty()) {
            (true, true) => None,
            (_, false) => Some(false),
            (false, true) => Some(true),
        });
        println!("mitra: row measurement ({seen}, explain::Expected::{expected}, {}) -> {got:?}", !call.is_empty());
        assert_eq!(got, want, "{line} {expected}");
    }
}

/// Each source of a taking, and how far blame trusts it.
// mitra: implements blame::trusted_runs
// mitra: measures blame::kind (blame::Source::Model) -> 0
// mitra: measures blame::kind (blame::Source::Measurement(0)) -> 1
// mitra: measures blame::kind (blame::Source::Review(0)) -> 2
// mitra: measures blame::kind (blame::Source::Proof) -> 4
// mitra: measures blame::kind (blame::Source::Written) -> 3
// mitra: measures blame::kind (blame::Source::Link) -> 0
// mitra: measures blame::kind (blame::Source::Named) -> 4
// mitra: measures blame::kind (blame::Source::Path(0)) -> 0
// mitra: measures blame::kind (blame::Source::Ruling(0)) -> 1
// mitra: measures blame::kind (blame::Source::Shows) -> 0
// mitra: measures blame::kind (blame::Source::Lent) -> 0
// mitra: measures blame::kind (blame::Source::Prover(0)) -> 4
// mitra: measures blame::kind (blame::Source::Compiler(0)) -> 4
// mitra: measures blame::kind (blame::Source::World) -> 0
#[test]
fn dogfood_kind() {
    use mitra_lang::blame::{kind, Suspect};
    use mitra_lang::explain::{Explanation, Source};
    for (source, want) in [
        (Source::Model, 0),
        (Source::Measurement(0), 1),
        (Source::Review(0), 2),
        (Source::Proof, 4),
        (Source::Written, 3),
        (Source::Link, 0),
        (Source::Named, 4),
        (Source::Path(0), 0),
        (Source::Ruling(0), 1),
        (Source::Shows, 0),
        (Source::Lent, 0),
        (Source::Prover(0), 4),
        (Source::Compiler(0), 4),
        (Source::World, 0),
    ] {
        let mut e = Explanation::default();
        e.sources.insert(taking(true, 1), source);
        assert_eq!(kind(&e, &Suspect::Taking(taking(true, 1))), want);
    }
}

// ------------------------------------------------------- trust, its steps

// mitra: measures trust::added (0.0, 1.0, 2.0) -> 1/3
// mitra: measures trust::added (1.0, 1.0, 2.0) -> 1/4
// mitra: measures trust::added (0.0, 10.0, 2.0) -> 5/6
// mitra: measures trust::added (0.0, 0.0, 2.0) -> 0.0
#[test]
fn dogfood_added() {
    use mitra_lang::trust::added;
    for (before, weight, want) in [(0.0, 1.0, 1.0 / 3.0), (1.0, 1.0, 0.25), (0.0, 10.0, 5.0 / 6.0), (0.0, 0.0, 0.0)] {
        assert!((added(before, weight, 2.0) - want).abs() < NEAR, "{before} {weight}");
    }
}

// mitra: measures trust::split (1/3, 1.0, 1/4) -> 1/2
// mitra: measures trust::split (1/3, 1/3, 0.0) -> 1/9
#[test]
fn dogfood_split() {
    use mitra_lang::trust::split;
    for (w, good, wrong, want) in [(1.0 / 3.0, 1.0, 0.25, 0.5), (1.0 / 3.0, 1.0 / 3.0, 0.0, 1.0 / 9.0)] {
        assert!((split(w, good, wrong) - want).abs() < NEAR, "{w} {good} {wrong}");
    }
}

// mitra: measures trust::word (2/3, 7/10, 17/20) -> trust::Word::Fragile
// mitra: measures trust::word (3/4, 7/10, 17/20) -> trust::Word::Firm
// mitra: measures trust::word (11/12, 7/10, 17/20) -> trust::Word::Strong
#[test]
fn dogfood_word() {
    use mitra_lang::strength::Strength;
    let s = Settings::default();
    assert_eq!((s.firm, s.strong), (0.7, 0.85));
    for (number, want) in [(2.0 / 3.0, Strength::Fragile), (0.75, Strength::Firm), (11.0 / 12.0, Strength::Strong)] {
        assert_eq!(s.word(number), want, "{number}");
    }
}

// mitra: measures Weights::of (Weights { test: 1.0, review: 1.0, eval: 2.0, proof: 10.0, compiler: 10.0 }, Evidence::Eval) -> 2.0
#[test]
fn dogfood_weights() {
    use mitra_lang::numbers::Evidence;
    let w = Settings::default().weights;
    let of = [Evidence::Test, Evidence::Review, Evidence::Eval, Evidence::Proof].map(|k| w.of(k));
    assert_eq!(of, [1.0, 1.0, 2.0, 10.0]);
}
