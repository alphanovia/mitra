//! Strength (the user's design, 2026-12-22, `src/strength.rs`): beside
//! its verdict, how firmly a promise stands. Three kinds of evidence
//! (proof, measure, scenario) and the voices that reviewed its `from`:
//! fragile, firm, strong. Never stronger than what it rests on. X023
//! says what would make it stronger, the next piece first.

use mitra_lang::check::check;
use mitra_lang::evidence::Ledger;
use mitra_lang::explain::{explain, Ladder, Settings};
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
    // Measured, its tests run, no one reviewed its `from`: fragile.
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], vec![]), &Settings::default());
    let s = of(&e, "Timer::counts");
    assert_eq!(s.kinds, [Kind::Proof, Kind::Measure, Kind::Scenario].into_iter().collect(), "{s:?}");
    assert_eq!(s.strength, Strength::Fragile);
    assert!(x023(&e, "Timer::counts").unwrap().contains(
        "= help: once you read that its `from` covers its sentence, write in the store `review Timer::counts from (Timer::twice::even, Timer::five) holds by \"human:<name>\" at \""
    ));
    // One voice: firm, and the next piece is a second voice.
    let one = vec![reviewed("Timer::counts", &COUNTS, "human:ann")];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], one.clone()), &Settings::default());
    assert_eq!(of(&e, "Timer::counts").strength, Strength::Firm);
    assert!(x023(&e, "Timer::counts").unwrap().contains("a second voice reads its `from`"));
    // The same voice twice is one voice.
    let twice = vec![one[0].clone(), one[0].clone()];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], twice), &Settings::default());
    assert_eq!(of(&e, "Timer::counts").voices, ["human:ann"]);
    // Two voices: strong, and nothing is asked.
    let two = vec![one[0].clone(), reviewed("Timer::counts", &COUNTS, "human:bo")];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true)], two.clone()), &Settings::default());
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
    let m = model(TIMER);
    let e = explain(&m, &ledger_of(&m, vec![ran("read", true)], vec![]), &Settings::default());
    let s = of(&e, "Clock::ticks");
    assert!(!s.kinds.contains(&Kind::Scenario), "{s:?}");
    assert!(x023(&e, "Clock::ticks").unwrap().contains("play `Clock` live or on replays in the evals of `read` (`live Clock;`)"));
    let live = TIMER.replace("stub Clock;", "live Clock;");
    let m = model(&live);
    let e = explain(&m, &ledger_of(&m, vec![ran("read", true)], vec![]), &Settings::default());
    assert!(of(&e, "Clock::ticks").kinds.contains(&Kind::Scenario));
}

