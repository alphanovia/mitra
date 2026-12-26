//! The dry run (branch claude/project-thread-p45kjs): machine types, the
//! trace of a run as a value, route claims and rows, symbolic runs, the
//! model checker (`mc`) and the search for needed promises (`search`).
//! Each test is one behaviour, said in its name.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::catalogue::Code;
use mitra_lang::check::check;
use mitra_lang::model::Model;
use mitra_lang::parse::parse;
use mitra_lang::search::{self, Verdict};

fn model(text: &str) -> Model {
    let model = parse(text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    assert_eq!(check(&model), vec![], "{text}");
    model
}

fn findings(text: &str) -> Vec<String> {
    let (_, found) = agree(&model(text), &Settings::default());
    found.iter().map(|f| f.to_string()).collect()
}

fn verdict(report: &search::Report, claim: &str) -> Verdict {
    report
        .outcomes
        .iter()
        .find(|o| o.claim == claim)
        .unwrap_or_else(|| panic!("no claim `{claim}`: {:?}", report.outcomes))
        .verdict
        .clone()
}

fn code_of(text: &str) -> Vec<Code> {
    let m = parse(text).unwrap();
    check(&m).iter().map(|e| e.code).collect()
}

const DISK: &str = "environment Disk {
    fn write(name: [~char], text: [~char]) -> ok: bool;
    fn exists(name: [~char]) -> b: bool;
}
";

// Machine types.

#[test]
fn a_machine_sum_that_overflows_gives_no_value() {
    let text = "subject N {\n    fn add(a: i64, b: i64) -> c: i64 { a + b } where {\n        claim more: a <= c || b < 0;\n    }\n}";
    let report = search::mc(&model(text), &search::Settings::default(), None);
    assert_eq!(verdict(&report, "more"), Verdict::Fails, "{report:?}");
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown[0].contains("9223372036854775807"), "{shown:?}");
}

#[test]
fn a_machine_type_is_not_an_integer() {
    let text = "subject N {\n    fn f(a: i32) -> c: integer { a } where { claim t: true; }\n}";
    assert!(parse(text).is_err() || !check(&parse(text).unwrap()).is_empty());
    let widened = "subject N {\n    fn f(a: i32) -> c: integer { integer::from(a) } where { claim t: c == integer::from(a); }\n}";
    model(widened);
}

#[test]
fn every_u8_is_tried_when_points_allow() {
    let text = "subject N {\n    fn half(a: u8) -> c: u8 { a / 2 } where {\n        claim below: c <= a;\n        fact (255) -> 127;\n    }\n}";
    let all = Settings { points: 256, ..Settings::default() };
    let (_, found) = agree(&model(text), &all);
    assert!(found.is_empty(), "{found:?}");
    // Fewer points: small values and the ends only, and the claim unknown.
    let found = findings(text);
    assert!(found[0].starts_with("finding[A007]"), "{found:?}");
}

#[test]
fn a_literal_out_of_its_machine_type_is_refused() {
    let text = "subject N {\n    fn f(a: u8) -> c: u8 { a + 300 } where { claim t: true; }\n}";
    assert!(parse(text).is_err() || !check(&parse(text).unwrap()).is_empty());
}

// Routes: claims and rows.

#[test]
fn a_route_row_holds_and_breaks() {
    let text = format!(
        "{DISK}subject Notes {{\n    fn save(text: [~char]) -> n: integer {{\n        if Disk::exists(\"notes.txt\") {{ 0 }} else {{ let _w = Disk::write(\"notes.txt\", text); text.len() }}\n    }} where {{\n        fact given Disk::exists(_) -> false, Disk::write(_, _) -> true when (\"hi\") then 2, once Disk::write(_, \"hi\");\n        fact given Disk::exists(_) -> true when (\"hi\") then 0, once Disk::write(_, _);\n    }}\n}}"
    );
    let found = findings(&text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("finding[A023]: fact 1"), "{found:?}");
}

#[test]
fn a_route_claim_on_a_bodiless_function_is_m035() {
    let text = format!("{DISK}subject W {{\n    fn d(t: [~char]) -> n: integer where {{ claim q: never Disk::write(_, _); }}\n}}");
    assert_eq!(code_of(&text).iter().map(|c| c.to_string()).collect::<Vec<_>>(), ["M035"]);
}

#[test]
fn a_route_naming_no_function_is_m036_alone() {
    let text = format!("{DISK}subject W {{\n    fn d(t: integer) -> n: integer {{ t }} where {{ claim q: never Disk::nope(_, _); }}\n}}");
    assert_eq!(code_of(&text).iter().map(|c| c.to_string()).collect::<Vec<_>>(), ["M036"]);
}

