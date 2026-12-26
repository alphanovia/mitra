//! Explain (`src/explain.rs`): the model and the evidence, together. On
//! main's div, tests decide where it is correct, its claims at those
//! points, and its all by cases; a failed test contradicts what it went
//! through. Every code of suit `X` is given.

use mitra_lang::catalogue::{Suit, CATALOGUE};
use mitra_lang::check::check;
use mitra_lang::evidence::{Ledger, Measurement, Review};
use mitra_lang::explain::{explain, Explanation, Settings, Verdict, CHECK, MODEL};
use mitra_lang::judgement::{Prop, Term};
use mitra_lang::model::{Model, Path};
use mitra_lang::parse::{parse, parse_prop};
use mitra_lang::simulation::{Rational, Type, Value};

fn read(name: &str) -> Model {
    let file = match name {
        "div" => "examples/div/tied.mitra".to_string(),
        n => format!("examples/{n}/{n}.mitra"),
    };
    let path = format!("{}/{file}", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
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
fn real(n: i64, d: i64) -> Value {
    Value::Real(Rational::new(n, d).unwrap())
}
fn ports(these: &[(&str, Value)]) -> Vec<(Path, Value)> {
    these.iter().map(|(p, v)| (path(p), v.clone())).collect()
}
/// `div(a, b)` seen to give `q`, or not.
fn divided(a: i64, b: i64, q: i64, seen: bool) -> Measurement {
    Measurement {
        inputs: ports(&[("calc::div::a", int(a)), ("calc::div::b", int(b))]),
        outputs: ports(&[("calc::div::q", int(q))]),
        seen,
        count: 1,
        by: format!("test:div_{a}_{b}"),
        effects: Default::default(),
        world: Default::default(),
    }
}
fn right(a: i64, b: i64) -> i64 {
    match b {
        0 => 0,
        _ => a / b,
    }
}
fn correct(f: &str, at: &[Value]) -> Prop {
    Prop::Correct {
        function: f.to_string(),
        at: Term::Point(at.to_vec()),
    }
}
fn named(n: &str) -> Prop {
    Prop::Named(n.to_string())
}
/// The verdict on `prop`.
fn of(e: &Explanation, prop: &Prop) -> Verdict {
    let found = e.verdicts.iter().find(|v| &v.prop == prop);
    found
        .unwrap_or_else(|| panic!("no verdict on {prop:?}"))
        .verdict
        .clone()
}
fn everywhere(model: &Model) -> Prop {
    parse_prop(
        "all x in (a: 0..10, b: 0..10): correct(calc::div, x)",
        model,
    )
    .unwrap()
}
const TIE: &str = "calc::div at src/lib.rs/div";

/// A hundred tests, one at each point: div is correct everywhere, by
/// its cases, from the tests alone. What the model alone says stays
/// unsupported.
#[test]
fn a_hundred_tests_explain_div_everywhere() {
    let model = read("div");
    let mut ledger = Ledger::default();
    for a in 0..10 {
        for b in 0..10 {
            ledger.measurements.push(divided(a, b, right(a, b), true));
        }
    }
    let e = explain(&model, &ledger, &Settings::default());
    assert_eq!(e.findings, vec![]);
    assert_eq!(of(&e, &everywhere(&model)), Verdict::Explained);
    assert_eq!(
        of(&e, &correct("calc::div", &[int(6), int(2)])),
        Verdict::Explained
    );
    assert_eq!(
        of(&e, &named("calc::div::spec at (6, 2)")),
        Verdict::Explained
    );
    // Seen to hold at each run, the claim holds; the tie, as each run
    // agrees; the rule and the promise are only the model's to say.
    for p in ["calc::div::spec", TIE] {
        assert_eq!(of(&e, &named(p)), Verdict::Explained, "{p}");
    }
    for p in ["calc::div::everywhere", "calc::divides"] {
        assert_eq!(of(&e, &named(p)), Verdict::Unsupported, "{p}");
    }
    // The all rests on the hundred tests, and nothing else.
    let all = &e.opinions[&everywhere(&model)];
    let evidenced: Vec<_> = all
        .rests_for()
        .iter()
        .filter(|rest| rest.iter().all(|t| t.by != MODEL))
        .collect();
    assert_eq!(evidenced.len(), 1);
    assert_eq!(evidenced[0].len(), 100);
}

/// One test fails: it contradicts div at its point, the claim that
/// breaks there, the tie it went through, and the all with its rule.
/// The claim that holds there is not touched.
#[test]
fn a_failed_test_contradicts_what_it_went_through() {
    let model = read("div");
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(7, 2, 4, true), divided(6, 2, 3, true)],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &Settings::default());
    assert_eq!(e.findings, vec![]);
    let at_7_2 = correct("calc::div", &[int(7), int(2)]);
    let Verdict::Contradicted { against } = of(&e, &at_7_2) else {
        panic!("{:?}", of(&e, &at_7_2))
    };
    let by: Vec<Vec<&str>> = against
        .iter()
        .map(|rest| rest.iter().map(|t| t.by.as_str()).collect())
        .collect();
    assert_eq!(by, vec![vec!["test:div_7_2"]]);
    for p in [
        "calc::div::spec",
        TIE,
        "calc::div::everywhere",
        "calc::div::spec at (7, 2)",
    ] {
        assert!(
            matches!(of(&e, &named(p)), Verdict::Contradicted { .. }),
            "{p}: {:?}",
            of(&e, &named(p))
        );
    }
    assert!(matches!(
        of(&e, &everywhere(&model)),
        Verdict::Contradicted { .. }
    ));
    assert_eq!(
        of(&e, &named("calc::div::bounded at (7, 2)")),
        Verdict::Explained
    );
    assert_eq!(
        of(&e, &correct("calc::div", &[int(6), int(2)])),
        Verdict::Explained
    );
    // The tie is false from the test and the rule explain wrote, which
    // the checker takes: the rule's premises are what the run gave and
    // the tie, so the test is in it twice, what it gave and what it saw.
    let tie = &e.opinions[&named(TIE)];
    assert!(
        tie.rests_against().iter().any(|rest| {
            let mut by: Vec<&str> = rest.iter().map(|t| t.by.as_str()).collect();
            by.sort();
            by == vec![CHECK, "test:div_7_2", "test:div_7_2"]
        }),
        "{:?}",
        tie.rests_against()
    );
}

