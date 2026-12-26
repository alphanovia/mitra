//! Strength (the user's design, 2026-12-24, `src/strength.rs`): beside
//! its verdict, how firmly a promise stands: fragile, firm or strong, a
//! word for its number (`src/trust.rs`). Three kinds of evidence (proof,
//! measure, scenario) and the voices that reviewed its `from` raise it.
//! X023 says what would make it stronger, the next piece first.

use mitra_lang::check::check;
use mitra_lang::evidence::Ledger;
use mitra_lang::explain::{explain, Ladder, Settings, Verdict};
use mitra_lang::judgement::Prop;
use mitra_lang::model::{Model, Path};
use mitra_lang::parse::parse;
use mitra_lang::strength::{Kind, Strength, Strengthened};

const TIMER: &str = "environment Clock {
    fn now() -> t: integer;
    evals ticking {
        stub Clock;
        test read { given Clock::now() -> 1; when let t = Clock::now(); then t == 1; }
    }
    ensure ticks: \"the clock moves forward\" from (read);
}
subject Timer {
    use Clock::now;
    fn twice(x: integer) -> y: integer { x + x } where {
        claim even: y == x + x;
        fact (2) -> 4;
    }
    fn left(d: integer) -> r: integer { d - now() } where {
        fact given Clock::now() -> 1 when (5) then 4;
    }
    evals timing {
        stub Clock;
        test five { given Clock::now() -> 1; when let r = Timer::left(5); then r == 4; }
    }
    ensure counts: \"twice doubles what it is given\" from (twice::even, five);
    require clock: Clock::ticks;
    ensure lasts: \"a timer runs out\" from (clock, five);
    require steady: \"the machine does not sleep\";
    ensure wakes: \"a timer wakes its owner\" from (steady, twice::even, five);
}
";

const TIES: &str = "tie Timer::twice at \"src/lib.rs/twice\";
tie Timer::five at \"tests/timer.rs/five\";
tie Clock::read at \"tests/clock.rs/read\";
tie Clock::now at \"src/clock.rs/now\";";

fn model(text: &str) -> Model {
    let m = parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![]);
    mitra_lang::store::tied(&m, TIES).unwrap().0
}
fn path(p: &str) -> Path {
    Path::to(&p.split("::").collect::<Vec<_>>())
}
/// `Timer::twice` measured at `x`, as the store writes it.
fn doubled(x: i64) -> String {
    format!("measure when Timer::twice({x}) then {} by \"test:twice\";", 2 * x)
}
/// The test `t` run on the system, in the world it gives.
fn ran(t: &str, ok: bool) -> String {
    let part = if t == "read" { "Clock" } else { "Timer" };
    format!("measure given Clock::now() -> 1 when {part}::{t}() then {ok} by \"test:{t}\";")
}
/// A review of the link of `at` from `from`, by `by`.
fn reviewed(at: &str, from: &[&str], by: &str) -> String {
    format!("review {at} from ({}) holds by \"{by}\";", from.join(", "))
}
/// The evidence the store's lines give, of the model `m`.
fn ledger_of(m: &Model, measurements: Vec<String>, reviews: Vec<String>) -> Ledger {
    let text = measurements.into_iter().chain(reviews).collect::<Vec<_>>().join("\n");
    let (ledger, findings) = mitra_lang::store::read_store("s", &text, m, &m.ties).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(findings.is_empty(), "{findings:?}");
    ledger
}
fn of(e: &mitra_lang::explain::Explanation, at: &str) -> Strengthened {
    e.strengths
        .iter()
        .find(|s| s.at == path(at))
        .cloned()
        .unwrap_or_else(|| panic!("no strength for {at}: {:?}", e.strengths))
}
fn x023(e: &mitra_lang::explain::Explanation, at: &str) -> Option<String> {
    e.model
        .asks
        .iter()
        .find(|a| a.code.to_string() == "X023" && a.at == path(at))
        .map(|a| a.to_string())
}
const COUNTS: [&str; 2] = ["Timer::twice::even", "Timer::five"];