#[test]
fn a_binder_named_once_is_p018() {
    let text = format!("{DISK}subject W {{\n    fn d(t: integer) -> n: integer {{ t }} where {{ claim q: Disk::write(f, _) only after Disk::exists(_); }}\n}}");
    let e = parse(&text).unwrap_err();
    assert_eq!(e.code.to_string(), "P018");
}

#[test]
fn a_route_counting_an_unreached_function_is_a022() {
    let text = format!("{DISK}subject W {{\n    fn d(t: integer) -> n: integer {{ t }} where {{ claim q: never Disk::write(_, _) || n == 0; }}\n}}");
    assert!(findings(&text).iter().any(|f| f.starts_with("finding[A022]")));
}

#[test]
fn a_route_claim_is_left_to_mc_by_check() {
    let text = "subject W {\n    fn d(t: integer) -> n: integer { t } where { claim q: calls(W::d).len() == 0; }\n}";
    let found = findings(text);
    assert!(found.iter().any(|f| f.contains("`mitra mc` reads every path")), "{found:?}");
}

// The model checker.

const NOTES: &str = "subject Notes {
    fn save(text: [~char]) -> n: integer {
        if Disk::exists(\"notes.txt\") { 0 } else { let _w = Disk::write(\"notes.txt\", text); 1 }
    } where {
        claim writes_once: at most 1 Disk::write(_, _);
        claim order: Disk::write(f, _) only after Disk::exists(f) -> false;
        claim wrote: n == 0 || calls(Disk::write).any { c -> c.gives };
    }
}";

#[test]
fn mc_holds_on_every_path_and_finds_a_counterexample_row() {
    let m = model(&format!("{DISK}{NOTES}"));
    let report = search::mc(&m, &search::Settings::default(), None);
    assert_eq!(verdict(&report, "writes_once"), Verdict::Holds);
    assert_eq!(verdict(&report, "order"), Verdict::Holds);
    assert_eq!(verdict(&report, "wrote"), Verdict::Fails);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(
        shown.iter().any(|f| f.starts_with("finding[A024]") && f.contains("Disk::write(\"notes.txt\", ") && f.contains("-> false")),
        "{shown:?}"
    );
}

/// A claim that gives an input itself is read at each value of it.
#[test]
fn a_claim_that_gives_an_input_is_read() {
    let text = "subject N {\n    fn same(b: bool) -> v: bool { b } where {\n        claim yes: if b { v } else { true };\n        claim no: if b { true } else { v };\n    }\n}";
    let report = search::mc(&model(text), &search::Settings::default(), None);
    assert_eq!(verdict(&report, "yes"), Verdict::Holds, "{report:?}");
    assert_eq!(verdict(&report, "no"), Verdict::Fails, "{report:?}");
}

#[test]
fn a_promise_rules_paths_out() {
    let promised = DISK.replace(
        "fn write(name: [~char], text: [~char]) -> ok: bool;",
        "fn write(name: [~char], text: [~char]) -> ok: bool where { claim works: ok; }",
    );
    let m = model(&format!("{promised}{NOTES}"));
    let report = search::mc(&m, &search::Settings::default(), None);
    assert_eq!(verdict(&report, "wrote"), Verdict::Holds, "{report:?}");
    let o = report.outcomes.iter().find(|o| o.claim == "wrote").unwrap();
    assert!(o.excluded > 0);
}

#[test]
fn a_promise_no_path_keeps_is_said() {
    let promised = DISK.replace(
        "fn exists(name: [~char]) -> b: bool;",
        "fn exists(name: [~char]) -> b: bool where { claim never: b && !b; }",
    );
    let m = model(&format!("{promised}{NOTES}"));
    let report = search::mc(&m, &search::Settings::default(), None);
    match verdict(&report, "wrote") {
        Verdict::Unknown { why } => assert!(why.contains("`Disk::exists::never` is false"), "{why}"),
        v => panic!("{v:?}"),
    }
}

// The search for needed promises.

#[test]
fn search_finds_a_needed_promise() {
    let text = "environment Clock {
    fn now() -> t: integer;
}
subject Timer {
    use Clock::now;
    fn left(deadline: integer) -> l: integer { deadline - Clock::now() } where {
        claim within: l <= deadline;
        fact given Clock::now() -> 3 when (10) then 7;
    }
}";
    let report = search::search(&model(text), &search::Settings::default(), true);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(
        shown.iter().any(|f| f.starts_with("finding[A025]") && f.contains("needs `Clock::now()` to give at least 0 (with it promised, it holds")),
        "{shown:?}"
    );
    let stated = text.replace("fn now() -> t: integer;", "fn now() -> t: integer where { claim after_start: t >= 0; }");
    let report = search::search(&model(&stated), &search::Settings::default(), true);
    assert!(report.findings.iter().all(|f| f.code.to_string() != "A025"), "{:?}", report.findings);
}

// Red team, round 1.