/// A failed test reads as one: what the model gives there was not seen.
#[test]
fn a_test_that_failed_where_the_model_gives_its_value() {
    let model = read("div");
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![divided(7, 2, 3, false)],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &Settings::default());
    assert!(matches!(
        of(&e, &correct("calc::div", &[int(7), int(2)])),
        Verdict::Contradicted { .. }
    ));
    // What the system gave is not known: its claims are not read.
    assert!(!e
        .verdicts
        .iter()
        .any(|v| v.prop == named("calc::div::spec at (7, 2)")));
}

/// A review takes its proposition; a review of a tied item, its tie.
#[test]
fn reviews_are_takings() {
    let model = read("div");
    let review = |p: &str, holds: bool| Review {
        from: None,
        seeing: vec!["test:read".to_string()],
        pin: None,
        prop: path(p),
        holds,
        by: "human:ana".to_string(),
    };
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![],
        reviews: vec![review("calc::div::spec", true), review("calc::div", false)],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &Settings::default());
    assert_eq!(of(&e, &named("calc::div::spec")), Verdict::Explained);
    assert!(matches!(of(&e, &named(TIE)), Verdict::Contradicted { .. }));
    // The ensure follows from the spec and a require in words, by a
    // link no one reviewed: unsupported, that link waiting. What the
    // world must give is assumed.
    let link = Prop::Implies {
        pre: vec![named("calc::div::spec"), named("calc::inputs")],
        subject: "calc::divides".to_string(),
        post: vec![named("calc::divides")],
    };
    assert_eq!(of(&e, &named("calc::divides")), Verdict::Unsupported);
    assert_eq!(e.waiting.get(&named("calc::divides")), Some(&vec![link]));
    assert_eq!(of(&e, &named("calc::inputs")), Verdict::Assumed);
}

/// The ties of `WORLD`, as its store writes them.
const WORLD_TIES: &str = r#"
tie sun::light at "sky/sun";
tie stone::speed at "src/stone.rs/speed";
tie stone::lit at "src/stone.rs/lit";
tie stone::noise at "src/stone.rs/noise";
tie stone::square at "src/stone.rs/square";
"#;

/// Each code of suit `X`, given.
const WORLD: &str = r#"
environment sun {
    fn light() -> w: rational;
}
subject stone {
    use sun::light;
    fn speed(h: rational) -> v2: rational { 2.0 * 9.81 * h * light() } where {
        claim slow: !(h <= 20.0) || v2 < 400.0;
    }
    fn lit(h: rational) -> l: rational where {
        claim bright: l <= light();
    }
    fn noise(a: integer) -> n: integer;
    fn square(h: rational) -> s: rational { h * h }
}
"#;