#[test]
fn proof_measure_scenario_and_two_voices_make_a_promise_strong() {
    let m = model(TIMER);
    // Measured, its tests run, no one reviewed its `from`: it does not
    // stand, and that review is what it waits for.
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], vec![]), &Settings::default());
    assert!(e.strengths.iter().all(|s| s.at != path("Timer::counts")));
    assert_eq!(e.waiting.values().filter(|links| links.len() == 1).count(), e.waiting.len(), "{:?}", e.waiting);
    assert!(x023(&e, "Timer::counts").unwrap().contains(
        "= help: once you read that its `from` covers its sentence, write in the store `review Timer::counts from (Timer::twice::even, Timer::five) holds by \"human:<name>\" at \""
    ));
    // One voice: fragile, and the next piece is a second voice.
    let one = vec![reviewed("Timer::counts", &COUNTS, "human:ann")];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], one.clone()), &Settings::default());
    let s = of(&e, "Timer::counts");
    assert_eq!(s.kinds, [Kind::Proof, Kind::Measure, Kind::Scenario].into_iter().collect(), "{s:?}");
    assert_eq!(s.strength, Strength::Fragile);
    assert!(x023(&e, "Timer::counts").unwrap().contains("a second voice reads its `from`"));
    // The same voice twice is one voice.
    let twice = vec![one[0].clone(), one[0].clone()];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], twice), &Settings::default());
    assert_eq!(of(&e, "Timer::counts").voices, ["human:ann"]);
    // Two voices: surer, and what still holds it back is its link.
    let two = vec![one[0].clone(), reviewed("Timer::counts", &COUNTS, "human:bo")];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], two.clone()), &Settings::default());
    assert!(of(&e, "Timer::counts").number > s.number);
    assert!(x023(&e, "Timer::counts").unwrap().contains("another voice reads its `from`"));
    // Where the project trusts its readers and its evals more: strong, and
    // nothing is asked.
    let mut trusting = Settings::default();
    trusting.numbers.weights.review = 20.0;
    trusting.numbers.weights.eval = 10.0;
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], two.clone()), &trusting);
    assert_eq!(of(&e, "Timer::counts").strength, Strength::Strong);
    assert_eq!(x023(&e, "Timer::counts"), None);
    // Its test not run on the system: `five` does not stand, so neither
    // does the promise, and it has no strength; X023 says what is missing.
    let e = explain(&m, &ledger_of(&m, vec![doubled(2)], two.clone()), &Settings::default());
    assert!(e.strengths.iter().all(|s| s.at != path("Timer::counts")));
    assert!(x023(&e, "Timer::counts").unwrap().contains(
        "= help: run `five` on the system: a test of the code tied `// mitra: implements Timer::five`, measuring each call its `when`s make"
    ));
    // Its test failed there: no scenario either (and contradicted).
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", false)], two), &Settings::default());
    assert!(e.strengths.iter().all(|s| s.at != path("Timer::counts") || !s.kinds.contains(&Kind::Scenario)));
}

/// A promise of an environment counts only a test that plays it live or
/// on replays: a stub says what the world answers, not that it does.
#[test]
fn an_environment_promise_needs_its_world_played_for_real() {
    let read = reviewed("Clock::ticks", &["Clock::read"], "human:ann");
    let m = model(TIMER);
    let e = explain(&m, &ledger_of(&m, vec![ran("read", true)], vec![read.clone()]), &Settings::default());
    let s = of(&e, "Clock::ticks");
    assert!(!s.kinds.contains(&Kind::Scenario), "{s:?}");
    assert!(x023(&e, "Clock::ticks").unwrap().contains("play `Clock` live or on replays in the evals of `read` (`live Clock;`)"));
    let live = TIMER.replace("stub Clock;", "live Clock;");
    let m = model(&live);
    let e = explain(&m, &ledger_of(&m, vec![ran("read", true)], vec![read]), &Settings::default());
    assert!(of(&e, "Clock::ticks").kinds.contains(&Kind::Scenario));
}