/// Never stronger than what it rests on: an ensure a require names caps
/// it, and a require said in words leaves it fragile; the line says so.
#[test]
fn a_promise_is_never_stronger_than_what_it_rests_on() {
    let m = model(TIMER);
    let reviews = vec![
        reviewed("Timer::lasts", &["Timer::clock", "Timer::five"], "human:ann"),
        reviewed("Timer::wakes", &["Timer::steady", "Timer::twice::even", "Timer::five"], "human:ann"),
        reviewed("Timer::wakes", &["Timer::steady", "Timer::twice::even", "Timer::five"], "human:bo"),
        reviewed("Clock::ticks", &["Clock::read"], "human:ann"),
    ];
    let e = explain(&m, &ledger_of(&m, vec![doubled(2), ran("five", true), ran("read", true)], reviews), &Settings::default());
    // `ticks` is fragile (a stub plays its world), so `lasts` is too.
    let lasts = of(&e, "Timer::lasts");
    assert_eq!(lasts.strength, Strength::Fragile, "{lasts:?}");
    assert_eq!(lasts.limited, Some((path("Timer::clock"), Strength::Fragile)));
    assert!(lasts.missing().contains(&"it rests on `Timer::clock`, which is fragile".to_string()), "{:?}", lasts.missing());
    // `wakes` has every kind and two voices, but rests on words.
    let wakes = of(&e, "Timer::wakes");
    assert_eq!(wakes.kinds.len(), 3, "{wakes:?}");
    assert_eq!(wakes.strength, Strength::Fragile);
    assert_eq!(wakes.missing(), ["it rests on `Timer::steady`, said in words"]);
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
    assert!(ask.starts_with("ask[X023]: the promise `Timer::counts` is fragile: no evals of its own measured on the system; no one reviewed that its `from` covers its sentence"), "{ask}");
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
    use mitra_lang::explain::{Verdict, VERUS};
    let m = model(TIMER);
    let mut ledger = ledger_of(&m, vec![], vec![reviewed("Timer::counts", &["Timer::twice::even", "Timer::five"], "human:ann")]);
    ledger.rulings = vec![Ruling { prop: path("Timer::twice::even"), by: VERUS.to_string(), passed: true }];
    let e = explain(&m, &ledger, &Settings::default());
    let claim = mitra_lang::judgement::Prop::Named("Timer::twice::even".to_string());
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

/// The claims of `strength_of` in src/explain.mitra, of every promise of a
/// model at every choice of measures, runs, reviews and one weak ground.
#[test]
fn strength_keeps_its_claims() {
    let live = TIMER.replace("ensure lasts: \"a timer runs out\" from (clock, five);", "ensure lasts: \"a timer runs out\" from (clock, twice::even, five);").replace("stub Clock;", "live Clock;");
    let m = model(&live);
    let lasts = ["Timer::clock", "Timer::twice::even", "Timer::five"];
    let wakes = ["Timer::steady", "Timer::twice::even", "Timer::five"];
    let mut met = std::collections::BTreeSet::new();
    let (mut lowered, mut unsaid) = (0, 0);
    for bits in 0..32u32 {
        for (promises, grounds) in [(0, 0), (1, 0), (1, 1), (2, 0), (2, 1), (2, 2)] {
            let on = |k: u32| bits >> k & 1 == 1;
            let mut measured = vec![];
            for (k, line) in [doubled(2), ran("five", true), ran("read", true)].into_iter().enumerate() {
                if on(k as u32) {
                    measured.push(line);
                }
            }
            let mut reviews = vec!["review Timer::steady holds by \"human:ann\";".to_string()];
            if on(3) {
                reviews.push("review Timer::twice::even holds by \"human:ann\";".to_string());
            }
            if on(4) {
                reviews.push("review Clock::ticks holds by \"human:ann\";".to_string());
            }
            for by in ["human:ann", "human:bo"].iter().take(promises) {
                reviews.push(reviewed("Timer::counts", &COUNTS, by));
                reviews.push(reviewed("Timer::lasts", &lasts, by));
                reviews.push(reviewed("Timer::wakes", &wakes, by));
            }
            for by in ["human:ann", "human:bo"].iter().take(grounds) {
                reviews.push(reviewed("Clock::ticks", &["Clock::read"], by));
            }
            let e = explain(&m, &ledger_of(&m, measured, reviews), &Settings::default());
            for s in &e.strengths {
                let has = |k: Kind| s.kinds.contains(&k);
                let (proof, measure, scenario) = (has(Kind::Proof), has(Kind::Measure), has(Kind::Scenario));
                // The weakest it rests on, read from the promise itself.
                let ground = |g: &str| e.strengths.iter().find(|o| o.at == path(g)).map(|o| o.strength);
                let weakest = match s.at.to_string().as_str() {
                    "Timer::lasts" => ground("Clock::ticks").unwrap_or(Strength::Fragile),
                    _ => Strength::Strong,
                };
                let in_words = s.at == path("Timer::wakes");
                assert_eq!(in_words, !s.words.is_empty());
                // strength_of::no_stronger, words_fragile
                assert!(s.strength <= weakest, "{s:?}");
                assert!(!in_words || s.strength == Strength::Fragile, "{s:?}");
                // strength_of::strong_needs, firm_needs
                let whole = proof && measure && scenario && s.voices.len() >= 2;
                assert!(s.strength != Strength::Strong || whole, "{s:?}");
                let two = (proof && measure) || (proof && scenario) || (measure && scenario);
                assert!(s.strength == Strength::Fragile || (!s.voices.is_empty() && two), "{s:?}");
                // strength_of::enough
                assert!(in_words || weakest != Strength::Strong || !whole || s.strength == Strength::Strong, "{s:?}");
                met.insert(s.strength);
                lowered += usize::from(whole && weakest < Strength::Strong);
                unsaid += usize::from(whole && in_words);
            }
        }
    }
    assert_eq!(met.len(), 3, "{met:?}");
    assert!(lowered > 0 && unsaid > 0, "{lowered} {unsaid}");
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