#[test]
fn each_finding_is_given() {
    let model = parse(WORLD).unwrap();
    let model = mitra_lang::store::tied(&model, WORLD_TIES).unwrap().0;
    assert_eq!(check(&model), vec![]);
    let measured = |inputs: &[(&str, Value)], outputs: &[(&str, Value)], seen: bool| Measurement {
        inputs: ports(inputs),
        outputs: ports(outputs),
        seen,
        count: 1,
        by: "test:t".to_string(),
        effects: Default::default(),
        world: Default::default(),
    };
    let five = real(5, 1);
    let cases = [
        (
            vec![
                measured(
                    &[("stone::noise::a", int(1))],
                    &[("stone::noise::n", int(5))],
                    true,
                ),
                measured(
                    &[("stone::noise::a", int(1))],
                    &[("stone::noise::n", int(5))],
                    true,
                ),
            ],
            "X001 at measurements::0",
        ),
        (
            vec![measured(
                &[
                    ("sun::light::w", real(2, 1)),
                    ("stone::speed::h", five.clone()),
                ],
                &[("stone::speed::v2", real(98, 1))],
                false,
            )],
            "X002 at measurements::0",
        ),
        (
            vec![measured(
                &[("stone::lit::h", five.clone())],
                &[("stone::lit::l", real(3, 1))],
                true,
            )],
            "X003 at measurements::0",
        ),
        (
            vec![measured(
                &[("stone::speed::h", five.clone())],
                &[("stone::speed::v2", real(98, 1))],
                true,
            )],
            "X004 at measurements::0",
        ),
        (
            vec![measured(
                &[
                    ("sun::light::w", real(2, 1)),
                    ("stone::square::h", five.clone()),
                ],
                &[("stone::square::s", real(25, 1))],
                true,
            )],
            "X005 at measurements::0",
        ),
        (
            // One run seen alone and in an end-to-end test, by one voice:
            // the same taking, read once.
            vec![
                measured(
                    &[("stone::square::h", five.clone())],
                    &[("stone::square::s", real(25, 1))],
                    true,
                ),
                measured(
                    &[
                        ("stone::square::h", five.clone()),
                        ("stone::noise::a", int(1)),
                    ],
                    &[
                        ("stone::square::s", real(25, 1)),
                        ("stone::noise::n", int(5)),
                    ],
                    true,
                ),
            ],
            "X008 at measurements::1",
        ),
    ];
    let mut given = std::collections::BTreeSet::new();
    for (measurements, expected) in cases {
        let ledger = Ledger {
            compiled: vec![],
            ties: vec![],
            measurements,
            reviews: vec![],
            rulings: vec![],
        };
        let e = explain(&model, &ledger, &Settings::default());
        let got: Vec<String> = e
            .findings
            .iter()
            .map(|f| format!("{} at {}", f.code, f.at))
            .collect();
        assert!(
            got.contains(&expected.to_string()),
            "{expected} not in {got:?}"
        );
        given.insert(expected[..4].to_string());
        if expected.starts_with("X001") {
            let hints: Vec<String> = e.hints.iter().map(|h| h.to_string()).collect();
            assert_eq!(
                hints,
                vec!["hint[X007]: `stone::noise` gave one value at each point measured: copy them as facts? `fact (1) -> 5;`\n --> stone::noise"]
            );
            given.insert("X007".to_string());
        }
    }
    // A computation past its budget says so, and decides nothing there.
    let shallow = Settings {
        budget: mitra_lang::simulation::Budget {
            steps: 1_000_000,
            depth: 1,
        },
        ..Settings::default()
    };
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![],
        measurements: vec![measured(
            &[("stone::square::h", five.clone())],
            &[("stone::square::s", real(25, 1))],
            true,
        )],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&model, &ledger, &shallow);
    let budget: Vec<String> = e
        .findings
        .iter()
        .filter(|f| f.code.to_string() == "X009")
        .map(|f| f.to_string())
        .collect();
    assert!(!budget.is_empty(), "{:?}", e.findings);
    assert!(
        budget[0].contains("the depth budget, 1 levels"),
        "{budget:?}"
    );
    given.insert("X009".to_string());
    // Judging that cannot finish within its rounds says so.
    let stopped = Settings {
        rounds: 0,
        ..Settings::default()
    };
    let e = explain(&read("div"), &Ledger::default(), &stopped);
    assert_eq!(
        e.findings
            .iter()
            .map(|f| f.code.to_string())
            .collect::<Vec<_>>(),
        vec!["X006"]
    );
    given.insert("X006".to_string());
    // A value known in part, read where it is not known (finding 2).
    let text = "environment record String;