/// Its number is the chance that one of its routes is good: a promise
/// can be stronger than a piece only one of its routes needs, and not
/// than what all of them need, its link.
#[test]
fn a_promise_is_as_weak_as_what_all_its_routes_need() {
    let m = model(TIMER);
    let runs = || vec![doubled(2), ran("five", true), ran("read", true)];
    let wakes = ["Timer::steady", "Timer::twice::even", "Timer::five"];
    let one = vec![reviewed("Timer::wakes", &wakes, "human:ann")];
    let e = explain(&m, &ledger_of(&m, runs(), one.clone()), &Settings::default());
    // `steady` is only assumed: nothing holds that route. The other, the
    // test `five`, does not need it.
    let first = of(&e, "Timer::wakes");
    assert_eq!(first.strength, Strength::Fragile, "{first:?}");
    let steady = Prop::Named("Timer::steady".to_string());
    assert_eq!(e.verdicts.iter().find(|v| v.prop == steady).map(|v| &v.verdict), Some(&Verdict::Assumed), "{:?}", e.verdicts);
    let settings = mitra_lang::numbers::Settings::default();
    let belief = e.trust.weighed(&settings).belief(&steady).unwrap_or(0.0);
    assert!(first.number > settings.base_rate * (1.0 - belief) + belief, "{first:?}");
    // The link is what each route needs: a second voice raises it.
    let two = vec![one[0].clone(), reviewed("Timer::wakes", &wakes, "human:bo")];
    let e = explain(&m, &ledger_of(&m, runs(), two), &Settings::default());
    let second = of(&e, "Timer::wakes");
    assert!(second.number > first.number, "{second:?}");
}

/// A promise with no evals in its `from`: X023 writes a first scenario
/// from the first fact of a function it rests on, and the promise with
/// it; blocking when the project says so. The ladder counts the strong.
#[test]
fn a_promise_with_no_evals_is_given_a_first_scenario() {
    let text = TIMER.replace("from (twice::even, five);", "from (twice::even);");
    let m = model(&text);
    let e = explain(&m, &ledger_of(&m, vec![doubled(2)], vec![]), &Settings::default());
    let ask = x023(&e, "Timer::counts").unwrap();
    assert!(ask.starts_with("ask[X023]: the promise `Timer::counts` is unsupported: no one reviewed that its `from` covers its sentence\n"), "{ask}");
    let e = explain(&m, &ledger_of(&m, vec![doubled(2)], vec![reviewed("Timer::counts", &["Timer::twice::even"], "human:ann")]), &Settings::default());
    let ask = x023(&e, "Timer::counts").unwrap();
    assert!(ask.starts_with("ask[X023]: the promise `Timer::counts` is fragile: its weakest piece is "), "{ask}");
    assert!(ask.contains("; no evals of its own measured on the system"), "{ask}");
    assert!(ask.contains("  = help: write a scenario and rest the promise on it:\n        evals counts_scenarios {\n            test twice_runs {\n                when let r = Timer::twice(2);\n                then r == 4;\n            }\n        }\n        ensure counts: \"twice doubles what it is given\" from (twice::even, counts_scenarios);"), "{ask}");
    // Givens of the fact become the test's, its environment stubbed.
    let text = TIMER.replace("from (steady, twice::even, five);", "from (steady, twice::even);").replace("claim even: y == x + x;", "claim even: y == x + x;\n    }\n    fn wait(d: integer) -> r: integer { d - now() } where {\n        claim before: r <= d || now() < 0;\n        fact given Clock::now() -> 1 when (5) then 4;");
    let text = text.replace("from (steady, twice::even);", "from (steady, wait::before);");
    let m = model(&text);
    let e = explain(&m, &ledger_of(&m, vec![], vec![]), &Settings::default());
    let ask = x023(&e, "Timer::wakes").unwrap();
    assert!(ask.contains("evals wakes_scenarios {\n            stub Clock;\n            test wait_runs {\n                given Clock::now() -> 1;\n                when let r = Timer::wait(5);\n                then r == 4;"), "{ask}");
    // Advice by default; blocking by setting.
    assert!(ask.starts_with("ask[X023]:"), "{ask}");
    let blocking = Settings { strength_blocking: true, ..Settings::default() };
    let e = explain(&m, &ledger_of(&m, vec![], vec![]), &blocking);
    assert!(x023(&e, "Timer::wakes").unwrap().starts_with("ask[X023, blocking]:"));
    // The ladder: strong m/n, last.
    let ladder = Ladder::of(&e, 0, Some((1, 0)));
    assert!(ladder.to_string().contains(", strong 0/4 "), "{ladder}");
}

/// `check` says, with no evidence, how many promises no evals can make
/// strong.
#[test]
fn check_counts_the_promises_on_no_evals() {
    let m = model(TIMER);
    assert_eq!(mitra_lang::strength::without_evals(&m), (0, 4));
    let m = model(&TIMER.replace("from (twice::even, five);", "from (twice::even);"));
    assert_eq!(mitra_lang::strength::without_evals(&m), (1, 4));
}