#[test]
fn whole_literals_in_a_sequence_of_a_record_settle_to_its_machine_type() {
    let text = "subject P { record { x: u8, ys: [i16] } }\nsubject N {\n    fn f(p: P) -> c: u8 { p.x / 2 } where { fact (P { x: 9, ys: [1, -2] }) -> 4; }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
}

#[test]
fn a_claim_no_example_runs_is_said_by_search() {
    let text = "subject N {\n    fn f(a: integer) -> c: integer { a } where { claim same: c == a; }\n}";
    let report = search::search(&model(text), &search::Settings::default(), true);
    match verdict(&report, "same") {
        Verdict::Unknown { why } => assert!(why.contains("no row runs it"), "{why}"),
        v => panic!("{v:?}"),
    }
}

// Round 2.

#[test]
fn steps_find_a_lost_update_among_interleavings() {
    let text = "subject enum Event { ReadA, WriteA, ReadB, WriteB }
subject record Shared { count: u8, a: u8, b: u8, done: u8 }
subject Counter {
    fn start() -> s: Shared { Shared { count: 0, a: 0, b: 0, done: 0 } }
    fn step(s: Shared, e: Event) -> t: Shared {
        match e {
            Event::ReadA => Shared { count: s.count, a: s.count, b: s.b, done: s.done },
            Event::WriteA => Shared { count: s.a + 1, a: s.a, b: s.b, done: s.done + 1 },
            Event::ReadB => Shared { count: s.count, a: s.a, b: s.count, done: s.done },
            Event::WriteB => Shared { count: s.b + 1, a: s.a, b: s.b, done: s.done + 1 },
        }
    } where {
        claim none_lost: t.count == t.done;
    }
}";
    let m = model(text);
    let settings = search::Settings { steps: 3, ..search::Settings::default() };
    let report = search::mc_steps(&m, &settings, "Counter::step", Some("Counter::start")).unwrap();
    assert_eq!(verdict(&report, "none_lost"), Verdict::Fails);
    let shown = report.findings[0].to_string();
    assert!(shown.contains("the steps: e1 = "), "{shown}");
    // Two steps cannot lose an update: each write follows a read of 0.
    let two = search::Settings { steps: 2, ..search::Settings::default() };
    let report = search::mc_steps(&m, &two, "Counter::step", Some("Counter::start")).unwrap();
    assert_eq!(verdict(&report, "none_lost"), Verdict::Fails, "WriteA twice from 0 is a lost update too");
}

#[test]
fn search_halves_to_the_exact_bound_of_a_machine_number() {
    let text = "environment Sensor { fn read() -> v: u8; }
subject Gauge {
    use Sensor::read;
    fn pct(x: u8) -> p: u8 { Sensor::read() / 2 } where {
        claim small: p <= 1;
        fact given Sensor::read() -> 2 when (0) then 1;
    }
}";
    let report = search::search(&model(text), &search::Settings::default(), true);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown.iter().any(|f| f.contains("needs `Sensor::read()` to give at most 3 ")), "{shown:?}");
}

#[test]
fn search_reaches_a_bound_no_sample_holds_at() {
    let text = "environment Clock { fn now() -> t: integer; }
subject Timer {
    use Clock::now;
    fn left(deadline: integer) -> l: integer { deadline - Clock::now() } where {
        claim margin: l <= deadline - 100;
        fact given Clock::now() -> 300 when (1000) then 700;
    }
}";
    let report = search::search(&model(text), &search::Settings::default(), true);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown.iter().any(|f| f.contains("needs `Clock::now()` to give at least 100 ")), "{shown:?}");
}

#[test]
fn a_relation_of_two_results_is_listed_by_points() {
    let text = "environment Clock { fn now() -> t: integer; fn zone() -> z: integer; }
subject Timer {
    use Clock::{now, zone};
    fn left(deadline: integer) -> l: integer { deadline - Clock::now() - Clock::zone() } where {
        claim within: l <= deadline;
        fact given Clock::now() -> 3, Clock::zone() -> 0 when (10) then 7;
    }
}";
    let report = search::search(&model(text), &search::Settings::default(), true);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown.iter().any(|f| f.contains("only if not (")), "{shown:?}");
}

// Round 3.