environment std { }
subject record Location { first: String, depth: integer }
subject location {

    fn first_is(l: Location, m: Location) -> same: bool { l.first == m.first }
    fn depth(l: Location) -> d: integer { l.depth }
}";
    let model = parse(text).unwrap();
    let known = |n: i64| {
        let store = format!("tie location::first_is at \"src/location.rs/first_is\";\ntie location::depth at \"src/location.rs/depth\";\nmeasure location::depth (Location {{ depth: {n}, .. }}) -> {n} by \"test:depth\";\nmeasure location::first_is (Location {{ depth: {n}, .. }}, Location {{ depth: {n}, .. }}) -> true by \"test:first\";");
        mitra_lang::store::read_store("s", &store, &model, &model.ties)
            .unwrap()
            .0
    };
    let e = explain(&model, &known(3), &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        shown,
        ["finding[X010]: at (Location { depth: 3, .. }, Location { depth: 3, .. }), `location::first_is` reads `Location::first`, which this measurement does not know\n --> measurements::1"]
    );
    // What reads only the known field is explained.
    assert!(
        e.verdicts.iter().any(|v| v.verdict == Verdict::Explained
            && format!("{:?}", v.prop).contains("location::depth")),
        "{:?}",
        e.verdicts
    );
    // A value the model gives, known in part, as the measured one.
    let keep = text.replace(
        "    fn depth(",
        "    fn keep(l: Location) -> m: Location { l }\n    fn depth(",
    );
    let model = parse(&keep).unwrap();
    let store = "tie location::keep at \"src/location.rs/keep\";\nmeasure location::keep (Location { depth: 1, .. }) -> Location { depth: 1, .. } by \"test:keep\";";
    let ledger = mitra_lang::store::read_store("s", store, &model, &model.ties)
        .unwrap()
        .0;
    let e = explain(&model, &ledger, &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        shown,
        ["finding[X010]: at (Location { depth: 1, .. }), `location::keep::m = Location { depth: 1, .. }` is known in part: only `Location::first`, not known, could tell it from what the model gives, Location { depth: 1, .. }\n --> measurements::0"]
    );
    given.insert("X010".to_string());
    // X011: a value outside its range, in tests/redteam_drift.rs too.
    let ranged = parse("subject calc {\n    fn div(a: 0..=9, b: 1..=9) -> q: 0..=9 { a / b }\n}").unwrap();
    let store = "tie calc::div at \"src/lib.rs/div\";\nmeasure calc::div (12, 2) -> 6 by \"test:big\";";
    let ledger = mitra_lang::store::read_store("s", store, &ranged, &ranged.ties)
        .unwrap()
        .0;
    let e = explain(&ranged, &ledger, &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        shown,
        ["finding[X011]: at (12, 2), `a` = 12 lies outside its range 0..=9: the system and the model disagree there, a drift between them or a measurement taken wrong\n --> measurements::0"]
    );
    given.insert("X011".to_string());
    // X012: an ask, in tests/reviews.rs too.
    let fall = read("fall");
    let e = explain(&fall, &Ledger::default(), &Settings::default());
    assert!(e
        .asks
        .iter()
        .all(|a| a.to_string().starts_with("ask[X012]: ")));
    assert!(!e.asks.is_empty());
    given.insert("X012".to_string());
    // X013: an all over a set no point is in, in tests/empty_sets.rs too.
    let none = parse("subject s {\n    fn f(a: integer) -> b: integer { a } where {\n        claim c: b == a;\n        rule r: f::c |- all x in (a: 0..3) where a > 5: correct(f, x);\n    }\n}").unwrap();
    let e = explain(&none, &Ledger::default(), &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        shown,
        ["finding[X013]: `all x in (a: 0..3) where 5 < a: correct(s::f, x)`: no point is in the set (a: 0..3) where 5 < a: the all would be true with no point to read, so it is given nothing from its points\n --> s::f::r"]
    );
    given.insert("X013".to_string());
    // X014: a measured value that breaks its record's claims, in
    // tests/record_claims.rs too.
    let span = parse("subject S {\n    record { lo: integer, hi: integer } where { claim ordered: self.lo <= self.hi; }\n    fn lo(s: S) -> l: integer { s.lo }\n}").unwrap();
    let Type::Record(r) = &span.parts[0].functions[0].takes[0].1 else {
        panic!()
    };
    let bad = Value::Record(r.clone(), vec![int(3), int(1)]);
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![tie("S", "src/s.rs")],
        measurements: vec![measured(
            &[("S::lo::s", bad)],
            &[("S::lo::l", int(3))],
            true,
        )],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&span, &ledger, &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        shown,
        ["finding[X014]: the test gave `S::lo::s` holding S { lo: 3, hi: 1 }, which breaks record claim `S::ordered`: the test, or the claim, is wrong\n --> measurements::0"]
    );
    given.insert("X014".to_string());
    // X015, a run that says an ensure fails: rust/mitra-rust-reader/tests/rulings.rs.
    given.insert("X015".to_string());
    // X016: a measured point at which a loop never ends (tests/endless.rs).
    let halve = parse("subject S {\n    fn halve(n: integer) -> k: integer { until(k: n, k <= 1) { k } }\n}").unwrap();
    let ledger = Ledger {
        compiled: vec![],
        ties: vec![tie("S", "src/s.rs")],
        measurements: vec![measured(&[("S::halve::n", int(4))], &[("S::halve::k", int(1))], true)],
        reviews: vec![],
        rulings: vec![],
    };
    let e = explain(&halve, &ledger, &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(
        shown,
        ["finding[X016]: at (4), `S::halve`: the `until` in `S::halve` never ends: what it carries, 4, came back after 1 turn\n --> measurements::0"]
    );
    given.insert("X016".to_string());
    // X017 to X020, the tests the model asks for: in tests/model_column.rs;
    // X022 in mitra-cli's tests/cli.rs; X023 in tests/strength.rs; X024 in
    // tests/left_open.rs.
    for code in ["X017", "X018", "X019", "X020", "X021", "X022", "X023", "X024"] {
        given.insert(code.to_string());
    }
    let listed = CATALOGUE
        .iter()
        .filter(|e| e.code.suit == Suit::Explain && !e.retired);
    let listed: std::collections::BTreeSet<String> = listed.map(|e| e.code.to_string()).collect();
    assert_eq!(given, listed);
}