/// A proof is one kind of evidence, not two: with a review and nothing
/// seen of the system, a promise is fragile. Verus's proof of a claim on
/// the code written explains the claim, with no review of it asked.
#[test]
fn a_proof_is_no_measure() {
    use mitra_lang::catalogue::V009;
    use mitra_lang::evidence::{self, Ruling};
    use mitra_lang::explain::VERUS;
    let m = model(TIMER);
    let mut ledger = ledger_of(&m, vec![], vec![reviewed("Timer::counts", &["Timer::twice::even", "Timer::five"], "human:ann")]);
    ledger.rulings = vec![Ruling { prop: path("Timer::twice::even"), by: VERUS.to_string(), passed: true }];
    let e = explain(&m, &ledger, &Settings::default());
    let claim = Prop::Named("Timer::twice::even".to_string());
    assert_eq!(e.verdicts.iter().find(|v| v.prop == claim).unwrap().verdict, Verdict::Explained);
    assert!(!e.asks.iter().any(|a| a.at == path("Timer::twice::even")), "{:?}", e.asks);
    let kinds = e.strengths.iter().find(|s| s.at == path("Timer::counts")).map(|s| s.kinds.clone()).unwrap_or_default();
    assert!(!kinds.contains(&Kind::Measure), "{kinds:?}");
    // What Verus does not prove is no evidence, and it speaks of claims.
    for (at, passed) in [("Timer::twice::even", false), ("Timer::counts", true)] {
        ledger.rulings = vec![Ruling { prop: path(at), by: VERUS.to_string(), passed }];
        assert!(evidence::check(&m, &ledger).iter().any(|e| e.code == V009), "{at}");
    }
}

/// The same of a rule the model proves: fragile, as nothing is measured.
#[test]
fn a_proved_rule_alone_is_fragile() {
    let m = model(&TIMER.replace(
        "subject Timer {",
        "subject Lamp {
    fn on(n: integer) -> r: bool { n > 4 } where {
        rule up: correct(on, (5)) |- correct(on, (6));
        rule six: on::up, correct(on, (5)) |- correct(on, (6)) by ponens;
    }
    ensure lit: \"the lamp stays lit as the count grows\" from (on::six);
}
subject Timer {",
    ));
    let e = explain(&m, &ledger_of(&m, vec![], vec![reviewed("Lamp::lit", &["Lamp::on::six"], "human:ann")]), &Settings::default());
    let s = of(&e, "Lamp::lit");
    assert_eq!((s.strength, s.kinds), (Strength::Fragile, [Kind::Proof].into_iter().collect()));
}

/// The claims of `stands` in src/explain.mitra, at every ladder: each
/// rung complete or not, whatever the others are.
#[test]
fn the_ladder_stands_up_to_the_first_gap() {
    for bits in 0..64u32 {
        let part = |k: u32| if bits >> k & 1 == 1 { (2, 2) } else { (1, 2) };
        let bad = |k: u32| usize::from(bits >> k & 1 == 0);
        let l = Ladder { refused: bad(0), tests: Some((3, bad(1))), ignored: 0, unproved: Some(0), contradicted: (bad(2), 0), cases: part(3), reviewed: part(4), strong: part(5) };
        let names: Vec<String> = l.rungs().iter().map(|(s, _)| s.split([':', ' ']).next().unwrap().to_string()).collect();
        let complete: Vec<bool> = l.rungs().iter().map(|(_, done)| *done).collect();
        assert_eq!(complete, (0..6).map(|k| bits >> k & 1 == 1).collect::<Vec<_>>());
        let said = l.to_string();
        let n = match said.split_once("(stands on ").unwrap().1.split([';', ')']).next().unwrap() {
            "nothing yet" => 0,
            name => 1 + names.iter().position(|x| x == name).unwrap(),
        };
        // stands::nothing_below
        assert!(complete[0] || n == 0, "{said}");
        // stands::to_the_top
        assert_eq!(n == complete.len(), complete.iter().all(|c| *c), "{said}");
        // And the next rung is the first that is not complete.
        assert_eq!(names.get(n).map(|x| said.ends_with(&format!("; next: {x})"))), complete.iter().any(|c| !c).then_some(true), "{said}");
    }
}