#[test]
fn an_arm_that_binds_nothing_runs_once() {
    let text = "subject enum Look { Found(integer), Missing }
environment Disk {
    fn look(name: [~char]) -> l: Look;
    fn write(name: [~char], text: [~char]) -> ok: bool;
}
subject N {
    fn f(a: [~char]) -> n: integer {
        match Disk::look(a) { Look::Found(k) => k, Look::Missing => { let _w = Disk::write(a, a); 0 } }
    } where {
        fact given Disk::look(_) -> Look::Missing, Disk::write(_, _) -> true when (\"a\") then 0, once Disk::write(_, _);
    }
}";
    let found = findings(text);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn an_empty_sequence_in_a_test_settles_for_its_routes() {
    let text = format!("{DISK}subject N {{
    fn f(xs: [[~char]]) -> n: integer {{ let ys = xs ++ [\"b\"]; ys.fold(n: 0) {{ y -> {{ let _w = Disk::write(y, y); n + 1 }} }} }}
    evals writing {{
        stub Disk;
        test empty {{
            given Disk::write(_, _) -> true;
            let xs: [[~char]] = [];
            when let n = N::f(xs);
            then n == 1;
            then once Disk::write(\"b\", _);
        }}
    }}
}}");
    let found = findings(&text);
    assert!(found.iter().all(|f| !f.contains("N::empty")), "{found:?}");
}

#[test]
fn search_finds_what_a_row_needs_to_have_a_value() {
    let text = "environment Sensor { fn read() -> v: u8; }
subject Gauge {
    use Sensor::read;
    fn twice(x: u8) -> p: u8 { Sensor::read() * 2 } where {
        fact given Sensor::read() -> 2 when (0) then 4;
    }
}";
    let report = search::search(&model(text), &search::Settings::default(), true);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown.iter().any(|f| f.contains("the run needs `Sensor::read()` to give at most 127 ")), "{shown:?}");
    assert!(report.outcomes.is_empty(), "the run is no claim: {:?}", report.outcomes);
}

// The model's arithmetic: `[model]` in mitra.toml (the user's S1, S2).

fn findings_with(text: &str, how: mitra_lang::simulation::Arithmetic) -> Vec<String> {
    let mut m = model(text);
    m.arithmetic = how;
    let (_, found) = agree(&m, &Settings::default());
    found.iter().map(|f| f.to_string()).collect()
}

fn overflow(o: mitra_lang::simulation::Overflow) -> mitra_lang::simulation::Arithmetic {
    mitra_lang::simulation::Arithmetic { overflow: o, ..Default::default() }
}

fn floor() -> mitra_lang::simulation::Arithmetic {
    let division = mitra_lang::simulation::Division::Floor;
    mitra_lang::simulation::Arithmetic { division, ..Default::default() }
}

#[test]
fn a_sum_past_u8_fails_wraps_or_clamps_as_the_model_says() {
    use mitra_lang::simulation::Overflow::{Clamp, Fail, Wrap};
    let row = |gives: &str| {
        format!("subject N {{\n    fn add(a: u8, b: u8) -> c: u8 {{ a + b }} where {{\n        fact (200, 100) -> {gives};\n    }}\n}}")
    };
    assert_eq!(findings_with(&row("44"), overflow(Wrap)), Vec::<String>::new());
    assert_eq!(findings_with(&row("255"), overflow(Clamp)), Vec::<String>::new());
    assert_ne!(findings_with(&row("44"), overflow(Fail)), Vec::<String>::new());
    assert_ne!(findings_with(&row("255"), overflow(Wrap)), Vec::<String>::new());
}

#[test]
fn a_literal_past_its_type_fails_even_where_the_model_wraps() {
    use mitra_lang::simulation::Overflow::Wrap;
    let text = "subject N {\n    fn f(a: u8) -> c: u8 { a } where {\n        fact (300) -> 44;\n    }\n}";
    assert!(parse(text).is_err() || !check(&parse(text).unwrap()).is_empty() || !findings_with(text, overflow(Wrap)).is_empty());
}

#[test]
fn bounds_follow_the_overflow_setting() {
    use mitra_lang::simulation::Overflow::{Clamp, Fail, Wrap};
    // A sum of two u8 at most 255: clamped, always; wrapped, always, and
    // never 255 itself past it; failing, it may have no value.
    let text = "subject N {\n    fn add(a: u8, b: u8) -> c: u8 { a + b } where {\n        claim more: a <= c;\n    }\n}";
    let clamp = findings_with(text, overflow(Clamp));
    assert!(clamp.iter().all(|f| f.contains("unknown")), "{clamp:?}");
    let wrap = findings_with(text, overflow(Wrap));
    assert!(wrap.iter().any(|f| !f.contains("unknown")), "{wrap:?}");
    let fail = findings_with(text, overflow(Fail));
    assert!(fail.iter().any(|f| !f.contains("unknown")), "{fail:?}");
    // Bounds alone: clamped, `a + 1` is at least 1.
    let one = "subject N {\n    fn up(a: u8) -> c: u8 { a + 1 } where {\n        claim some: 1 <= c;\n    }\n}";
    assert_eq!(findings_with(one, overflow(Clamp)), Vec::<String>::new());
    assert_ne!(findings_with(one, overflow(Wrap)), Vec::<String>::new());
}

#[test]
fn wrapping_keeps_a_span_that_goes_around_once() {
    use mitra_lang::simulation::Overflow::Wrap;
    // 255 + 1..=4 wraps to 0..=3 whole: bounds decide the claim.
    let text = "subject N {\n    fn f(b: u8) -> c: u8 { 255 + (b / 64 + 1) } where {\n        claim small: c <= 3;\n    }\n}";
    assert_eq!(findings_with(text, overflow(Wrap)), Vec::<String>::new());
}

#[test]
fn division_rounds_toward_zero_or_down_as_the_model_says() {
    let row = |q: &str, r: &str| {
        format!("subject N {{\n    fn div(a: integer, b: integer) -> q: (integer, integer) {{ if b == 0 {{ (0, 0) }} else {{ (a / b, a % b) }} }} where {{\n        fact (-7, 2) -> ({q}, {r});\n    }}\n}}")
    };
    assert_eq!(findings(&row("-3", "-1")), Vec::<String>::new());
    assert_eq!(findings_with(&row("-4", "1"), floor()), Vec::<String>::new());
    assert_ne!(findings_with(&row("-3", "-1"), floor()), Vec::<String>::new());
}

#[test]
fn a_floored_remainder_takes_the_sign_of_the_divisor_in_bounds() {
    let text = "subject N {\n    fn m(a: integer) -> r: integer { a % 3 } where {\n        claim kept: 0 <= r && r < 3;\n    }\n}";
    assert_eq!(findings_with(text, floor()), Vec::<String>::new());
    assert_ne!(findings(text), Vec::<String>::new());
}

#[test]
fn machine_division_floors_too() {
    let text = "subject N {\n    fn half(a: i8) -> c: i8 { a / 2 } where {\n        fact (-7) -> -4;\n    }\n}";
    assert_eq!(findings_with(text, floor()), Vec::<String>::new());
    assert_ne!(findings(text), Vec::<String>::new());
}

// Narrowing (the user's S3): `u8::narrow(x)` has no value past the
// range, as a division by zero; `u8::try_from` in std gives a Result.

#[test]
fn narrowing_past_the_range_gives_no_value() {
    let text = "subject N {\n    fn twice(b: u8) -> c: u8 { u8::narrow(integer::from(b) * 2) } where {\n        fact (100) -> 200; fact (200) -> 144;\n    }\n}";
    let found = findings(text);
    assert_eq!(found.len(), 1, "{found:?}");
    // The reason (400 is past `u8`) is not said yet: report choice N3.
    assert!(found[0].contains("no value at b = 200"), "{found:?}");
}

#[test]
fn narrowing_a_span_inside_the_range_is_decided_by_bounds() {
    let text = "subject N {\n    fn half(b: u8) -> c: u8 { u8::narrow(integer::from(b) / 2) } where {\n        claim small: c <= 127;\n    }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
}

#[test]
fn try_from_in_std_gives_ok_or_an_error_that_says_why() {
    // As Rust writes it (N1), its error saying what did not fit and where
    // it had to be (N2, 2026-11-30).
    let text = "subject Port {\n    fn port(n: integer) -> p: Result<u16, OutOfRange> { u16::try_from(n) } where {\n        fact (80) -> Ok(80); fact (65536) -> Err(OutOfRange { value: 65536, lowest: 0, highest: 65535 });\n    }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
    let wrong = text.replace("value: 65536, lowest: 0", "value: 65536, lowest: 1");
    assert_eq!(findings(&wrong).len(), 1, "{:?}", findings(&wrong));
}

#[test]
fn narrow_takes_an_integer_only() {
    let text = "subject N {\n    fn f(b: u16) -> c: u8 { u8::narrow(b) } where { claim t: true; }\n}";
    assert!(!code_of(text).is_empty());
}

// The trace (the user's S5, S6): each call `(at, ended, takes, gives)`,
// and `mitra trace` as a person reads it.

const SHOP: &str = "subject Shop {
    fn total(n: integer) -> t: integer { price(n) + tax(price(n)) } where {
        fact (7) -> 23;
        claim named: calls(Shop::price).all { c -> c.gives == c.takes.n * 3 };
    }
    fn order(n: integer) -> o: integer { total(n) } where {
        claim inside: calls(Shop::tax).all { x -> calls(Shop::total).any { t -> t.at < x.at && x.at < t.ended } };
        claim after: calls(Shop::tax).all { x -> calls(Shop::total).any { t -> t.ended <= x.at } };
    }
    fn price(n: integer) -> p: integer { n * 3 }
    fn tax(p: integer) -> x: integer { p / 10 }
}";

#[test]
fn a_call_record_holds_at_ended_takes_and_gives() {
    let order = search::mc(&model(SHOP), &search::Settings::default(), Some("Shop::order"));
    assert!(matches!(verdict(&order, "inside"), Verdict::Holds | Verdict::HoldsOnRead { .. }), "{order:?}");
    assert_eq!(verdict(&order, "after"), Verdict::Fails, "{order:?}");
    let report = search::mc(&model(SHOP), &search::Settings::default(), Some("Shop::total"));
    assert!(matches!(verdict(&report, "named"), Verdict::Holds | Verdict::HoldsOnRead { .. }), "{report:?}");
}

#[test]
fn an_input_may_be_named_as_a_word_of_the_record() {
    let text = "subject W {\n    fn d(at: integer, gives: integer) -> n: integer { at + gives } where {\n        claim q: calls(W::d).all { c -> c.takes.at + c.takes.gives == c.gives };\n    }\n}";
    let _ = model(text);
}

#[test]
fn a_trace_reads_as_a_tree_with_where_each_function_is() {
    let m = model(SHOP);
    let traces = search::traces(&m, &search::Settings::default(), Some("Shop::total"));
    assert_eq!(traces.len(), 1);
    // Each call where it is written, in its caller's body (the user's
    // T1); the example's own call where its function is.
    let site = |f: &str, at: Option<mitra_lang::simulation::Site>| match at {
        Some(at) => Some(format!("in {f} {}:{}", at.line, at.column)),
        None => Some(format!("fn {f}")),
    };
    let text = search::trace_text(&m, &traces[0], &site);
    assert_eq!(
        text,
        "Shop::total::fact 0
fn Shop::total       #0 Shop::total(n: 7) -> t: 23
in Shop::total 2:42     #1 Shop::price(n: 7) -> p: 21
in Shop::total 2:57     #2 Shop::price(n: 7) -> p: 21
in Shop::total 2:53     #3 Shop::tax(p: 21) -> x: 2
gave 23
"
    );
}

#[test]
fn a_trace_says_why_a_call_gave_no_value() {
    let text = "subject N {\n    fn twice(b: u8) -> c: u8 { u8::narrow(integer::from(b) * 2) } where {\n        fact (200) -> 144;\n    }\n}";
    let m = model(text);
    let traces = search::traces(&m, &search::Settings::default(), None);
    let text = search::trace_text(&m, &traces[0], &|_, _| None);
    assert!(text.contains("#0 N::twice(b: 200) -> no value: 400 is past `u8`, which holds 0 to 255"), "{text}");
}

#[test]
fn a_trace_names_a_value_it_showed_before() {
    // The user's T2: a long value is shown once, then named by where.
    let text = "subject Mail {\n    record { to: [~char], body: [~char] }\n    fn send(m: Mail) -> n: integer { Mail::size(m) } where {\n        fact (Mail { to: \"ann@home\", body: \"see you\" }) -> 7;\n    }\n    fn size(m: Mail) -> n: integer { m.body.len() }\n}";
    let m = model(text);
    let traces = search::traces(&m, &search::Settings::default(), Some("Mail::send"));
    let text = search::trace_text(&m, &traces[0], &|_, _| None);
    assert!(text.contains("#0 Mail::send(m: Mail { to: \"ann@home\", body: \"see you\" }) -> n: 7"), "{text}");
    assert!(text.contains("#1 Mail::size(m: = #0.m) -> n: 7"), "{text}");
    // A short value is shown again, never named.
    assert!(text.contains("gave 7"), "{text}");
}

// `_` in rows (the user's S8): any value, not stated.

const SAVE: &str = "environment Disk {
    fn write(name: [~char], text: [~char]) -> ok: bool;
    fn exists(name: [~char]) -> b: bool;
}
subject P { record { a: integer, b: [~char] } }
subject Notes {
    fn save(text: [~char], p: P) -> n: integer {
        if Disk::exists(\"notes.txt\") { 0 } else { let _w = Disk::write(\"notes.txt\", text); p.a }
    } where {
        claim small: n < 2;
        ROWS
    }
}";

#[test]
fn a_row_with_underscores_holds_for_every_value_there() {
    let rows = "fact given Disk::exists(\"notes.txt\") -> false, Disk::write(\"notes.txt\", _) -> _ when (_, P { a: 1, b: _ }) then 1;\n        fact given Disk::exists(\"notes.txt\") -> false, Disk::write(\"notes.txt\", _) -> _ when (_, P { a: 4, b: _ }) then 3;";
    let found = findings(&SAVE.replace("ROWS", rows));
    let rows: Vec<&String> = found.iter().filter(|f| f.contains("fact ")).collect();
    assert_eq!(rows.len(), 2, "{found:?}");
    assert!(rows.iter().any(|f| f.contains("fact 1: the body gives 4 at text = _, p = P { a: 4, b: _ }")), "{found:?}");
    // Fact 0 holds; fact 1 breaks the claim too.
    assert!(rows.iter().any(|f| f.contains("fact 1 against claim `small`")), "{found:?}");
    assert!(!found.iter().any(|f| f.contains("fact 0")), "{found:?}");
}

#[test]
fn mc_writes_underscore_for_what_a_path_never_read_and_the_row_pastes_back() {
    let report = search::mc(&model(&SAVE.replace("ROWS", "")), &search::Settings::default(), None);
    let shown: Vec<String> = report.findings.iter().map(|f| f.to_string()).collect();
    let row = "given Disk::exists(\"notes.txt\") -> false, Disk::write(\"notes.txt\", _) -> _ when Notes::save(_, P { a: 2, b: _ }) then 2";
    assert!(shown[0].contains(row), "{shown:?}");
    let pasted = "fact given Disk::exists(\"notes.txt\") -> false, Disk::write(\"notes.txt\", _) -> _ when (_, P { a: 2, b: _ }) then 2;";
    let found = findings(&SAVE.replace("ROWS", pasted));
    assert!(found.iter().any(|f| f.starts_with("finding[A003]: fact 0 against claim `small`: false at text = _, p = P { a: 2, b: _ }")), "{found:?}");
}

#[test]
fn an_underscore_a_run_reads_is_said_unknown() {
    let text = "environment Disk {\n    fn write(name: [~char], text: [~char]) -> ok: bool;\n}\nsubject W {\n    fn f(t: [~char]) -> b: bool { Disk::write(\"a\", t) } where {\n        fact given Disk::write(_, _) -> _ when (\"x\") then true;\n    }\n}";
    let found = findings(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`_` is not known"), "{found:?}");
}

// Seams (the user's S10, S11): the order paths run in, and where the
// values of a number come from.

#[test]
fn a_split_tries_the_numbers_it_is_compared_with() {
    use mitra_lang::symbolic::Values;
    let text = "subject N {\n    fn f(x: integer) -> y: integer { if x < 37 { 0 } else { 1 } } where {\n        claim low: y == 0;\n    }\n}";
    let mut settings = search::Settings::default();
    settings.symbolic.values = Values::Samples;
    let samples = search::mc(&model(text), &settings, None);
    assert!(matches!(verdict(&samples, "low"), Verdict::HoldsOnRead { .. }), "{samples:?}");
    settings.symbolic.values = Values::Near;
    let near = search::mc(&model(text), &settings, None);
    assert_eq!(verdict(&near, "low"), Verdict::Fails, "{near:?}");
    let shown: Vec<String> = near.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown[0].contains("when N::f(37) then 1"), "{shown:?}");
}

#[test]
fn paths_run_depth_or_breadth_first_and_find_the_same() {
    use mitra_lang::symbolic::Order;
    let m = model(&format!("{DISK}{NOTES}"));
    let mut settings = search::Settings::default();
    let depth = search::mc(&m, &settings, None);
    settings.symbolic.order = Order::Breadth;
    let breadth = search::mc(&m, &settings, None);
    let verdicts = |r: &search::Report| r.outcomes.iter().map(|o| (o.claim.clone(), o.verdict.clone())).collect::<Vec<_>>();
    assert_eq!(verdicts(&depth), verdicts(&breadth));
}

// Red team of simulation.rs, 2026-11-28 evening.

/// A call first made while reading a promise (no calls kept there) and
/// remembered must not stand later for a call whose calls are read.
#[test]
fn a_call_remembered_in_a_promise_keeps_its_calls_later() {
    let text = "environment Dice {\n    use Count::one;\n    fn roll() -> n: integer where { claim fair: Count::one(2) == 3; }\n}
subject Count {
    use Dice::roll;
    fn one(x: integer) -> y: integer { Count::two(x) }
    fn two(x: integer) -> y: integer { x + 1 }
    fn pick() -> r: integer { if Dice::roll() > 5 { Count::one(2) } else { 0 } } where {
        claim seen: r == 0 || calls(Count::two).len() == 1;
        claim inside: calls(Count::two).all { x -> calls(Count::one).any { o -> o.at < x.at && x.at < o.ended } };
    }
}";
    let report = search::mc(&model(text), &search::Settings::default(), Some("Count::pick"));
    let shown: Vec<String> = report.outcomes.iter().map(|o| format!("{} {:?}", o.claim, o.verdict)).collect();
    assert!(matches!(verdict(&report, "seen"), Verdict::HoldsOnRead { .. }), "{shown:?} {:?}", report.findings);
    // Taken again, a call's calls stay inside it.
    assert!(matches!(verdict(&report, "inside"), Verdict::HoldsOnRead { .. }), "{shown:?} {:?}", report.findings);
}

/// Two givens with `_` that both match a call and give two values: the
/// example says so, whichever was written last (it was taken, silently).
#[test]
fn two_givens_with_underscores_for_one_call_are_said() {
    let text = "environment Store { fn price(item: integer, size: integer) -> p: integer; }
subject Shop {
    fn total(a: integer) -> t: integer { Store::price(a, a) } where {
        fact given Store::price(1, _) -> 3, Store::price(_, 1) -> 2 when (1) then 2;
        fact given Store::price(_, 1) -> 2, Store::price(1, _) -> 3 when (2) then 5;
        fact given Store::price(_, 1) -> 2, Store::price(1, _) -> 2 when (1) then 2;
        fact given Store::price(_, 1) -> 2, Store::price(1, 1) -> 4 when (1) then 4;
    }
}";
    let found = findings(text);
    assert_eq!(found.len(), 4, "{found:?}");
    // In the order written.
    assert!(found.iter().any(|f| f.contains("A026") && f.contains("fact 0: fails: two givens with `_` match `Store::price(1, 1)`, giving 3 and 2")), "{found:?}");
    // At (2, 2) neither matches: no value, said as before (A014).
    assert!(found.iter().any(|f| f.contains("A014") && f.contains("fact 1") && f.contains("Store::price(2, 2)")), "{found:?}");
}

/// Whole numbers alone beside a machine integer in a comparison are of
/// its type, as a whole number alone is (`a < 2`) and as they are in a
/// result (`a + (1 + 1)`): `a < 1 + 1` was refused.
#[test]
fn whole_numbers_alone_in_a_comparison_take_the_machine_type() {
    let text = "subject s {\n    fn f(a: u8, b: u8) -> r: u8 { if a < 1 + 1 { a } else { b } } where { fact (1, 9) -> 1; fact (2, 9) -> 9; }\n    fn g(a: u8) -> r: bool { 2 * 3 == a } where { fact (6) -> true; }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
    // Past the type, as `a < 300` is.
    let past = parse(&text.replace("1 + 1", "300 - 299")).unwrap();
    assert!(check(&past).iter().any(|e| e.message.contains("`300` is past `u8`")), "{:?}", check(&past));
}

/// The claims of `outcome` in src/search.mitra, on functions that take a
/// sample or none, whose paths are all read or cut, all allowed or none,
/// and whose claim breaks, has no value, or does neither.
#[test]
fn holding_on_every_path_takes_every_path() {
    let bodies = [
        ("b: bool", "if b { 1 } else { 2 }"),
        ("n: integer", "if n < 0 { 0 - n } else { n }"),
        ("n: integer", "n * n + 1"),
        ("xs: [integer]", "xs.fold(k: 0) { x -> if x > 0 { k + 1 } else { k } }"),
        ("a: bool, b: bool, c: bool", "if a { if b { if c { 1 } else { 2 } } else { 3 } } else { 4 }"),
        ("a: 0..=9, b: 0..=9", "a / b"),
        ("b: bool", "if b { held(1) } else { 1 }"),
        ("b: bool", "held(2)"),
    ];
    let mut met = std::collections::BTreeMap::new();
    for (takes, body) in bodies {
        for claim in ["r >= 0", "r > 1", "r / (r - 1) >= 0", "true"] {
            for runs in [1, 2, 512] {
                let text = format!("subject S {{ fn held(n: integer) -> h: integer where {{ claim least: h >= n; claim most: n != 2 || h < n; }} fn f({takes}) -> r: integer {{ {body} }} where {{ claim c: {claim}; }} }}");
                let mut settings = search::Settings::default();
                settings.symbolic.runs = runs;
                let report = search::mc(&parse(&text).unwrap(), &settings, Some("S::f"));
                let o = report.outcomes.iter().find(|o| o.claim == "c").unwrap_or_else(|| panic!("{text}"));
                let (whole, sampled) = report.whole.iter().find(|(p, _)| p.to_string() == "S::f").unwrap().1;
                let broken = report.findings.iter().any(|f| f.code.to_string() == "A024" && f.message.starts_with("claim `c`"));
                // outcome::all_read, outcome::none_against
                if o.verdict == Verdict::Holds {
                    assert!(*whole && !(*sampled && o.excluded == 0), "{text}: {o:?}");
                    assert!(!broken && o.paths > 0, "{text}: {o:?}");
                }
                // outcome::broken_said
                assert_eq!(o.verdict == Verdict::Fails, broken, "{text}: {o:?}");
                if let Verdict::HoldsOnRead { why, .. } | Verdict::Unknown { why } = &o.verdict {
                    assert!(!why.is_empty(), "{text}: {o:?}");
                }
                let kind = format!("{:?}", o.verdict).split([' ', '{']).next().unwrap().to_string();
                *met.entry((kind, *whole, *sampled)).or_insert(0) += 1;
            }
        }
    }
    let kinds: std::collections::BTreeSet<&str> = met.keys().map(|(k, ..)| k.as_str()).collect();
    assert_eq!(kinds.len(), 4, "{met:?}");
    // What only a cut run, or only a sampled one, keeps from holding.
    assert!(met.contains_key(&("HoldsOnRead".to_string(), false, false)) && met.contains_key(&("HoldsOnRead".to_string(), true, true)), "{met:?}");
}