/// What the model alone says is taken by `model`, with no weight, and a
/// rule its proof shows by the checker.
#[test]
fn what_the_model_alone_says() {
    let model = read("fall");
    let e = explain(&model, &Ledger::default(), &Settings::default());
    assert_eq!(e.findings, vec![]);
    let lands = &e.opinions[&named("stone::drop::lands")];
    let by: Vec<(&str, u64)> = lands
        .rests_for()
        .iter()
        .flatten()
        .map(|t| (t.by.as_str(), t.count))
        .collect();
    assert_eq!(by, vec![(CHECK, 1)]);
    let air = &e.opinions[&named("stone::air")];
    let by: Vec<(&str, u64)> = air
        .rests_for()
        .iter()
        .flatten()
        .map(|t| (t.by.as_str(), t.count))
        .collect();
    assert_eq!(by, vec![(mitra_lang::explain::WORLD, 0)]);
    // A proved rule is a check, not evidence of the system: what it
    // gives rests on the model's own leaves too. A require naming an
    // ensure is that ensure: the checker takes the link.
    let light = Prop::Implies {
        pre: vec![named("sun::shines")],
        subject: "stone::light".to_string(),
        post: vec![named("stone::light")],
    };
    let explained: Vec<&Prop> = e
        .verdicts
        .iter()
        .filter(|v| v.verdict == Verdict::Explained)
        .map(|v| &v.prop)
        .collect();
    assert_eq!(explained, vec![&named("stone::drop::lands"), &light]);
}

/// The tie of `item` at `place`, as the store writes it.
fn tie(item: &str, place: &str) -> mitra_lang::model::Tie {
    mitra_lang::model::Tie {
        item: path(item),
        at: mitra_lang::parse::location(place),
    }
}

/// A function with no body and no row: its claims, read with what the
/// system gave, decide. One broken: against it there; all kept: for it.
#[test]
fn the_claims_of_an_opaque_function_decide_its_measurement() {
    let model = parse("subject s {\n    fn f(x: integer) -> y: integer where {\n        claim pos: y > 0;\n    }\n}\n").unwrap();
    let model = mitra_lang::store::tied(&model, "tie s::f at \"src/lib.rs/f\";").unwrap().0;
    assert_eq!(check(&model), vec![]);
    let gave = |x: i64, y: i64| Measurement {
        inputs: ports(&[("s::f::x", int(x))]),
        outputs: ports(&[("s::f::y", int(y))]),
        seen: true,
        count: 1,
        by: format!("test:f_{x}"),
        effects: Default::default(),
        world: Default::default(),
    };
    let ledger = Ledger {
        measurements: vec![gave(1, -1), gave(2, 3)],
        ..Ledger::default()
    };
    let e = explain(&model, &ledger, &Settings::default());
    assert!(matches!(of(&e, &correct("s::f", &[int(1)])), Verdict::Contradicted { .. }), "{:?}", of(&e, &correct("s::f", &[int(1)])));
    assert_eq!(of(&e, &correct("s::f", &[int(2)])), Verdict::Explained);
}
